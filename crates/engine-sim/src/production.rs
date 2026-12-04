// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse single-lane production queues and their deterministic ready schedule.

mod admission;
mod advance;
mod birth;
mod charge;
mod hold;
mod house;
mod payer;
mod queued_cast;
mod request;
mod validation;
mod view;
pub(crate) use birth::AbilityBirthPlan;
pub(super) use validation::{ability_supported, validate_ability, validate_ability_birth};
pub use view::ProductionOperationView;

use super::*;
use crate::operation_store::{OperationHandle, OperationStore, PayerAccount, QueueOperation};
use crate::slot_deadline::SlotDeadlineHeap;
use engine_schema::{AbilityCost, AbilityId, CostMode, QueueManagerId, QueueMode, TriggerMode};
use std::collections::VecDeque;

/// Monotonic simulation-local identifier; IDs are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductionOrderId(pub u64);

/// Identity of a capacity pool; independent managers never share slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum QueueKey {
    Entity(SlotHandle, QueueManagerId),
    House(HouseId, QueueManagerId),
}

#[derive(Clone, Copy)]
pub(crate) struct ProductionCandidate {
    pub(crate) initiator_house: HouseId,
    pub(crate) payer: Option<PayerAccount>,
    pub(crate) cost: Option<AbilityCost>,
    pub(crate) key: QueueKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionOrderSnapshot {
    pub id: ProductionOrderId,
    pub ability: AbilityId,
    pub initiator_house: HouseId,
    pub payer: Option<ScopeTarget>,
    /// Each active parallel order has its own deadline.
    pub due_frame: Option<u64>,
}

struct Lane {
    key: QueueKey,
    index: usize,
    factory: SlotHandle,
    ready: Option<OperationHandle>,
    charge: Option<OperationHandle>,
    orders: VecDeque<OperationHandle>,
}
#[derive(Clone, Copy)]
struct ProducedNotice {
    factory: SlotHandle,
    child: SlotHandle,
    payer: HouseId,
    ability: AbilityId,
    eject_pending: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProductionWork {
    pub attempts: usize,
    pub exit_probes: usize,
    pub exit_cell_budget_used: usize,
    pub exit_budget_deferred: bool,
    pub produced: usize,
    pub pending_orders: usize,
}

#[derive(Default)]
pub(super) struct Production {
    house_factories: house::HouseFactories,
    lanes: Vec<Option<Lane>>,
    active_lanes: storage::BitSet,
    ready: SlotDeadlineHeap<OperationHandle>,
    charge_schedule: crate::abilities::charge::ChargeSchedule<OperationHandle>,
    charge_started: bool,
    next_id: u64,
    exhausted: bool,
    count: usize,
    produced_notice: Option<ProducedNotice>,
    work: ProductionWork,
    admission_work: [usize; MAX_PLAYERS as usize],
    diagnostics: Vec<ProductionDiagnostic>,
}

/// Maximum number of factories that can attempt an exit per frame.
pub const MAX_PRODUCTION_ATTEMPTS_PER_FRAME: usize = 256;
pub const MAX_PRODUCTION_EXIT_CELL_WORK: usize = 65_536;
const ADMISSION_WORK_PER_HOUSE: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionDiagnosticKind {
    InvalidHouse,
    InvalidFactory,
    NotOwner,
    AbilityNotMounted,
    QueueFull,
    InsufficientFunds,
    InvalidOrder,
    Unsupported,
    WorldQueueFull,
    AdmissionWorkLimit,
    InvalidRallyTarget,
    CastUnavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionDiagnostic {
    pub kind: ProductionDiagnosticKind,
}

impl Production {
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        self.house_factories.hash(h);
        h.u64(self.next_id);
        h.u8(self.exhausted as u8);
        h.u64(self.count as u64);
        h.u64(self.lanes.len() as u64);
        for index in self.active_lanes.iter_from(0) {
            let lane = self.lanes[index].as_ref().expect("active production lane");
            h.u64(index as u64);
            match lane.key {
                QueueKey::Entity(factory, manager) => {
                    h.u8(0);
                    h.u32(factory.slot);
                    h.u32(factory.generation);
                    h.u32(manager.0);
                }
                QueueKey::House(house, manager) => {
                    h.u8(1);
                    h.u32(house.0);
                    h.u32(manager.0);
                }
            }
            h.u32(lane.factory.slot);
            h.u32(lane.factory.generation);
            for anchor in [lane.ready, lane.charge] {
                if let Some(operation) = anchor {
                    h.u8(1);
                    h.u32(operation.slot);
                    h.u32(operation.generation);
                } else {
                    h.u8(0);
                }
            }
            h.u64(lane.orders.len() as u64);
            for order in &lane.orders {
                h.u32(order.slot);
                h.u32(order.generation);
            }
        }
        h.u64(u64::MAX);
        // The heaps are derived indices; lane anchors encode scheduled operations.
        if let Some(notice) = self.produced_notice {
            h.u8(1);
            h.u32(notice.factory.slot);
            h.u32(notice.factory.generation);
            h.u32(notice.child.slot);
            h.u32(notice.child.generation);
            h.u32(notice.ability.0);
            h.u32(notice.payer.0);
            h.u8(notice.eject_pending as u8);
        } else {
            h.u8(0);
        }
    }
}

impl Sim {
    fn unschedule_production_lane(&mut self, lane: &Lane) {
        let store = &self.operation_store;
        if let Some(operation) = lane.ready {
            self.production
                .ready
                .remove_by(operation, |op| production_ready_key(store, op));
        }
        if let Some(operation) = lane.charge {
            self.production
                .charge_schedule
                .remove_by(operation, |op| production_charge_key(store, op));
        }
    }

