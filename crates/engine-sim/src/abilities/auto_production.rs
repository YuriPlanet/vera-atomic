// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, event-woken automatic production using the normal production escrow.

mod local;
mod vacancy;
use crate::slot_deadline::{EntityDeadline, SlotDeadlineHeap};

use super::*;
use crate::operations::{AdmissionOrder, AdmissionResult, OperationAdmission};
use engine_schema::{AbilityId, TriggerMode, ValueInput, ValueOp};

const AUTO_WORK_PER_FRAME: usize = 65_536;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Mount {
    factory: SlotHandle,
    ability: AbilityId,
}
impl Mount {
    fn next_cursor(self) -> u64 {
        ((u64::from(self.factory.slot) << 32) | u64::from(self.ability.0)) + 1
    }
}

#[derive(Clone, Copy)]
struct SlotMount {
    factory: SlotHandle,
    house: HouseId,
    template: TemplateId,
}

pub(crate) struct AutoProduction {
    // Slots and ability profiles never move when another factory is removed.
    slots: Vec<Option<SlotMount>>,
    mounts: Vec<storage::BitSet>,
    mount_counts: Vec<usize>,
    profiles: Vec<Vec<AbilityId>>,
    local_costs: Vec<Vec<CounterId>>,
    vacancies: SlotDeadlineHeap<EntityDeadline>,
    local: local::LocalWake,
    local_first: bool,
    // Inclusive lower bound encoded as (slot << 32) | ability.
    cursors: Vec<u64>,
    dirty: u32,
    // A wake arrived behind the cursor during a partial pass.
    rescan: u32,
    next_house: usize,
    tags: Vec<bool>,
    counters: Vec<bool>,
    condition_counters: Vec<bool>,
}

/// The wakeup index covers this explicitly supported subset of conditions.
pub(crate) fn start_conditions_supported(rules: &Rules, ability: AbilityId) -> bool {
    conditions::supported_list(
        rules,
        &rules.abilities[ability.0 as usize].start_conditions,
        &|op| match op {
            Condition::Always => true,
            Condition::OwnerHasEntityWithTag(tag)
            | Condition::HasTag {
                actor: ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                tag,
                ..
            } => (tag.0 as usize) < rules.tag_count(),
            Condition::EntityAlive(
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            ) => true,
            Condition::SameAlliance(a, b) | Condition::SameOwner(a, b) => {
                a.resolves_owner() && b.resolves_owner()
            }
            Condition::CompareValue { left, right, .. } => {
                watched_value_supported(rules, left) && watched_value_supported(rules, right)
            }
            _ => false,
        },
    )
}

fn watched_counter_supported(rules: &Rules, actor: ActorSelector, counter: CounterId) -> bool {
    values::counter_supported(rules, actor, counter)
        && matches!(
            actor,
            ActorSelector::Self_
                | ActorSelector::Source
                | ActorSelector::Target
                | ActorSelector::OwnerHouse
                | ActorSelector::CasterHouse
        )
}

fn watched_value_supported(rules: &Rules, input: ValueInput) -> bool {
    if !values::value_supported(rules, input, false) {
        return false;
    }
    match input {
        ValueInput::Integer(_) => true,
        ValueInput::Counter(actor, id) => watched_counter_supported(rules, actor, id),
        ValueInput::Expr(id) => rules.value_exprs[id.0 as usize]
            .ops
            .iter()
            .all(|op| match *op {
                ValueOp::Counter(actor, id) => watched_counter_supported(rules, actor, id),
                ValueOp::Integer(_)
                | ValueOp::Constant(_)
                | ValueOp::Add
                | ValueOp::Sub
                | ValueOp::Mul
                | ValueOp::Div
                | ValueOp::Min
                | ValueOp::Max
                | ValueOp::Clamp
                | ValueOp::Floor
                | ValueOp::IfGte => true,
                _ => false,
            }),
    }
}

