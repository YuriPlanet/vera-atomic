// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse single-lane production queues and their deterministic ready schedule.

mod admission;
mod advance;
mod birth;
pub(crate) mod cancellation;
mod charge;
mod handoff;
mod hold;
mod house;
mod payer;
mod query;
mod queued_cast;
mod quota;
mod registry;
mod request;
mod track;
mod validation;
mod view;

pub(crate) use birth::AbilityBirthPlan;
pub(crate) use registry::LaneHandle;
pub(crate) use validation::{
    ability_supported, validate_ability, validate_ability_birth, validate_ability_birth_for,
    validate_queue_fields_after_cast,
};
pub use view::ProductionOperationView;

use super::*;
use crate::operation_store::{
    OperationHandle, OperationStore, PayerAccount, QueueOperation, QueuePhase, TriggerContext,
};
use crate::slot_deadline::SlotDeadlineHeap;
use engine_schema::{AbilityCost, AbilityId, QueueManagerId, TriggerMode};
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
    pub(crate) trigger: TriggerContext,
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
    handle: LaneHandle,
    factory: SlotHandle,
    ready: Option<OperationHandle>,
    charge: Option<OperationHandle>,
    orders: VecDeque<OperationHandle>,
}
#[derive(Clone, Copy)]
pub(crate) struct ProducedNotice {
    factory: SlotHandle,
    child: SlotHandle,
    payer: HouseId,
    ability: AbilityId,
    eject_pending: bool,
}
impl ProducedNotice {
    pub(crate) fn new(
        factory: SlotHandle,
        child: SlotHandle,
        payer: HouseId,
        ability: AbilityId,
    ) -> Self {
        Self {
            factory,
            child,
            payer,
            ability,
            eject_pending: true,
        }
    }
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
pub(crate) struct Production {
    tracks: track::Tracks,
    house_factories: house::HouseFactories,
    registry: registry::LaneRegistry,
    lanes: Vec<Option<Lane>>,
    active_lanes: storage::BitSet,
    ready: SlotDeadlineHeap<OperationHandle>,
    charge_schedule: crate::abilities::charge::ChargeSchedule<OperationHandle>,
    charge_started: bool,
    next_id: u64,
    exhausted: bool,
    limits: quota::ProductCounts,
    count: usize,
    produced_notice: Option<ProducedNotice>,
    work: ProductionWork,
    diagnostics: Vec<ProductionDiagnostic>,
}

/// Maximum number of factories that can attempt an exit per frame.
pub const MAX_PRODUCTION_ATTEMPTS_PER_FRAME: usize = 256;
pub const MAX_PRODUCTION_EXIT_CELL_WORK: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionDiagnosticKind {
    InvalidHouse,
    InvalidFactory,
    NotOwner,
    AbilityNotMounted,
    QueueFull,
    ProductLimit,
    ServiceFull,
    ConditionDenied,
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
    pub(crate) fn hash(&self, h: &mut hash::Fnv) {
        self.registry.hash(h);
        self.limits.hash(h);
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
        self.tracks.hash(h);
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
            self.production.charge_schedule.remove_by(operation, |op| {
                production_charge_key(store, &self.rules, op)
            });
        }
    }