    fn schedule_production_lane(&mut self, lane: &Lane) {
        let store = &self.operation_store;
        if let Some(operation) = lane.charge {
            let due = operation.charge_due(store).expect("scheduled charge");
            self.production
                .charge_schedule
                .set_due_by(operation, due, self.frame, |op| {
                    production_charge_key(store, op)
                });
        }
        if let Some(operation) = lane.ready {
            self.production
                .ready
                .set_by(operation, |op| production_ready_key(store, op));
        }
    }

    pub fn production_work(&self) -> ProductionWork {
        ProductionWork {
            pending_orders: self.production.count,
            ..self.production.work
        }
    }
    pub fn production_diagnostics(&self) -> &[ProductionDiagnostic] {
        &self.production.diagnostics
    }
    pub(super) fn reset_production_work(&mut self) {
        self.production.work = ProductionWork::default();
        self.production
            .admission_work
            .fill(ADMISSION_WORK_PER_HOUSE);
        self.production.diagnostics.clear();
        self.production.charge_started = false;
    }
    /// Snapshot in execution order. A stale entity or idle factory has an empty queue.
    pub fn production_queue(&self, factory: EntityId) -> Vec<ProductionOrderSnapshot> {
        let Some(factory) = self.registry.get(factory) else {
            return Vec::new();
        };
        let Some(index) = self.factory_lane_index(factory) else {
            return Vec::new();
        };
        let Some(lane) = self
            .production
            .lanes
            .get(index)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory || matches!(lane.key, QueueKey::House(house, _) if self.owner_slot(factory) == Some(house)))
        else {
            return Vec::new();
        };
        lane.orders
            .iter()
            .map(|order| order.snapshot(self))
            .collect()
    }

    /// Read queue occupancy without allocating an order snapshot.
    pub fn production_queue_is_empty(&self, factory: EntityId) -> bool {
        let Some(factory) = self.registry.get(factory) else {
            return true;
        };
        let Some(index) = self.factory_lane_index(factory) else {
            return true;
        };
        self.production.lanes.get(index).and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory || matches!(lane.key, QueueKey::House(house, _) if self.owner_slot(factory) == Some(house)))
            .is_none_or(|lane| lane.orders.is_empty())
    }

    /// Snapshot of a house queue, including when no eligible factory remains.
    pub fn house_production_queue(
        &self,
        house: HouseId,
        manager: QueueManagerId,
    ) -> Vec<ProductionOrderSnapshot> {
        let Some(index) = self.production.house_factories.lane(house, manager) else {
            return Vec::new();
        };
        let Some(lane) = self
            .production
            .lanes
            .get(index)
            .and_then(Option::as_ref)
            .filter(|lane| lane.key == QueueKey::House(house, manager))
        else {
            return Vec::new();
        };
        lane.orders
            .iter()
            .map(|order| order.snapshot(self))
            .collect()
    }