impl AutoProduction {
    pub(crate) fn new(rules: &Rules, houses: usize) -> Self {
        let profiles: Vec<Vec<AbilityId>> = rules
            .templates()
            .iter()
            .map(|entity| {
                let mut abilities: Vec<_> = entity
                    .abilities
                    .iter()
                    .copied()
                    .filter(|id| {
                        let def = &rules.abilities[id.0 as usize];
                        def.activation
                            .triggers
                            .is_some_and(TriggerMode::dependency_driven)
                            && def.queue_manager.is_some()
                            && def.search_area.is_none()
                    })
                    .collect();
                abilities.sort_unstable();
                abilities.dedup();
                abilities
            })
            .collect();
        let local_costs = profiles
            .iter()
            .map(|abilities| {
                let mut counters: Vec<_> = abilities
                    .iter()
                    .flat_map(|ability| rules.abilities[ability.0 as usize].costs())
                    .filter_map(|cost| {
                        (rules.counters()[cost.counter.0 as usize].scope == Scope::Entity)
                            .then_some(cost.counter)
                    })
                    .collect();
                counters.sort_unstable();
                counters.dedup();
                counters
            })
            .collect();
        let mut result = Self {
            slots: Vec::new(),
            mounts: vec![storage::BitSet::default(); houses],
            mount_counts: vec![0; houses],
            profiles,
            local_costs,
            vacancies: SlotDeadlineHeap::default(),
            local: local::LocalWake::default(),
            local_first: true,
            cursors: vec![0; houses],
            dirty: 0,
            rescan: 0,
            next_house: 0,
            tags: vec![false; rules.tag_count()],
            counters: vec![false; rules.counters().len()],
            condition_counters: vec![false; rules.counters().len()],
        };
        for (index, ability) in rules.abilities.iter().enumerate() {
            if !ability
                .activation
                .triggers
                .is_some_and(TriggerMode::dependency_driven)
                || ability.queue_manager.is_none()
                || ability.search_area.is_some()
            {
                continue;
            }
            for cost in ability.costs() {
                result.counters[cost.counter.0 as usize] = true;
            }
            if !start_conditions_supported(rules, AbilityId(index as u32)) {
                continue;
            }
            let mut work = ability.start_conditions.clone();
            while let Some(condition) = work.pop() {
                match condition {
                    Condition::OwnerHasEntityWithTag(tag)
                    | Condition::HasTag {
                        actor: ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
                        tag,
                        ..
                    } => {
                        if let Some(watched) = result.tags.get_mut(tag.0 as usize) {
                            *watched = true;
                        }
                    }
                    Condition::Ref(id) => {
                        let def = &rules.conditions[id.0 as usize];
                        work.extend(def.op);
                        work.extend(def.all.iter().copied().map(Condition::Ref));
                        work.extend(def.any.iter().copied().map(Condition::Ref));
                        work.extend(def.not.map(Condition::Ref));
                    }
                    Condition::CompareValue { left, right, .. } => {
                        for input in [left, right] {
                            match input {
                                ValueInput::Counter(_, id) => {
                                    result.condition_counters[id.0 as usize] = true
                                }
                                ValueInput::Expr(id) => {
                                    for op in &rules.value_exprs[id.0 as usize].ops {
                                        if let ValueOp::Counter(_, id) = *op {
                                            result.condition_counters[id.0 as usize] = true;
                                        }
                                    }
                                }
                                ValueInput::Integer(_) => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        result
    }

    pub(crate) fn wake(&mut self, house: HouseId) {
        let i = house.0 as usize;
        if i < self.mounts.len() && self.mount_counts[i] != 0 {
            if self.cursors[i] != 0 {
                self.rescan |= 1u32 << i;
            }
            self.dirty |= 1u32 << i;
        }
    }

    pub(crate) fn wake_local(&mut self, factory: SlotHandle) {
        if self
            .slots
            .get(factory.slot as usize)
            .is_some_and(|entry| entry.is_some_and(|m| m.factory == factory))
        {
            self.local.wake(factory);
        }
    }

    pub(crate) fn wake_factory(&mut self, factory: SlotHandle) {
        if let Some(entry) = self.slots.get(factory.slot as usize).copied().flatten()
            && entry.factory == factory
        {
            self.wake(entry.house);
        }
    }

    pub(crate) fn wake_tag(&mut self, house: HouseId, tag: TagId) {
        if self.tags.get(tag.0 as usize).copied().unwrap_or(false) {
            self.wake(house);
        }
    }

    pub(crate) fn wake_counter(&mut self, house: HouseId, counter: CounterId, increased: bool) {
        if (increased
            && self
                .counters
                .get(counter.0 as usize)
                .copied()
                .unwrap_or(false))
            || self
                .condition_counters
                .get(counter.0 as usize)
                .copied()
                .unwrap_or(false)
        {
            self.wake(house);
        }
    }

    pub(crate) fn wake_entity_counter(
        &mut self,
        entity: SlotHandle,
        counter: CounterId,
        increased: bool,
    ) {
        if self
            .condition_counters
            .get(counter.0 as usize)
            .copied()
            .unwrap_or(false)
        {
            self.wake_factory(entity);
        }
        if increased
            && let Some(entry) = self.slots.get(entity.slot as usize).copied().flatten()
            && entry.factory == entity
            && self.local_costs[entry.template.0 as usize]
                .binary_search(&counter)
                .is_ok()
        {
            self.local.wake(entity);
        }
    }

    pub(crate) fn wake_all(&mut self) {
        for i in 0..self.mounts.len() {
            self.wake(HouseId(i as u32));
        }
    }

    pub(crate) fn mount(&mut self, house: HouseId, factory: SlotHandle, template: TemplateId) {
        let slot = factory.slot as usize;
        if let Some(old) = self.slots.get(slot).copied().flatten() {
            if old.factory == factory && old.house == house && old.template == template {
                return;
            }
            self.unmount(old.house, old.factory);
        }
        if self.profiles[template.0 as usize].is_empty() {
            return;
        }
        if self.slots.len() <= slot {
            self.slots.resize(slot + 1, None);
        }
        self.slots[slot] = Some(SlotMount {
            factory,
            house,
            template,
        });
        let i = house.0 as usize;
        self.mounts[i].set(slot, true);
        self.mount_counts[i] += 1;
        self.wake(house);
    }

    pub(crate) fn unmount(&mut self, house: HouseId, factory: SlotHandle) {
        let slot = factory.slot as usize;
        let Some(entry) = self.slots.get(slot).copied().flatten() else {
            return;
        };
        if entry.house != house || entry.factory != factory {
            return;
        }
        self.local.remove(factory);
        self.vacancies.remove(factory);
        self.slots[slot] = None;
        let i = house.0 as usize;
        self.mounts[i].set(slot, false);
        self.mount_counts[i] -= 1;
        if self.mount_counts[i] == 0 {
            self.cursors[i] = 0;
            self.dirty &= !(1u32 << i);
            self.rescan &= !(1u32 << i);
        } else {
            self.wake(house);
        }
    }

    fn next_mount(&self, house: usize, cursor: u64) -> Option<Mount> {
        let first_slot = (cursor >> 32) as usize;
        let first_ability = cursor as u32;
        self.mounts[house].iter_from(first_slot).find_map(|slot| {
            let entry = self.slots.get(slot).copied().flatten()?;
            let abilities = &self.profiles[entry.template.0 as usize];
            let index = if slot == first_slot {
                abilities.partition_point(|ability| ability.0 < first_ability)
            } else {
                0
            };
            abilities.get(index).copied().map(|ability| Mount {
                factory: entry.factory,
                ability,
            })
        })
    }

    pub(crate) fn hash(&self, h: &mut hash::Fnv) {
        h.u32(self.dirty);
        if self.dirty != 0 {
            h.u32(self.rescan);
        }
        h.u64(self.next_house as u64);
        h.u64(self.cursors.len() as u64);
        for &cursor in &self.cursors {
            h.u64(cursor);
        }
        h.u8(self.local_first as u8);
        self.local.hash(h);
        // Mounts and the dependency index are derived from live entities and rules.
    }
}

impl Sim {
    pub(crate) fn mount_auto_production(
        &mut self,
        factory: SlotHandle,
        template: TemplateId,
        house: HouseId,
    ) {
        self.auto_production.mount(house, factory, template);
        if self.entities.service_hosts.get(factory.slot).is_some() {
            self.index_vacancy_deadline(factory);
        }
    }

    pub(crate) fn advance_auto_production<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        while let Some(item) = self.auto_production.vacancies.pop_due(self.frame) {
            self.auto_production.wake_local(item.owner);
            self.index_vacancy_deadline(item.owner);
        }
        let has_local = self.auto_production.local.head().is_some();
        let has_house = self.auto_production.dirty != 0;
        if !has_local && !has_house {
            return;
        }
        let local_first = if has_local && has_house {
            let first = self.auto_production.local_first;
            self.auto_production.local_first = !first;
            first
        } else {
            has_local
        };
        let mut budget = AUTO_WORK_PER_FRAME;
        if local_first {
            self.advance_auto_local::<TRACE>(&mut budget, derived, fused);
            self.advance_auto_houses::<TRACE>(&mut budget, derived, fused);
        } else {
            self.advance_auto_houses::<TRACE>(&mut budget, derived, fused);
            self.advance_auto_local::<TRACE>(&mut budget, derived, fused);
        }
    }

    /// Both wake sources use the same condition and payment path.
    fn auto_mount_allowed(
        &self,
        mount: Mount,
        house: HouseId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.rules.abilities[mount.ability.0 as usize]
            .activation
            .triggers
            == Some(TriggerMode::VACANCY)
        {
            let queue = self.rules.abilities[mount.ability.0 as usize]
                .queue_manager
                .expect("vacancy manager");
            let count = self.rules.queue_managers[queue.0 as usize]
                .exit_offsets
                .len();
            // Account for the bounded exit scan and payment lines per claim.
            let work = count * (1 + self.rules.abilities[mount.ability.0 as usize].costs().len());
            if *budget < work {
                *budget = 0;
                return Err(());
            }
            *budget -= work;
            if self
                .entities
                .service_hosts
                .get(mount.factory.slot)
                .is_some_and(|state| {
                    !state.slots.iter().any(|s| {
                        s.in_flight.is_none() && s.rebuild_due.is_some_and(|d| d <= self.frame)
                    })
                })
            {
                return Ok(false);
            }
            return Ok(true);
        }
        if !self.production_idle(mount.factory, mount.ability) {
            return Ok(false);
        }
        self.auto_gate(mount, house, None, budget)
    }

    fn auto_gate(
        &self,
        mount: Mount,
        house: HouseId,
        payment: Option<(
            Option<crate::operation_store::PayerAccount>,
            engine_schema::AbilityCost,
        )>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(mount.factory),
            source: Some(mount.factory),
            caster_house: Some(house),
            target: Some(mount.factory),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        match self.check_operation_admission(
            OperationAdmission {
                ability: mount.ability,
                event,
                payment,
                payment_work: false,
                order: AdmissionOrder::ConditionFirst,
            },
            budget,
        ) {
            AdmissionResult::Allowed => Ok(true),
            AdmissionResult::ConditionDenied | AdmissionResult::InsufficientFunds => Ok(false),
            AdmissionResult::WorkLimit => Err(()),
        }
    }

    fn commit_auto_mount<const TRACE: bool>(
        &mut self,
        mount: Mount,
        eligible: bool,
        budget: &mut usize,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if eligible
            && self.rules.abilities[mount.ability.0 as usize]
                .activation
                .triggers
                == Some(TriggerMode::VACANCY)
        {
            self.fill_due_vacancies::<TRACE>(mount, budget, derived, fused);
            return;
        }
        if eligible
            && self
                .admit_production(
                    mount.factory,
                    mount.ability,
                    crate::operation_store::TriggerContext::Auto,
                )
                .is_some()
        {
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
    }

    fn advance_auto_local<const TRACE: bool>(
        &mut self,
        budget: &mut usize,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        while *budget > 0 && !*fused {
            let Some((factory, cursor)) = self.auto_production.local.head() else {
                break;
            };
            let Some(entry) = self
                .auto_production
                .slots
                .get(factory.slot as usize)
                .copied()
                .flatten()
                .filter(|entry| entry.factory == factory)
            else {
                self.auto_production.local.remove(factory);
                continue;
            };
            let abilities = &self.auto_production.profiles[entry.template.0 as usize];
            let Some(&ability) = abilities.get(cursor) else {
                self.auto_production.local.remove(factory);
                continue;
            };
            let count = abilities.len();
            let mount = Mount { factory, ability };
            *budget -= 1;
            let Ok(eligible) = self.auto_mount_allowed(mount, entry.house, budget) else {
                self.auto_production.local.defer(factory);
                break;
            };
            // Advance before dispatch: income may enqueue a fresh pass.
            self.auto_production.local.advance(factory, count);
            self.commit_auto_mount::<TRACE>(mount, eligible, budget, derived, fused);
        }
    }

    fn advance_auto_houses<const TRACE: bool>(
        &mut self,
        budget: &mut usize,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.auto_production.dirty == 0 || *budget == 0 || *fused {
            return;
        }
        let houses = self.auto_production.mounts.len();
        let first_house = self.auto_production.next_house;
        self.auto_production.next_house = (first_house + 1) % houses;
        let mut visited = 0;
        while visited < houses && *budget > 0 && !*fused {
            let house_index = (first_house + visited) % houses;
            visited += 1;
            let bit = 1u32 << house_index;
            if self.auto_production.dirty & bit == 0 {
                continue;
            }
            let house = HouseId(house_index as u32);
            loop {
                if *budget == 0 || *fused {
                    self.auto_production.dirty |= bit;
                    break;
                }
                let cursor = self.auto_production.cursors[house_index];
                let Some(mount) = self.auto_production.next_mount(house_index, cursor) else {
                    self.auto_production.cursors[house_index] = 0;
                    if self.auto_production.rescan & bit == 0 {
                        self.auto_production.dirty &= !bit;
                    } else {
                        // Only a new wake warrants another pass.
                        self.auto_production.rescan &= !bit;
                    }
                    break;
                };
                *budget -= 1;
                let Ok(eligible) = self.auto_mount_allowed(mount, house, budget) else {
                    self.auto_production.dirty |= bit;
                    return;
                };
                self.auto_production.cursors[house_index] = mount.next_cursor();
                self.commit_auto_mount::<TRACE>(mount, eligible, budget, derived, fused);
            }
        }
    }
}

#[cfg(test)]
mod tests;
