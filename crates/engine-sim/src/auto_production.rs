// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, event-woken automatic production using the normal production escrow.

mod local;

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

pub(super) struct AutoProduction {
    // Slots and ability profiles never move when another factory is removed.
    slots: Vec<Option<SlotMount>>,
    mounts: Vec<storage::BitSet>,
    mount_counts: Vec<usize>,
    profiles: Vec<Vec<AbilityId>>,
    local_costs: Vec<Vec<CounterId>>,
    local: local::LocalWake,
    local_first: bool,
    // Inclusive lower bound encoded as (slot << 32) | ability.
    cursors: Vec<u64>,
    dirty: u32,
    next_house: usize,
    tags: Vec<bool>,
    counters: Vec<bool>,
    condition_counters: Vec<bool>,
}

/// The wakeup index covers this explicitly supported subset of conditions.
pub(super) fn start_conditions_supported(rules: &Rules, ability: AbilityId) -> bool {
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
            Condition::SameOwner(a, b) => {
                let bound = |actor| {
                    matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                };
                bound(a) && bound(b)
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
    pub(super) fn new(rules: &Rules, houses: usize) -> Self {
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
                        def.trigger_mode.is_some_and(TriggerMode::allows_auto)
                            && def.queue_manager.is_some()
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
                    .filter_map(|ability| {
                        let cost = rules.abilities[ability.0 as usize].cost?;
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
            local: local::LocalWake::default(),
            local_first: true,
            cursors: vec![0; houses],
            dirty: 0,
            next_house: 0,
            tags: vec![false; rules.tag_count()],
            counters: vec![false; rules.counters().len()],
            condition_counters: vec![false; rules.counters().len()],
        };
        for (index, ability) in rules.abilities.iter().enumerate() {
            if !ability.trigger_mode.is_some_and(TriggerMode::allows_auto)
                || ability.queue_manager.is_none()
            {
                continue;
            }
            if let Some(cost) = ability.cost
                && let Some(watched) = result.counters.get_mut(cost.counter.0 as usize)
            {
                *watched = true;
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

    pub(super) fn wake(&mut self, house: HouseId) {
        let i = house.0 as usize;
        if i < self.mounts.len() && self.mount_counts[i] != 0 {
            self.dirty |= 1u32 << i;
            self.cursors[i] = 0;
        }
    }

    pub(super) fn wake_factory(&mut self, factory: SlotHandle) {
        if let Some(entry) = self.slots.get(factory.slot as usize).copied().flatten()
            && entry.factory == factory
        {
            self.wake(entry.house);
        }
    }

    pub(super) fn wake_tag(&mut self, house: HouseId, tag: TagId) {
        if self.tags.get(tag.0 as usize).copied().unwrap_or(false) {
            self.wake(house);
        }
    }

    pub(super) fn wake_counter(&mut self, house: HouseId, counter: CounterId, increased: bool) {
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

    pub(super) fn wake_entity_counter(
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

    pub(super) fn wake_all(&mut self) {
        for i in 0..self.mounts.len() {
            self.wake(HouseId(i as u32));
        }
    }

    pub(super) fn mount(&mut self, house: HouseId, factory: SlotHandle, template: TemplateId) {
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

    pub(super) fn unmount(&mut self, house: HouseId, factory: SlotHandle) {
        let slot = factory.slot as usize;
        let Some(entry) = self.slots.get(slot).copied().flatten() else {
            return;
        };
        if entry.house != house || entry.factory != factory {
            return;
        }
        self.local.remove(factory);
        self.slots[slot] = None;
        let i = house.0 as usize;
        self.mounts[i].set(slot, false);
        self.mount_counts[i] -= 1;
        if self.mount_counts[i] == 0 {
            self.cursors[i] = 0;
            self.dirty &= !(1u32 << i);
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

    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        h.u32(self.dirty);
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
    pub(super) fn mount_auto_production(
        &mut self,
        factory: SlotHandle,
        template: TemplateId,
        house: HouseId,
    ) {
        self.auto_production.mount(house, factory, template);
    }

    pub(super) fn advance_auto_production<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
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
        if !self.production_idle(mount.factory, mount.ability) {
            return Ok(false);
        }
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(mount.factory),
            source: Some(mount.factory),
            caster_house: Some(house),
            target: Some(mount.factory),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        match self.check_operation_admission(
            OperationAdmission {
                ability: mount.ability,
                event,
                payment: None,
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
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if eligible
            && let Some(admission) = self.admit_production(
                mount.factory,
                mount.ability,
                crate::operation_store::TriggerContext::Auto,
            )
            && let Some((payer, counter)) = admission.changed
        {
            self.drain_immediate::<TRACE>(
                Event::counter(payer.target(), counter, 0),
                derived,
                fused,
            );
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
            self.commit_auto_mount::<TRACE>(mount, eligible, derived, fused);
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
            self.auto_production.dirty &= !bit;
            let house = HouseId(house_index as u32);
            loop {
                if *budget == 0 || *fused {
                    self.auto_production.dirty |= bit;
                    break;
                }
                let cursor = self.auto_production.cursors[house_index];
                let Some(mount) = self.auto_production.next_mount(house_index, cursor) else {
                    self.auto_production.cursors[house_index] = 0;
                    self.auto_production.dirty &= !bit;
                    break;
                };
                *budget -= 1;
                let Ok(eligible) = self.auto_mount_allowed(mount, house, budget) else {
                    self.auto_production.dirty |= bit;
                    return;
                };
                self.auto_production.cursors[house_index] = mount.next_cursor();
                self.commit_auto_mount::<TRACE>(mount, eligible, derived, fused);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    #[test]
    fn entity_fee_credit_wakes_only_the_factory_without_restarting_house_scan() {
        let ini = "[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
            [Entity:Factory]\nAbilities=Build\nCounters=Money\n[Entity:Child]\n\
            [QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
            [Ability:Build]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=100\n\
            CostMode=Prepay\nCost=Money(30)\nProduceEntity=Child\n";
        let compiled = compile_ini("local-fee-wake.ini", ini).unwrap();
        let template = compiled.symbols.template("Factory").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let pos = |x: i64| Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        };
        sim.step(&[
            Command::Spawn {
                template,
                house: HouseId(0),
                position: pos(1),
            },
            Command::Spawn {
                template,
                house: HouseId(0),
                position: pos(4),
            },
        ])
        .unwrap();
        let factories: Vec<_> = sim.entities().collect();
        sim.auto_production.dirty = 0;
        sim.auto_production.cursors[0] = 42;
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(factories[1]),
            counter: money,
            delta: 30,
        }])
        .unwrap();
        assert_eq!(sim.auto_production.cursors[0], 42);
        assert!(sim.production_queue(factories[0]).is_empty());
        assert_eq!(sim.production_queue(factories[1]).len(), 1);
        assert_eq!(
            sim.counter(ScopeTarget::Entity(factories[1]), money),
            Some(0)
        );
    }

    #[test]
    fn local_queue_restarts_without_starving_others_and_discards_old_generation() {
        let mut local = local::LocalWake::default();
        let first = SlotHandle {
            slot: 2,
            generation: 1,
        };
        let second = SlotHandle {
            slot: 3,
            generation: 1,
        };
        local.wake(first);
        local.wake(second);
        local.defer(first);
        assert_eq!(local.head(), Some((second, 0)));
        local.defer(second);
        local.advance(first, 2);
        local.wake(first);
        assert_eq!(local.head(), Some((second, 0)));
        local.advance(second, 1);
        assert_eq!(local.head(), Some((first, 1)));
        local.advance(first, 2);
        assert_eq!(local.head(), Some((first, 0)));
        let replacement = SlotHandle {
            slot: 2,
            generation: 2,
        };
        local.wake(replacement);
        local.remove(first);
        assert_eq!(local.head(), Some((replacement, 0)));
    }

    #[test]
    fn sparse_mounts_keep_slot_and_ability_order_across_generation_reuse() {
        let rules = compile_ini("auto-index.ini", "[Entity:Factory]\nComponents=Abilities\nAbilities=Beta,Alpha\n[Entity:Child]\n[QueueManager:Queue]\nMode=SingleThread\n[Ability:Alpha]\nTriggerMode=Auto\nQueueManager=Queue\nProduceEntity=Child\nChargeTime=1\n[Ability:Beta]\nTriggerMode=Auto\nQueueManager=Queue\nProduceEntity=Child\nChargeTime=1\n").expect("rules");
        let template = rules.symbols.template("Factory").unwrap();
        let mut auto = AutoProduction::new(&rules.rules, 2);
        let lower = SlotHandle {
            slot: 2,
            generation: 9,
        };
        let higher = SlotHandle {
            slot: 9000,
            generation: 1,
        };
        auto.mount(HouseId(0), higher, template);
        auto.mount(HouseId(0), lower, template);
        let mut next = 0;
        let mut seen = Vec::new();
        while let Some(mount) = auto.next_mount(0, next) {
            seen.push((mount.factory, mount.ability));
            next = mount.next_cursor();
        }
        let mut abilities = rules.rules.templates()[template.0 as usize]
            .abilities
            .clone();
        abilities.sort_unstable();
        abilities.dedup();
        assert_eq!(
            seen,
            vec![
                (lower, abilities[0]),
                (lower, abilities[1]),
                (higher, abilities[0]),
                (higher, abilities[1])
            ]
        );
        auto.unmount(
            HouseId(0),
            SlotHandle {
                slot: 2,
                generation: 8,
            },
        );
        assert_eq!(auto.next_mount(0, 0).unwrap().factory, lower);
        auto.unmount(HouseId(0), lower);
        let replacement = SlotHandle {
            slot: 2,
            generation: 10,
        };
        auto.mount(HouseId(1), replacement, template);
        auto.unmount(HouseId(0), lower);
        assert_eq!(auto.next_mount(0, 0).unwrap().factory, higher);
        assert_eq!(auto.next_mount(1, 0).unwrap().factory, replacement);
    }
}