    fn schedule_production_lane(&mut self, lane: &Lane) {
        let store = &self.operation_store;
        if let Some(operation) = lane.charge {
            let due = operation
                .charge_due(store, &self.rules)
                .expect("scheduled charge");
            self.production
                .charge_schedule
                .set_due_by(operation, due, self.frame, |op| {
                    production_charge_key(store, &self.rules, op)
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
    pub(crate) fn reset_production_work(&mut self) {
        self.production.work = ProductionWork::default();
        self.production.diagnostics.clear();
        self.production.charge_started = false;
    }
    /// Settle active work at entry, then freeze it while off map.
    pub(crate) fn pause_factory_production(&mut self, factory: SlotHandle) {
        for handle in self.production.registry.entity_lanes(factory) {
            let index = handle.slot as usize;
            if let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) {
                self.unschedule_production_lane(&lane);
                lane.ready = None;
                lane.charge = None;
                for order in &lane.orders {
                    if let Some(clock) = &mut self.operation_store.record_mut(*order).clock {
                        clock.change_rate(self.frame, 0);
                    }
                }
                self.production.lanes[index] = Some(lane);
            }
        }
        self.auto_production.wake_factory(factory);
    }

    /// Resume with the current build speed and the remaining work.
    pub(crate) fn resume_factory_production(&mut self, factory: SlotHandle) {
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
            .flat_map(|order| {
                self.operation_refund_credits(*self.operation_store.record(order), retiring)
            })
            .collect();
        self.credit_operation_refunds(&mut refunds);
    }
    pub(crate) fn visit_production_refund_operations(
        &self,
        factory: SlotHandle,
        mut visit: impl FnMut(OperationHandle),
    ) {
        self.visit_local_orders(factory, |order| {
            let record = self.operation_store.record(order);
            if !record.refund_committed && record.payment.is_some() {
                visit(order);
            }
        });
    }

    pub(crate) fn visit_local_orders(
        &self,
        factory: SlotHandle,
        mut visit: impl FnMut(OperationHandle),
    ) {
        for lane in self
            .production
            .registry
            .entity_lanes(factory)
            .into_iter()
            .filter_map(|handle| self.lane(handle))
        {
            for order in &lane.orders {
                let queue = order.queue(&self.operation_store);
                if queue.casting() && self.operation_committing(*order) {
                    continue;
                }
                visit(*order);
            }
        }
    }
    // Price expressions are validated as owner/global only. Both the live
    // quote and the first positive tick use exactly this event and rounding.
    fn opening_quote(
        &self,
        house: HouseId,
        ability: &engine_schema::AbilityDef,
        mut basis: crate::operation_store::PaymentBasis,
    ) -> Option<crate::operation_store::PaymentBasis> {
        let id = ability.cost_scale()?;
        let event = Event {
            bucket: None,
            subject: SlotTarget::House(house),
            source: None,
            caster_house: Some(house),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        let scale = self
            .eval_bits(event, engine_schema::ValueInput::Expr(id))
            .expect("validated owner-only price expression")
            .clamp(0, i128::from(i64::MAX)) as i64;
        basis.locked_scale = Some(scale);
        if let [line] = ability.costs() {
            basis.units = basis.quote(line.amount);
        }
        Some(basis)
    }

    fn reschedule_next(&mut self, mut lane: Lane) {
        lane.ready = None;
        lane.charge = None;
        if lane.orders.is_empty() {
            self.production
                .active_lanes
                .set(lane.handle.slot as usize, false);
            self.production.registry.release(lane.handle);
            return;
        }
        // The lane owns the initial work only. Once mounted, the cast owns
        // its own clock, including all subsequent installments and shots.
        let assignments = self.lane_assignments(&lane);
        let mut next = assignments.iter().peekable();
        let mut ready = None;
        let mut charge = None;
        for (index, &order) in lane.orders.iter().enumerate() {
            let factory = next
                .next_if(|(i, _)| *i == index)
                .map(|&(_, factory)| factory);
            let record = self.operation_store.record(order);
            if !record.queue_owns_clock() {
                continue;
            }
            let Some(factory) = factory else {
                if let Some(clock) = &mut self.operation_store.record_mut(order).clock {
                    clock.change_rate(self.frame, 0);
                }
                continue;
            };
            let rate = if record.held || record.waiting_on.is_some() {
                0
            } else {
                self.ability_charge_rate(factory, record.ability)
            };
            // A queued order can already have a clock while held or stopped.
            // Freeze the immutable rule bill at its first positive work rate.
            let quote = if rate > 0 && record.payment.is_some_and(|p| p.locked_scale.is_none()) {
                let ability = &self.rules.abilities[record.ability.0 as usize];
                self.opening_quote(
                    record.initiator_house,
                    ability,
                    record.payment.expect("priced operation"),
                )
            } else {
                None
            };
            let record = self.operation_store.record_mut(order);
            if let Some(quote) = quote {
                record.payment = Some(quote);
            }
            let queue = record.queue.as_mut().expect("queued operation");
            if record.trigger.weapon().is_none() {
                queue.factory = Some(factory);
            }
            let id = queue.id;
            if let Some(clock) = &mut record.clock {
                clock.change_rate(self.frame, rate);
            } else {
                let duration = self.rules.abilities[record.ability.0 as usize]
                    .charge_time
                    .unwrap_or(0) as u64;
                record.clock = Some(crate::work_clock::WorkClock::new(
                    duration, self.frame, rate,
                ));
            }
            if let Some(due) = order.due(&self.operation_store)
                && ready.is_none_or(|(key, _, _)| (due, id) < key)
            {
                ready = Some(((due, id), order, factory));
            }
            if let Some(due) = order.charge_due(&self.operation_store, &self.rules)
                && charge.is_none_or(|(key, _)| (due, id) < key)
            {
                charge = Some(((due, id), order));
            }
        }
        if let Some((_, order, factory)) = ready {
            lane.ready = Some(order);
            lane.factory = factory;
        }
        lane.charge = charge.map(|(_, order)| order);
        self.schedule_production_lane(&lane);
        let index = lane.handle.slot as usize;
        self.production.active_lanes.set(index, true);
        self.production.lanes[index] = Some(lane);
    }
}

fn production_ready_key(
    store: &OperationStore,
    operation: OperationHandle,
) -> (u64, SlotHandle, LaneHandle) {
    let queue = operation.queue(store);
    (
        operation.due(store).unwrap_or(u64::MAX),
        operation.executor(store),
        queue.lane,
    )
}

fn production_charge_key(
    store: &OperationStore,
    rules: &engine_schema::Rules,
    operation: OperationHandle,
) -> (u64, LaneHandle) {
    (
        operation.charge_due(store, rules).unwrap_or(u64::MAX),
        operation.queue(store).lane,
    )
}
