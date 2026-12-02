// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse single-lane production queues and their deterministic ready schedule.

mod admission;
mod advance;
mod house;
mod request;

use super::*;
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
    ability: AbilityId,
    payer: HouseId,
    factory: SlotHandle,
    cost: Option<AbilityCost>,
    clock: Option<crate::work_clock::WorkClock>,
    retry_due: Option<u64>,
}
impl Order {
    fn due(self) -> Option<u64> {
        self.retry_due.or_else(|| {
            self.clock
                .and_then(|clock| clock.deadline(clock.duration_units()))
        })
    }
}
struct Lane {
    key: QueueKey,
    index: usize,
    factory: SlotHandle,
    due: u64,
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
                h.u32(order.ability.0);
                h.u32(order.payer.0);
                h.u32(order.factory.slot);
                h.u32(order.factory.generation);
                if let Some(clock) = order.clock {
                    h.u8(1);
                    clock.hash(h);
                } else {
                    h.u8(0);
                }
                if let Some(due) = order.retry_due {
                    h.u8(1);
                    h.u64(due);
                } else {
                    h.u8(0);
                }
                if let Some(AbilityCost { counter, amount }) = order.cost {
                    h.u8(1);
                    h.u32(counter.0);
                    h.i64(amount);
                } else {
                    h.u8(0);
                }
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

pub(super) fn ability_supported(rules: &Rules, ability: AbilityId, has_map: bool) -> bool {
    let Some(def) = rules.abilities.get(ability.0 as usize) else {
        return false;
    };
    let Some(manager) = def
        .queue_manager
        .and_then(|id| rules.queue_managers.get(id.0 as usize))
    else {
        return false;
    };
    let Some(child) = def
        .produce_entity
        .and_then(|id| rules.templates().get(id.0 as usize))
    else {
        return false;
    };
    has_map
        && match manager.mode {
            Some(QueueMode::SingleThread) => manager.concurrency.is_none_or(|n| n == 1),
            Some(QueueMode::MultiThreadParallel) => manager.concurrency.is_some_and(|n| n > 0),
            None => false,
        }
        && manager
            .scope
            .is_none_or(|scope| matches!(scope, Scope::Entity | Scope::House))
        && manager.capacity.is_none_or(|n| n > 0)
        && !manager.exit_offsets.is_empty()
        && manager.exit_offsets.len() <= 256
        && def.charge_time.is_some_and(|n| n > 0)
        && match def.trigger_mode {
            Some(TriggerMode::Active) => true,
            Some(TriggerMode::Auto) => {
                def.cost.is_some() && def.cost_mode == Some(CostMode::Prepay)
            }
            _ => false,
        }
        && if def.trigger_mode == Some(TriggerMode::Auto) {
            auto_production::start_conditions_supported(rules, ability)
        } else {
            conditions::supported_list(rules, &def.start_conditions, &|condition| {
                target_filter::condition_supported(rules, condition)
            })
        }
        && def.cost_mode.is_none_or(|mode| mode == CostMode::Prepay)
        && def.cost.is_none_or(|cost| {
            cost.amount > 0
                && def.cost_mode == Some(CostMode::Prepay)
                && rules
                    .counters()
                    .get(cost.counter.0 as usize)
                    .is_some_and(|counter| counter.scope == Scope::House)
        })
        && child.locomotor.is_none_or(|id| {
            rules
                .locomotors
                .get(id.0 as usize)
                .is_some_and(|locomotor| {
                    locomotor.mode == Some(engine_schema::LocomotorMode::GroundTrack)
                })
        })
        && def.target_filter.is_none()
        && def.cooldown.is_none()
        && def.effects.is_empty()
        && def.cast_steps.is_empty()
        && def.data_links.len() <= 16
        && def
            .data_links
            .iter()
            .all(|&id| data_link::supported(rules, id))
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
            .map(|order| ProductionOrderSnapshot {
                id: order.id,
                ability: order.ability,
                payer: order.payer,
                due_frame: order.due(),
            })
            .collect()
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

    /// Remove an off-map factory from the ready heap without changing its escrow or deadline.
    pub(super) fn pause_factory_production(&mut self, factory: SlotHandle) {
        let ready = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
            .map(|lane| Ready {
                due: lane.due,
                factory,
                index: lane.index,
            });
        if let Some(ready) = ready {
            self.production.unschedule(ready);
        }
        self.auto_production.wake_factory(factory);
    }

    /// Reinsert the preserved deadline after the factory has regained map occupancy.
    pub(super) fn resume_factory_production(&mut self, factory: SlotHandle) {
        let ready = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
            .map(|lane| Ready {
                due: lane.due,
                factory,
                index: lane.index,
            });
        if let Some(ready) = ready.filter(|ready| ready.due != u64::MAX) {
            self.production.schedule(ready);
        }
        self.auto_production.wake_factory(factory);
    }

    fn refund_orders(&mut self, orders: impl IntoIterator<Item = Order>) {
        let mut refunds: Vec<_> = orders
            .into_iter()
            .filter_map(|order| {
                order
                    .cost
                    .map(|cost| ((order.payer, cost.counter), i128::from(cost.amount)))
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
                if let Some(AbilityCost { counter, amount }) = order.cost {
                    add(order.payer, counter, amount);
                }
            }
        }
    }
    fn reschedule_next(&mut self, mut lane: Lane) {
        if lane.orders.is_empty() {
            self.production.active_lanes.set(lane.index, false);
            return;
        }
        let manager_id = self.rules.abilities[lane.orders[0].ability.0 as usize]
            .queue_manager
            .unwrap();
        let manager = &self.rules.queue_managers[manager_id.0 as usize];
        let concurrency = match manager.mode {
            Some(QueueMode::MultiThreadParallel) => usize::from(manager.concurrency.unwrap_or(1)),
            _ => 1,
        };
        let available = match lane.key {
            QueueKey::Entity(..) => {
                let speed =
                    self.combined_modifier(lane.factory, engine_schema::ModifierKind::BuildSpeed);
                for order in lane.orders.iter_mut().take(concurrency) {
                    if order.clock.is_none() {
                        let charge = self.rules.abilities[order.ability.0 as usize]
                            .charge_time
                            .unwrap() as u64;
                        order.clock =
                            Some(crate::work_clock::WorkClock::new(charge, self.frame, speed));
                    }
                }
                lane.due = lane
                    .orders
                    .iter()
                    .filter_map(|order| order.due())
                    .min()
                    .unwrap_or(u64::MAX);
                self.is_spatial(lane.factory)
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
                    if let Some(clock) = &mut order.clock {
                        clock.change_rate(self.frame, speed);
                    } else if selected.is_some() {
                        let charge = self.rules.abilities[order.ability.0 as usize]
                            .charge_time
                            .unwrap() as u64;
                        order.clock =
                            Some(crate::work_clock::WorkClock::new(charge, self.frame, speed));
                    }
                }
                let next = assignments
                    .iter()
                    .filter_map(|&(index, factory)| {
                        let order = lane.orders[index];
                        order.due().map(|due| (due, order.id, factory))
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
        let speed = self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed);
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
            if let Some(clock) = &mut order.clock {
                clock.change_rate(self.frame, speed);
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
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return false;
        };
        if lane.factory != factory
            && !matches!(lane.key, QueueKey::House(house, _) if self.owner_slot(factory) == Some(house))
        {
            self.production.lanes[index] = Some(lane);
            return false;
        }
        let Some(pos) = lane.orders.iter().position(|order| order.id == id) else {
            self.production.lanes[index] = Some(lane);
            return false;
        };
        let order = lane.orders.remove(pos).expect("validated production order");
        self.release_production_capacity(order.payer, 1);
        self.refund_orders([order]);
        self.production.unschedule(Ready {
            due: lane.due,
            factory: lane.factory,
            index: lane.index,
        });
        self.reschedule_next(lane);
        true
    }
    pub(super) fn remove_factory_production(&mut self, factory: SlotHandle, refund: bool) {
        let Some(lane) = self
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
        self.release_production_capacity(lane.orders[0].payer, lane.orders.len());
        if refund {
            self.refund_orders(lane.orders);
        }
    }
}
