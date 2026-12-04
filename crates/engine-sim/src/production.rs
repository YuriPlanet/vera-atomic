// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse single-lane production queues and their deterministic ready schedule.

mod admission;
mod advance;
mod birth;
mod charge;
mod hold;
mod house;
mod queued_cast;
mod request;
mod validation;
mod view;
pub(crate) use birth::AbilityBirthPlan;
pub(super) use validation::{ability_supported, validate_ability, validate_ability_birth};
pub use view::ProductionOperationView;

use super::*;
use crate::operation_store::{OperationHandle, OperationStore};
use crate::slot_deadline::{SlotDeadline, SlotDeadlineHeap};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionOrderSnapshot {
    pub id: ProductionOrderId,
    pub ability: AbilityId,
    pub payer: HouseId,
    /// Each active parallel order has its own deadline.
    pub due_frame: Option<u64>,
}

#[derive(Clone, Copy)]
struct Order {
    id: ProductionOrderId,
    operation: OperationHandle,
    factory: SlotHandle,
    casting: bool,
    retry_due: Option<u64>,
}
impl Order {
    fn due(self, store: &OperationStore) -> Option<u64> {
        let record = store.record(self.operation);
        if record.held || self.casting {
            return None;
        }
        if record.mode == CostMode::DuringCharge
            && record.cost.is_some_and(|cost| record.paid < cost.amount)
        {
            return None;
        }
        self.retry_due.or_else(|| {
            record
                .clock
                .and_then(|clock| clock.deadline(clock.duration_units()))
        })
    }

    fn charge_due(self, store: &OperationStore) -> Option<u64> {
        let record = store.record(self.operation);
        let cost = record
            .cost
            .filter(|cost| record.mode == CostMode::DuringCharge && record.paid < cost.amount)?;
        if record.waiting_for_funds || record.held {
            return None;
        }
        let clock = record.clock?;
        clock.deadline(clock.next_payment_work(cost.amount, record.paid))
    }

