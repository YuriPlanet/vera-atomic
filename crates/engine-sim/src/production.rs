// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse single-lane production queues and their deterministic ready schedule.

use super::*;
use engine_schema::{AbilityCost, AbilityId, CostMode, QueueMode, TriggerMode};
use std::collections::VecDeque;

/// Monotonic simulation-local identifier; IDs are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductionOrderId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionOrderSnapshot {
    pub id: ProductionOrderId,
    pub ability: AbilityId,
    pub payer: HouseId,
    /// Only the active order has a deadline.
    pub due_frame: Option<u64>,
}

#[derive(Clone, Copy)]
struct Order {
    id: ProductionOrderId,
    ability: AbilityId,
    payer: HouseId,
    cost: Option<AbilityCost>,
}
struct Lane {
    factory: SlotHandle,
    due: u64,
    orders: VecDeque<Order>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ready {
    due: u64,
    factory: SlotHandle,
}
#[derive(Clone, Copy)]
struct ProducedNotice {
    factory: SlotHandle,
    child: SlotHandle,
    payer: HouseId,
    ability: AbilityId,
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
    lanes: Vec<Option<Lane>>,
    ready: ReadyQueue,
    next_id: u64,
    exhausted: bool,
    count: usize,
    produced_notice: Option<ProducedNotice>,
    counter_events: Vec<Event>,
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

#[derive(Default)]
struct ReadyQueue {
    heap: Vec<Ready>,
    indices: Vec<Option<usize>>,
}
impl ReadyQueue {
    fn swap(&mut self, a: usize, b: usize) {
        self.heap.swap(a, b);
        self.indices[self.heap[a].factory.slot as usize] = Some(a);
        self.indices[self.heap[b].factory.slot as usize] = Some(b);
    }
    fn up(&mut self, mut i: usize) -> usize {
        while i > 0 {
            let parent = (i - 1) / 2;
            if self.heap[parent] <= self.heap[i] {
                break;
            }
            self.swap(parent, i);
            i = parent;
        }
        i
    }
    fn down(&mut self, mut i: usize) {
        loop {
            let left = i * 2 + 1;
            if left >= self.heap.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right] < self.heap[left] {
                right
            } else {
                left
            };
            if self.heap[i] <= self.heap[child] {
                break;
            }
            self.swap(i, child);
            i = child;
        }
    }
    fn insert(&mut self, ready: Ready) {
        let slot = ready.factory.slot as usize;
        if self.indices.len() <= slot {
            self.indices.resize(slot + 1, None);
        }
        debug_assert!(self.indices[slot].is_none());
        let i = self.heap.len();
        self.heap.push(ready);
        self.indices[slot] = Some(i);
        self.up(i);
    }
    fn remove(&mut self, ready: Ready) {
        let slot = ready.factory.slot as usize;
        let Some(i) = self.indices.get(slot).copied().flatten() else {
            return;
        };
        if self.heap[i] != ready {
            return;
        }
        self.indices[slot] = None;
        self.heap.swap_remove(i);
        if i < self.heap.len() {
            self.indices[self.heap[i].factory.slot as usize] = Some(i);
            let i = self.up(i);
            self.down(i);
        }
    }
    fn pop_due(&mut self, frame: u64) -> Option<Ready> {
        let ready = *self.heap.first()?;
        if ready.due > frame {
            return None;
        }
        self.remove(ready);
        Some(ready)
    }
}
impl Production {
    fn schedule(&mut self, ready: Ready) {
        self.ready.insert(ready);
    }
    fn unschedule(&mut self, ready: Ready) {
        self.ready.remove(ready);
    }
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        h.u64(self.next_id);
        h.u8(self.exhausted as u8);
        h.u64(self.count as u64);
        h.u64(self.lanes.len() as u64);
        for lane in &self.lanes {
            let Some(lane) = lane else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            h.u32(lane.factory.slot);
            h.u32(lane.factory.generation);
            h.u64(lane.due);
            h.u64(lane.orders.len() as u64);
            for order in &lane.orders {
                h.u64(order.id.0);
                h.u32(order.ability.0);
                h.u32(order.payer.0);
                if let Some(AbilityCost { counter, amount }) = order.cost {
                    h.u8(1);
                    h.u32(counter.0);
                    h.i64(amount);
                } else {
                    h.u8(0);
                }
            }
        }
        // The heap is a derived index; lane deadlines encode its canonical contents.
        h.u64(self.ready.heap.len() as u64);
        if let Some(notice) = self.produced_notice {
            h.u8(1);
            h.u32(notice.factory.slot);
            h.u32(notice.factory.generation);
            h.u32(notice.child.slot);
            h.u32(notice.child.generation);
            h.u32(notice.ability.0);
            h.u32(notice.payer.0);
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
        && manager.mode == Some(QueueMode::SingleThread)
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
        && auto_production::start_conditions_supported(rules, ability)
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
        && def.auto_charge.is_none()
        && def.cast_steps.is_empty()
        && def.cancel_on_right_click.is_none()
        && def.on_cancel_effect.is_empty()
        && data_link::rally_supported(rules, ability)
        && def
            .data_link
            .is_none_or(|id| data_link::supported(rules, id))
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
    fn production_reject(&mut self, kind: ProductionDiagnosticKind) {
        self.production
            .diagnostics
            .push(ProductionDiagnostic { kind });
    }
    pub(super) fn request_production(
        &mut self,
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Event> {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
            return None;
        }
        let Some(factory) = self.registry.get(caster) else {
            self.production_reject(ProductionDiagnosticKind::InvalidFactory);
            return None;
        };
        if self.owner_slot(factory) != Some(house) {
            self.production_reject(ProductionDiagnosticKind::NotOwner);
            return None;
        }
        let template = self
            .template_slot(factory)
            .expect("registered live factory");
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            self.production_reject(ProductionDiagnosticKind::AbilityNotMounted);
            return None;
        }
        let def = &self.rules.abilities[ability.0 as usize];
        if def.trigger_mode != Some(TriggerMode::Active) {
            self.production_reject(ProductionDiagnosticKind::Unsupported);
            return None;
        }
        if self.production.count >= MAX_ENTITIES {
            self.production_reject(ProductionDiagnosticKind::WorldQueueFull);
            return None;
        }
        let Some((payer, cost)) = self.production_candidate(factory, ability) else {
            let full = self
                .rules
                .abilities
                .get(ability.0 as usize)
                .and_then(|def| def.queue_manager)
                .and_then(|id| self.rules.queue_managers.get(id.0 as usize))
                .map(|manager| manager.capacity.unwrap_or(1))
                .is_some_and(|capacity| {
                    self.production
                        .lanes
                        .get(factory.slot as usize)
                        .and_then(Option::as_ref)
                        .is_some_and(|lane| lane.orders.len() >= capacity as usize)
                });
            self.production_reject(if full {
                ProductionDiagnosticKind::QueueFull
            } else {
                ProductionDiagnosticKind::Unsupported
            });
            return None;
        };
        if let Some(AbilityCost { counter, amount }) = cost {
            let old = self
                .counter_slot(SlotTarget::House(payer), counter)
                .expect("validated house counter");
            if i128::from(old) - i128::from(amount)
                < i128::from(self.rules.counters()[counter.0 as usize].min)
            {
                self.production_reject(ProductionDiagnosticKind::InsufficientFunds);
                return None;
            }
        }
        let context = Event {
            bucket: None,
            subject: SlotTarget::Entity(factory),
            source: Some(factory),
            caster_house: Some(house),
            target: Some(factory),
            depth: 0,
            sequence_parent: None,
        };
        let remaining = &mut self.production.admission_work[house.0 as usize];
        let mut budget = *remaining;
        let allowed = def.start_conditions.iter().try_for_each(|&condition| {
            match self.target_condition(context, condition, &mut budget) {
                Ok(true) => Ok(()),
                Ok(false) => Err(ProductionDiagnosticKind::Unsupported),
                Err(()) => Err(ProductionDiagnosticKind::AdmissionWorkLimit),
            }
        });
        self.production.admission_work[house.0 as usize] = budget;
        if let Err(reason) = allowed {
            self.production_reject(reason);
            return None;
        }
        self.admit_production(factory, ability)
            .and_then(|(_, counter)| {
                counter.map(|counter| Event::counter(SlotTarget::House(payer), counter, 0))
            })
    }
    pub(super) fn request_cancel_production(
        &mut self,
        house: HouseId,
        factory: EntityId,
        order: ProductionOrderId,
    ) {
        if house.0 as usize >= self.houses.len() {
            self.production_reject(ProductionDiagnosticKind::InvalidHouse);
            return;
        }
        let Some(factory) = self.registry.get(factory) else {
            self.production_reject(ProductionDiagnosticKind::InvalidFactory);
            return;
        };
        if self.owner_slot(factory) != Some(house) {
            self.production_reject(ProductionDiagnosticKind::NotOwner);
            return;
        }
        if !self.cancel_production(factory, order) {
            self.production_reject(ProductionDiagnosticKind::InvalidOrder);
        }
    }
    pub(super) fn collect_production_counter_roots(&mut self) {
        self.roots.append(&mut self.production.counter_events);
    }
    /// Snapshot in execution order. A stale entity or idle factory has an empty queue.
    pub fn production_queue(&self, factory: EntityId) -> Vec<ProductionOrderSnapshot> {
        let Some(factory) = self.registry.get(factory) else {
            return Vec::new();
        };
        let Some(lane) = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
        else {
            return Vec::new();
        };
        lane.orders
            .iter()
            .enumerate()
            .map(|(i, order)| ProductionOrderSnapshot {
                id: order.id,
                ability: order.ability,
                payer: order.payer,
                due_frame: (i == 0).then_some(lane.due),
            })
            .collect()
    }