    pub fn house_production_order(
        &self,
        house: HouseId,
        manager: QueueManagerId,
        id: ProductionOrderId,
    ) -> Option<ProductionOrderSnapshot> {
        let index = self.production.house_factories.lane(house, manager)?;
        let lane = self.production.lanes.get(index)?.as_ref()?;
        if lane.key != QueueKey::House(house, manager) {
            return None;
        }
        lane.orders
            .iter()
            .find(|order| order.queue(&self.operation_store).id == id)
            .map(|order| order.snapshot(self))
    }

    pub(super) fn production_idle(&self, factory: SlotHandle) -> bool {
        let Some(index) = self.factory_lane_index(factory) else {
            return true;
        };
        self.production
            .lanes
            .get(index)
            .and_then(Option::as_ref)
            .is_none_or(|lane| matches!(lane.key, QueueKey::Entity(..)) && lane.factory != factory)
    }

    /// Settle active work at entry, then freeze it while off map.
    pub(super) fn pause_factory_production(&mut self, factory: SlotHandle) {
        let index = factory.slot as usize;
        if let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) {
            if lane.factory == factory {
                self.unschedule_production_lane(&lane);
                lane.ready = None;
                lane.charge = None;
                for order in &mut lane.orders {
                    if let Some(clock) = &mut self.operation_store.record_mut(*order).clock {
                        clock.change_rate(self.frame, 0);
                    }
                }
            }
            self.production.lanes[index] = Some(lane);
        }
        self.auto_production.wake_factory(factory);
    }

    /// Resume with the current build speed and the remaining work.
    pub(super) fn resume_factory_production(&mut self, factory: SlotHandle) {
        self.production_speed_changed(factory);
        self.auto_production.wake_factory(factory);
    }

    fn refund_orders(
        &mut self,
        orders: impl IntoIterator<Item = OperationHandle>,
        retiring: &[SlotHandle],
    ) {
        let mut refunds: Vec<_> = orders
            .into_iter()
            .filter_map(|order| {
                self.operation_refund_credit(*self.operation_store.record(order), retiring)
            })
            .collect();
        self.credit_operation_refunds(&mut refunds);
    }
    pub(super) fn visit_production_refund_operations(
        &self,
        factory: SlotHandle,
        mut visit: impl FnMut(OperationHandle),
    ) {
        if let Some(lane) = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
        {
            for order in &lane.orders {
                let queue = order.queue(&self.operation_store);
                if queue.casting && self.operation_committing(*order) {
                    continue;
                }
                let record = self.operation_store.record(*order);
                if !record.refund_committed && record.cost.is_some() {
                    visit(*order);
                }
            }
        }
    }
    fn reschedule_next(&mut self, mut lane: Lane) {
        lane.ready = None;
        lane.charge = None;
        if lane.orders.is_empty() {
            self.production.active_lanes.set(lane.index, false);
            return;
        }
        let manager_id = self.rules.abilities
            [self.operation_store.record(lane.orders[0]).ability.0 as usize]
            .queue_manager
            .unwrap();
        let manager = &self.rules.queue_managers[manager_id.0 as usize];
        let concurrency = match manager.mode {
            Some(QueueMode::MultiThreadParallel) => usize::from(manager.concurrency.unwrap_or(1)),
            _ => 1,
        };
        match lane.key {
            QueueKey::Entity(..) => {
                let spatial = self.is_spatial(lane.factory);
                let speed = if spatial {
                    self.combined_modifier(lane.factory, engine_schema::ModifierKind::BuildSpeed)
                } else {
                    0
                };
                for order in lane.orders.iter_mut().take(concurrency) {
                    let record = self.operation_store.record_mut(*order);
                    if record.clock.is_none() {
                        let charge = self.rules.abilities[record.ability.0 as usize]
                            .charge_time
                            .unwrap_or(0) as u64;
                        record.clock = Some(crate::work_clock::WorkClock::new(
                            charge,
                            self.frame,
                            if record.held { 0 } else { speed },
                        ));
                    }
                }
                lane.ready = if spatial {
                    lane.orders
                        .iter()
                        .copied()
                        .filter_map(|order| {
                            order
                                .due(&self.operation_store)
                                .map(|due| (due, order.queue(&self.operation_store).id, order))
                        })
                        .min_by_key(|entry| (entry.0, entry.1))
                        .map(|entry| entry.2)
                } else {
                    None
                };
                lane.charge = if spatial {
                    lane.orders
                        .iter()
                        .take(concurrency)
                        .copied()
                        .filter_map(|order| {
                            order
                                .charge_due(&self.operation_store)
                                .map(|due| (due, order.queue(&self.operation_store).id, order))
                        })
                        .min_by_key(|entry| (entry.0, entry.1))
                        .map(|entry| entry.2)
                } else {
                    None
                };
            }
            QueueKey::House(..) => {
                let assignments = self.house_assignments(&lane, concurrency);
                let mut next = 0;
                for (index, order) in lane.orders.iter_mut().enumerate() {
                    let selected = assignments
                        .get(next)
                        .filter(|entry| entry.0 == index)
                        .copied();
                    let speed = if let Some((_, factory)) = selected {
                        next += 1;
                        self.operation_store
                            .record_mut(*order)
                            .queue
                            .as_mut()
                            .expect("queued operation")
                            .factory = factory;
                        self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed)
                    } else {
                        0
                    };
                    let record = self.operation_store.record_mut(*order);
                    if let Some(clock) = &mut record.clock {
                        clock.change_rate(
                            self.frame,
                            if record.waiting_for_funds || record.held {
                                0
                            } else {
                                speed
                            },
                        );
                    } else if selected.is_some() {
                        let charge = self.rules.abilities[record.ability.0 as usize]
                            .charge_time
                            .unwrap_or(0) as u64;
                        record.clock = Some(crate::work_clock::WorkClock::new(
                            charge,
                            self.frame,
                            if record.held { 0 } else { speed },
                        ));
                    }
                }
                lane.charge = assignments
                    .iter()
                    .filter_map(|&(index, _)| {
                        let order = lane.orders[index];
                        order
                            .charge_due(&self.operation_store)
                            .map(|due| (due, order.queue(&self.operation_store).id, order))
                    })
                    .min_by_key(|entry| (entry.0, entry.1))
                    .map(|entry| entry.2);
                let next = assignments
                    .iter()
                    .filter_map(|&(index, factory)| {
                        let order = lane.orders[index];
                        order
                            .due(&self.operation_store)
                            .map(|due| (due, order.queue(&self.operation_store).id, factory, order))
                    })
                    .min_by_key(|entry| (entry.0, entry.1));
                if let Some((_, _, factory, order)) = next {
                    lane.ready = Some(order);
                    lane.factory = factory;
                }
            }
        }
        self.schedule_production_lane(&lane);
        let index = lane.index;
        self.production.active_lanes.set(index, true);
        self.production.lanes[index] = Some(lane);
    }
    pub(super) fn production_speed_changed(&mut self, factory: SlotHandle) {
        if let (Some(template), Some(house)) =
            (self.template_slot(factory), self.owner_slot(factory))
        {
            self.wake_house_factory_queues(template, house, Some(factory));
        }
        let speed = if self.is_spatial(factory) {
            self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed)
        } else {
            0
        };
        let index = factory.slot as usize;
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return;
        };
        if lane.factory != factory {
            self.production.lanes[index] = Some(lane);
            return;
        }
        self.unschedule_production_lane(&lane);
        for order in &mut lane.orders {
            let record = self.operation_store.record_mut(*order);
            if let Some(clock) = &mut record.clock {
                clock.change_rate(
                    self.frame,
                    if record.waiting_for_funds || record.held {
                        0
                    } else {
                        speed
                    },
                );
            }
        }
        self.reschedule_next(lane);
    }
    fn release_production_capacity(&mut self, payer: HouseId, freed: usize) {
        let was_full = self.production.count == MAX_ENTITIES;
        self.production.count -= freed;
        if was_full {
            self.auto_production.wake_all();
        } else {
            self.auto_production.wake(payer);
        }
    }
    pub(super) fn cancel_production(&mut self, factory: SlotHandle, id: ProductionOrderId) -> bool {
        let Some(index) = self.factory_lane_index(factory) else {
            return false;
        };
        if !self.production.lanes.get(index).and_then(Option::as_ref).is_some_and(|lane| lane.factory == factory || matches!(lane.key, QueueKey::House(house, _) if self.owner_slot(factory) == Some(house))) {
            return false;
        }
        self.cancel_production_at(index, id)
    }
    pub(super) fn cancel_house_production(
        &mut self,
        house: HouseId,
        manager: QueueManagerId,
        id: ProductionOrderId,
    ) -> bool {
        let Some(index) = self.production.house_factories.lane(house, manager) else {
            return false;
        };
        if !self
            .production
            .lanes
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(|lane| lane.key == QueueKey::House(house, manager))
        {
            return false;
        }
        self.cancel_production_at(index, id)
    }
    fn cancel_production_at(&mut self, index: usize, id: ProductionOrderId) -> bool {
        self.remove_production_order(index, id, true, true)
    }
    fn remove_production_order(
        &mut self,
        index: usize,
        id: ProductionOrderId,
        refund: bool,
        cancel_session: bool,
    ) -> bool {
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return false;
        };
        let Some(pos) = lane
            .orders
            .iter()
            .position(|order| order.queue(&self.operation_store).id == id)
        else {
            self.production.lanes[index] = Some(lane);
            return false;
        };
        self.unschedule_production_lane(&lane);
        let order = lane.orders.remove(pos).expect("validated production order");
        let queue = order.queue(&self.operation_store);
        if queue.casting && cancel_session {
            self.cancel_queued_cast(order);
        }
        self.release_production_capacity(self.operation_store.record(order).initiator_house, 1);
        self.reschedule_next(lane);
        if refund {
            let record = *self.operation_store.record(order);
            self.credit_operation_refund(record, &[]);
        }
        self.release_operation(order);
        true
    }
    pub(super) fn remove_factory_production(&mut self, factory: SlotHandle, refund: bool) {
        let Some(mut lane) = self
            .production
            .lanes
            .get_mut(factory.slot as usize)
            .and_then(Option::take)
        else {
            return;
        };
        if lane.factory != factory {
            self.production.lanes[factory.slot as usize] = Some(lane);
            return;
        }
        self.unschedule_production_lane(&lane);
        self.production.active_lanes.set(lane.index, false);
        // A successful final cast may itself destroy its factory. Keep that
        // order and session alive until the current transaction returns.
        let mut committing = VecDeque::new();
        let mut removed = VecDeque::new();
        for order in lane.orders.drain(..) {
            let queue = order.queue(&self.operation_store);
            if queue.casting && self.queued_cast_executing(order) {
                committing.push_back(order);
            } else {
                removed.push_back(order);
            }
        }
        for order in &removed {
            let queue = order.queue(&self.operation_store);
            if queue.casting {
                self.cancel_queued_cast(*order);
            }
        }
        if let Some(order) = removed.front() {
            self.release_production_capacity(
                self.operation_store.record(*order).initiator_house,
                removed.len(),
            );
        }
        if refund {
            self.refund_orders(removed.iter().copied(), &[factory]);
        }
        for order in removed {
            self.release_operation(order);
        }
        if !committing.is_empty() {
            lane.orders = committing;
            lane.ready = None;
            lane.charge = None;
            self.production.active_lanes.set(lane.index, true);
            let index = lane.index;
            self.production.lanes[index] = Some(lane);
        }
    }
}

fn production_ready_key(
    store: &OperationStore,
    operation: OperationHandle,
) -> (u64, SlotHandle, usize) {
    let queue = operation.queue(store);
    (
        operation.due(store).unwrap_or(u64::MAX),
        queue.factory,
        queue.lane,
    )
}

fn production_charge_key(store: &OperationStore, operation: OperationHandle) -> (u64, usize) {
    (
        operation.charge_due(store).unwrap_or(u64::MAX),
        operation.queue(store).lane,
    )
}