    fn snapshot(&self, store: &OperationStore) -> ProductionOrderSnapshot {
        let record = store.record(self.operation);
        ProductionOrderSnapshot {
            id: self.id,
            ability: record.ability,
            payer: record.payer,
            due_frame: if record.held || self.casting {
                None
            } else {
                self.retry_due.or_else(|| {
                    record
                        .clock
                        .and_then(|clock| clock.deadline(clock.duration_units()))
                })
            },
        }
    }
}
struct Lane {
    key: QueueKey,
    index: usize,
    factory: SlotHandle,
    due: u64,
    charge_due: Option<u64>,
    orders: VecDeque<Order>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ready {
    due: u64,
    factory: SlotHandle,
    index: usize,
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
    ready: SlotDeadlineHeap<Ready>,
    charge_schedule: crate::abilities::charge::ChargeSchedule,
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

impl SlotDeadline for Ready {
    fn owner(self) -> SlotHandle {
        SlotHandle {
            slot: u32::try_from(self.index).expect("bounded queue index"),
            generation: 0,
        }
    }
    fn frame(self) -> u64 {
        self.due
    }
}
impl Production {
    fn schedule(&mut self, ready: Ready) {
        self.ready.set(ready);
    }
    fn unschedule(&mut self, ready: Ready) {
        if self.ready.get(ready.owner()) == Some(ready) {
            self.ready.remove(ready.owner());
        }
    }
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
            h.u64(lane.due);
            h.u64(lane.orders.len() as u64);
            for order in &lane.orders {
                h.u64(order.id.0);
                h.u32(order.operation.slot);
                h.u32(order.operation.generation);
                h.u32(order.factory.slot);
                h.u32(order.factory.generation);
                if let Some(due) = order.retry_due {
                    h.u8(1);
                    h.u64(due);
                } else {
                    h.u8(0);
                }
                h.u8(order.casting as u8);
            }
        }
        h.u64(u64::MAX);
        // The heap is a derived index; lane deadlines encode its canonical contents.
        h.u64(self.ready.len() as u64);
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
            .map(|order| order.snapshot(&self.operation_store))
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
            .map(|order| order.snapshot(&self.operation_store))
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
            .find(|order| order.id == id)
            .map(|order| order.snapshot(&self.operation_store))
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
                self.production.unschedule(Ready {
                    due: lane.due,
                    factory,
                    index,
                });
                self.production
                    .charge_schedule
                    .remove(charge::lane_owner(index));
                lane.charge_due = None;
                for order in &mut lane.orders {
                    if let Some(clock) = &mut self.operation_store.record_mut(order.operation).clock
                    {
                        clock.change_rate(self.frame, 0);
                    }
                }
                lane.due = lane
                    .orders
                    .iter()
                    .filter_map(|order| order.due(&self.operation_store))
                    .min()
                    .unwrap_or(u64::MAX);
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

    fn refund_orders(&mut self, orders: impl IntoIterator<Item = Order>) {
        let mut refunds: Vec<_> = orders
            .into_iter()
            .filter_map(|order| {
                let record = self.operation_store.record(order.operation);
                if record.paid <= 0 || record.refund_committed {
                    return None;
                }
                record
                    .cost
                    .map(|cost| ((record.payer, cost.counter), i128::from(record.paid)))
            })
            .collect();
        refunds.sort_unstable_by_key(|entry| entry.0);
        let mut index = 0;
        while index < refunds.len() {
            let ((payer, counter), mut amount) = refunds[index];
            index += 1;
            while index < refunds.len() && refunds[index].0 == (payer, counter) {
                amount += refunds[index].1;
                index += 1;
            }
            let target = SlotTarget::House(payer);
            if let Some(value) = self.counter_candidate(target, counter, amount) {
                self.set_counter(target, counter, value);
                self.operation_counter_events
                    .push(Event::counter(target, counter, 0));
            }
        }
    }
    pub(super) fn production_refunds(
        &self,
        factory: SlotHandle,
        mut add: impl FnMut(HouseId, CounterId, i64),
    ) {
        if let Some(lane) = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
        {
            for order in &lane.orders {
                if order.casting && self.queued_cast_committing(factory, lane.index, order.id) {
                    continue;
                }
                let record = self.operation_store.record(order.operation);
                if !record.refund_committed
                    && let Some(AbilityCost { counter, .. }) = record.cost
                {
                    add(record.payer, counter, record.paid);
                }
            }
        }
    }
    fn reschedule_next(&mut self, mut lane: Lane) {
        let charge_owner = charge::lane_owner(lane.index);
        self.production.charge_schedule.remove(charge_owner);
        if lane.orders.is_empty() {
            self.production.active_lanes.set(lane.index, false);
            return;
        }
        let manager_id = self.rules.abilities[self
            .operation_store
            .record(lane.orders[0].operation)
            .ability
            .0 as usize]
            .queue_manager
            .unwrap();
        let manager = &self.rules.queue_managers[manager_id.0 as usize];
        let concurrency = match manager.mode {
            Some(QueueMode::MultiThreadParallel) => usize::from(manager.concurrency.unwrap_or(1)),
            _ => 1,
        };
        let available = match lane.key {
            QueueKey::Entity(..) => {
                let spatial = self.is_spatial(lane.factory);
                let speed = if spatial {
                    self.combined_modifier(lane.factory, engine_schema::ModifierKind::BuildSpeed)
                } else {
                    0
                };
                for order in lane.orders.iter_mut().take(concurrency) {
                    let record = self.operation_store.record_mut(order.operation);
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
                lane.due = lane
                    .orders
                    .iter()
                    .filter_map(|order| order.due(&self.operation_store))
                    .min()
                    .unwrap_or(u64::MAX);
                lane.charge_due = if spatial {
                    lane.orders
                        .iter()
                        .take(concurrency)
                        .filter_map(|order| order.charge_due(&self.operation_store))
                        .min()
                } else {
                    None
                };
                spatial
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
                        order.factory = factory;
                        self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed)
                    } else {
                        0
                    };
                    let record = self.operation_store.record_mut(order.operation);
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
                lane.charge_due = assignments
                    .iter()
                    .filter_map(|&(index, _)| lane.orders[index].charge_due(&self.operation_store))
                    .min();
                let next = assignments
                    .iter()
                    .filter_map(|&(index, factory)| {
                        let order = lane.orders[index];
                        order
                            .due(&self.operation_store)
                            .map(|due| (due, order.id, factory))
                    })
                    .min_by_key(|entry| (entry.0, entry.1));
                if let Some((due, _, factory)) = next {
                    lane.due = due;
                    lane.factory = factory;
                    true
                } else {
                    lane.due = u64::MAX;
                    false
                }
            }
        };
        if let Some(due) = lane.charge_due {
            self.production.charge_schedule.set_due(
                crate::abilities::Ready {
                    due,
                    caster: charge_owner,
                },
                self.frame,
            );
        }
        let ready = Ready {
            due: lane.due,
            factory: lane.factory,
            index: lane.index,
        };
        let index = lane.index;
        self.production.active_lanes.set(index, true);
        self.production.lanes[index] = Some(lane);
        if ready.due != u64::MAX && available {
            self.production.schedule(ready);
        }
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
        let old = Ready {
            due: lane.due,
            factory,
            index: lane.index,
        };
        for order in &mut lane.orders {
            let record = self.operation_store.record_mut(order.operation);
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
        self.production.unschedule(old);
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
        let Some(pos) = lane.orders.iter().position(|order| order.id == id) else {
            self.production.lanes[index] = Some(lane);
            return false;
        };
        let order = lane.orders.remove(pos).expect("validated production order");
        if order.casting && cancel_session {
            self.cancel_queued_cast(order.factory, index, id);
        }
        self.unregister_waiting_order(&lane, order);
        self.release_production_capacity(self.operation_store.record(order.operation).payer, 1);
        self.production.unschedule(Ready {
            due: lane.due,
            factory: lane.factory,
            index: lane.index,
        });
        self.reschedule_next(lane);
        if refund {
            self.refund_orders([order]);
        }
        self.operation_store.release(order.operation);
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
        self.production.unschedule(Ready {
            due: lane.due,
            factory,
            index: lane.index,
        });
        self.production.active_lanes.set(lane.index, false);
        self.production
            .charge_schedule
            .remove(charge::lane_owner(lane.index));
        // A successful final cast may itself destroy its factory. Keep that
        // order and session alive until the current transaction returns.
        let mut committing = VecDeque::new();
        let mut removed = VecDeque::new();
        for order in lane.orders.drain(..) {
            if order.casting && self.queued_cast_executing(factory, lane.index, order.id) {
                committing.push_back(order);
            } else {
                removed.push_back(order);
            }
        }
        for order in &removed {
            if order.casting {
                self.cancel_queued_cast(order.factory, lane.index, order.id);
            }
        }
        for order in &removed {
            let record = self.operation_store.record(order.operation);
            if record.waiting_for_funds
                && let Some(cost) = record.cost
            {
                self.production
                    .charge_schedule
                    .unblock((record.payer, cost.counter), charge::lane_owner(lane.index));
            }
        }
        if let Some(order) = removed.front() {
            self.release_production_capacity(
                self.operation_store.record(order.operation).payer,
                removed.len(),
            );
        }
        if refund {
            self.refund_orders(removed.iter().copied());
        }
        for order in removed {
            self.operation_store.release(order.operation);
        }
        if !committing.is_empty() {
            lane.orders = committing;
            lane.due = u64::MAX;
            lane.charge_due = None;
            self.production.active_lanes.set(lane.index, true);
            let index = lane.index;
            self.production.lanes[index] = Some(lane);
        }
    }
}