    pub(super) fn production_idle(&self, factory: SlotHandle) -> bool {
        self.production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .is_none_or(|lane| lane.factory != factory)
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
            });
        if let Some(ready) = ready {
            self.production.schedule(ready);
        }
        self.auto_production.wake_factory(factory);
    }

    /// Check live admission for an ability mounted and validated at initialization.
    fn production_candidate(
        &self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(HouseId, Option<AbilityCost>)> {
        if self.map.is_none()
            || !self.is_alive_slot(factory)
            || self.production.exhausted
            || self.production.count >= MAX_ENTITIES
        {
            return None;
        }
        let payer = self.owner_slot(factory)?;
        if self.spatial_pose_slot(factory)?.layer != Layer::Ground {
            return None;
        }
        let template = self.template_slot(factory)?;
        let locomotor = self.rules.templates()[template.0 as usize].locomotor;
        if locomotor.is_some_and(|id| {
            self.rules
                .locomotors
                .get(id.0 as usize)
                .is_none_or(|l| l.mode != Some(engine_schema::LocomotorMode::GroundTrack))
        }) {
            return None;
        }
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let manager = self
            .rules
            .queue_managers
            .get(def.queue_manager?.0 as usize)?;
        let charge = u64::try_from(def.charge_time?).ok()?;
        self.frame.checked_add(charge)?;
        let capacity = usize::from(manager.capacity.unwrap_or(1));
        let used = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            .filter(|lane| lane.factory == factory)
            .map_or(0, |lane| lane.orders.len());
        if let Some(lane) = self
            .production
            .lanes
            .get(factory.slot as usize)
            .and_then(Option::as_ref)
            && self.rules.abilities[lane.orders[0].ability.0 as usize].queue_manager
                != def.queue_manager
        {
            return None;
        }
        (used < capacity).then_some((payer, def.cost))
    }

    /// Commit an already arbitrated order. The caller owns the counter write.
    fn enqueue_prepaid(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<ProductionOrderId> {
        let (payer, cost) = self.production_candidate(factory, ability)?;
        let id = ProductionOrderId(self.production.next_id);
        if let Some(next) = self.production.next_id.checked_add(1) {
            self.production.next_id = next;
        } else {
            self.production.exhausted = true;
        }
        let order = Order {
            id,
            ability,
            payer,
            cost,
        };
        let index = factory.slot as usize;
        if self.production.lanes.len() <= index {
            self.production.lanes.resize_with(index + 1, || None);
        }
        if let Some(lane) = self.production.lanes[index].as_mut() {
            lane.orders.push_back(order);
        } else {
            let due = self
                .frame
                .checked_add(self.rules.abilities[ability.0 as usize].charge_time? as u64)?;
            self.production.lanes[index] = Some(Lane {
                factory,
                due,
                orders: VecDeque::from([order]),
            });
            self.production.schedule(Ready { due, factory });
        }
        self.production.count += 1;
        Some(id)
    }

    /// Atomically admit and charge a request after its caller checks start conditions.
    pub(super) fn admit_production(
        &mut self,
        factory: SlotHandle,
        ability: AbilityId,
    ) -> Option<(ProductionOrderId, Option<CounterId>)> {
        let (payer, cost) = self.production_candidate(factory, ability)?;
        if let Some(AbilityCost { counter, amount }) = cost {
            let target = SlotTarget::House(payer);
            let old = self.counter_slot(target, counter)?;
            let min = self.rules.counters()[counter.0 as usize].min;
            if i128::from(old) - i128::from(amount) < i128::from(min) {
                return None;
            }
        }
        let id = self.enqueue_prepaid(factory, ability)?;
        let changed = cost.and_then(|AbilityCost { counter, amount }| {
            self.add_counter(SlotTarget::House(payer), counter, -amount)
                .then_some(counter)
        });
        Some((id, changed))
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
                self.production
                    .counter_events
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
            return;
        }
        let charge = self.rules.abilities[lane.orders[0].ability.0 as usize]
            .charge_time
            .unwrap() as u64;
        lane.due = self.frame.saturating_add(charge);
        let ready = Ready {
            due: lane.due,
            factory: lane.factory,
        };
        let index = lane.factory.slot as usize;
        self.production.lanes[index] = Some(lane);
        if self.is_spatial(ready.factory) {
            self.production.schedule(ready);
        }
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
        let index = factory.slot as usize;
        let Some(mut lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
            return false;
        };
        if lane.factory != factory {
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
        if pos == 0 {
            self.production.unschedule(Ready {
                due: lane.due,
                factory,
            });
            self.reschedule_next(lane);
        } else {
            self.production.lanes[index] = Some(lane);
        }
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
        });
        self.release_production_capacity(lane.orders[0].payer, lane.orders.len());
        if refund {
            self.refund_orders(lane.orders);
        }
    }

    pub(super) fn advance_production(&mut self, derived: &mut usize, fused: &mut bool) {
        if !*fused && let Some(notice) = self.production.produced_notice.take() {
            self.notify_produced(notice, derived, fused);
        }
        while self.production.work.attempts < MAX_PRODUCTION_ATTEMPTS_PER_FRAME && !*fused {
            let Some(ready) = self.production.ready.pop_due(self.frame) else {
                break;
            };
            let index = ready.factory.slot as usize;
            let valid = self
                .production
                .lanes
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|lane| lane.factory == ready.factory && lane.due == ready.due)
                && self.is_alive_slot(ready.factory);
            if !valid {
                continue;
            }
            // The normal enter hook removes this deadline; defensively leave an
            // unexpected off-map lane dormant until its exit hook restores it.
            if !self.is_spatial(ready.factory) {
                continue;
            }
            self.production.work.attempts += 1;
            let mut lane = self.production.lanes[index]
                .take()
                .expect("validated production lane");
            let order = lane.orders[0];
            let def = &self.rules.abilities[order.ability.0 as usize];
            let template = def.produce_entity.unwrap();
            let manager = &self.rules.queue_managers[def.queue_manager.unwrap().0 as usize];
            let origin = self.position_slot(ready.factory).unwrap().cell_floor();
            let cells = self.rules.templates()[template.0 as usize]
                .footprint
                .len()
                .max(1);
            let mut position = None;
            for &(dx, dy) in &manager.exit_offsets {
                if cells
                    > MAX_PRODUCTION_EXIT_CELL_WORK - self.production.work.exit_cell_budget_used
                {
                    self.production.work.exit_budget_deferred = true;
                    break;
                }
                self.production.work.exit_probes += 1;
                self.production.work.exit_cell_budget_used += cells;
                let Some((x, y)) = origin.x.checked_add(dx).zip(origin.y.checked_add(dy)) else {
                    continue;
                };
                let pos = Position {
                    x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                    y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
                };
                if self.can_spawn_topology(template, pos) {
                    position = Some(pos);
                    break;
                }
            }
            if self.production.work.exit_budget_deferred {
                self.production.lanes[index] = Some(lane);
                self.production.schedule(ready);
                break;
            }
            if let Some(position) =
                position.filter(|_| self.registry.can_allocate() && self.entities.available() > 0)
            {
                let link = def.data_link;
                let pose = SpatialPose {
                    position,
                    z: self.terrain_z(position).unwrap_or(SimFixed::from_bits(0)),
                    layer: Layer::Ground,
                    surface_id: 0,
                };
                let child = self
                    .register_spawn(template, order.payer, pose)
                    .expect("prevalidated production spawn");
                self.spawn_topology(child, template, position);
                if let Some(link) = link {
                    self.materialize_data_link(ready.factory, child, link);
                }
                lane.orders.pop_front();
                self.release_production_capacity(order.payer, 1);
                self.production.work.produced += 1;
                self.reschedule_next(lane);
                let event = Event {
                    bucket: Some(Bucket::Spawn),
                    subject: SlotTarget::Entity(child),
                    source: None,
                    caster_house: Some(order.payer),
                    target: None,
                    depth: 0,
                    sequence_parent: None,
                };
                self.drain_immediate(event, derived, fused);
                self.drain_production_counters(derived, fused);
                let notice = ProducedNotice {
                    factory: ready.factory,
                    child,
                    payer: order.payer,
                    ability: order.ability,
                };
                if *fused {
                    if self.is_alive_slot(child) {
                        self.production.produced_notice = Some(notice);
                    }
                } else {
                    self.notify_produced(notice, derived, fused);
                }
            } else {
                lane.due = self.frame.saturating_add(1);
                self.production.lanes[index] = Some(lane);
                self.production.schedule(Ready {
                    due: self.frame.saturating_add(1),
                    factory: ready.factory,
                });
            }
        }
    }
    fn notify_produced(&mut self, notice: ProducedNotice, derived: &mut usize, fused: &mut bool) {
        if !self.is_alive_slot(notice.child) {
            return;
        }
        if self.is_alive_slot(notice.factory) {
            self.issue_factory_rally(notice.factory, notice.child, notice.ability);
        }
        let event = Event {
            bucket: Some(Bucket::ProducedFromFactory),
            subject: SlotTarget::Entity(notice.child),
            source: self.is_alive_slot(notice.factory).then_some(notice.factory),
            caster_house: Some(notice.payer),
            target: Some(notice.child),
            depth: 0,
            sequence_parent: None,
        };
        self.drain_immediate(event, derived, fused);
        self.drain_production_counters(derived, fused);
    }
    pub(super) fn drain_production_counters(&mut self, derived: &mut usize, fused: &mut bool) {
        while !self.production.counter_events.is_empty() && !*fused {
            let events = std::mem::take(&mut self.production.counter_events);
            for event in events {
                if *fused {
                    break;
                }
                self.drain_immediate(event, derived, fused);
            }
        }
        self.production.counter_events.clear();
    }
}
