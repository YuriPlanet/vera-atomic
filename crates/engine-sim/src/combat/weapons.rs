// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
mod axis;
mod network;
pub(crate) use axis::AxisState;
pub(crate) use network::Network;
mod collector;
mod elevation;
mod fire;
mod gate;
mod ground;
mod hit_warhead;
mod operations;
mod orders;
mod origin;
mod selection;
mod sustain;
mod targeting;
#[cfg(test)]
mod targeting_determinism_tests;
#[cfg(test)]
mod tests;
use super::spatial::spend;
use super::{
    events::Event,
    hash::Fnv,
    storage::{BitSet, DenseSparseSet},
    *,
};
use crate::slot_deadline::{EntityDeadline, SlotDeadlineHeap};
use engine_schema::{AbilityId, CastInput, CostMode, ModifierKind, Relation};

/// Enumerate target-acquiring abilities in their authored priority order.
pub(crate) fn weapon_abilities<'a>(
    rules: &'a Rules,
    entity: &'a engine_schema::EntityDef,
) -> impl Iterator<Item = (AbilityId, &'a engine_schema::AbilityDef)> + 'a {
    entity.abilities.iter().copied().filter_map(|id| {
        let ability = rules.abilities.get(id.0 as usize)?;
        ability.search_area.map(|_| (id, ability))
    })
}

pub(crate) fn scaled_cooldown(base: u64, rate: i64) -> Option<u64> {
    (rate > 0)
        .then(|| ((u128::from(base) << 32).div_ceil(rate as u128)).min(u128::from(u64::MAX)) as u64)
}

const PER_SHOOTER: usize = 2048;
const PER_FRAME: usize = 65536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForceTarget {
    Entity(SlotHandle),
    Cell(CellCoord),
    Surface(SurfaceTarget),
    HostileEntity(SlotHandle),
}
#[derive(Clone, Copy)]
struct FireIntent {
    source: SlotHandle,
    /// Direct firing origin captured with the intent (carrier or shooter).
    origin: SlotHandle,
    /// Seat port captured with the intent, used only for host-fire authors.
    port: Option<u8>,
    target: ForceTarget,
    source_owner: HouseId,
    target_owner: Option<HouseId>,
    ability: AbilityId,
    firepower: i64,
    priority: u32,
    cooldown: u64,
    automatic: bool,
}

impl FireIntent {
    fn trigger(self) -> crate::operation_store::WeaponTrigger {
        crate::operation_store::WeaponTrigger {
            shooter: self.source,
            origin: self.origin,
            port: self.port,
            target: self.target,
            target_owner: self.target_owner,
            automatic: self.automatic,
        }
    }
}

enum WeaponObservation {
    Threat(SlotHandle, Option<SlotHandle>),
    Track(crate::operation_store::WeaponTrigger),
    Release(SlotHandle),
}

struct WeaponSelection {
    shot: Option<FireIntent>,
    threat: Option<SlotHandle>,
}

enum ForcedSelection {
    Ready(Option<FireIntent>),
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponDiagnostic {
    pub entity: Option<EntityId>,
    pub kind: WeaponDiagnosticKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponDiagnosticKind {
    ShooterBudget,
    FrameBudget,
    EntityCapacity,
    EventLimit,
    FrameEventLimit,
    EffectRejected(DiagnosticKind),
    InvalidTarget,
    InvalidShooter,
    NotOwner,
}

pub(crate) struct Weapons {
    // Execution policy only, intentionally excluded from the state hash.
    selection_workers: usize,
    // Derived once from immutable rules; it is not simulation state.
    ground_possible: Vec<bool>,
    // Unambiguous carried hit warheads derived from immutable ability graphs.
    hit_warheads: Vec<Option<engine_schema::WarheadId>>,
    /// Derived once from immutable templates; never authored or hashed.
    template_has_weapon: Vec<bool>,
    // Templates whose events, abilities or filters read Cond_WeaponEngaged.
    engagement_observed: Vec<bool>,
    first_input_step: Vec<Option<usize>>,
    active: BitSet,
    first_scan: SlotDeadlineHeap<EntityDeadline>,
    active_count: usize,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
    shots: Vec<FireIntent>,
    observations: Vec<WeaponObservation>,
    expired_orders: Vec<SlotHandle>,
    operations: operations::WeaponOperations,
    interrupted: DenseSparseSet<u32>,
    suppressed_slots: DenseSparseSet<(u32, Vec<u32>)>,
    // Snapshot-only engagement during the current tick; excluded from the hash.
    engaged: DenseSparseSet<u32>,
    maximum_elevation_range: i64,
    lowest_ground: i16,
}
impl Weapons {
    pub(crate) fn template_has_weapon(&self, template: TemplateId) -> bool {
        self.template_has_weapon
            .get(template.0 as usize)
            .copied()
            .unwrap_or(false)
    }
    pub(crate) fn observes_engagement(&self, template: TemplateId) -> bool {
        self.engagement_observed
            .get(template.0 as usize)
            .copied()
            .unwrap_or(false)
    }
    pub(crate) fn first_input_step(&self, ability: AbilityId) -> Option<usize> {
        self.first_input_step
            .get(ability.0 as usize)
            .copied()
            .flatten()
    }
    pub(crate) fn new(rules: &Rules, map: Option<&engine_map::StaticMap>) -> Self {
        let mut graph = ground::GroundGraph::default();
        let mut ground_possible = vec![true; rules.abilities.len()];
        let mut hit_warheads = vec![None; rules.abilities.len()];
        let global_impact = rules
            .rules()
            .iter()
            .any(|event| event.global && event.event == EventKind::ReachTarget);
        for (index, ability) in rules.abilities.iter().enumerate() {
            if ability.search_area.is_none() {
                continue;
            }
            let id = AbilityId(index as u32);
            let cell_inputs = abilities::weapon_cell_inputs_resolvable(rules, id);
            let final_entity = ability.cast_steps.last().is_some_and(|step| {
                rules.cast_steps.get(step.0 as usize).is_some_and(|step| {
                    step.input == Some(CastInput::Entity) && step.auto_search_area.is_some()
                })
            });
            ground_possible[index] = cell_inputs
                && (ability.produce_entity.is_some()
                    || graph.possible(rules, &ability.effects, final_entity)
                    || ability.cast_steps.iter().any(|step| {
                        rules.cast_steps.get(step.0 as usize).is_some_and(|step| {
                            let entity = step.input == Some(CastInput::Entity)
                                && step.auto_search_area.is_some();
                            graph.possible(rules, &step.effects, entity)
                        })
                    }));
            if ability.cast_steps.is_empty() && ability.produce_entity.is_none() {
                hit_warheads[index] = hit_warhead::resolve(rules, &ability.effects, global_impact);
            }
        }
        let mut engagement_observed = vec![false; rules.templates().len()];
        for event in rules.rules() {
            if conditions_mention_engagement(rules, &event.conditions) {
                for template in &event.templates {
                    if let Some(observed) = engagement_observed.get_mut(template.0 as usize) {
                        *observed = true;
                    }
                }
            }
        }
        for (template, entity) in rules.templates().iter().enumerate() {
            if entity.abilities.iter().any(|ability| {
                let ability = &rules.abilities[ability.0 as usize];
                conditions_mention_engagement(rules, &ability.start_conditions)
                    || conditions_mention_engagement(rules, &ability.select_conditions)
                    || ability.target_filter.is_some_and(|id| {
                        rules.filters.get(id.0 as usize).is_some_and(|filter| {
                            conditions_mention_engagement(rules, &filter.conditions)
                        })
                    })
            }) {
                engagement_observed[template] = true;
            }
        }
        Self {
            selection_workers: 1,
            ground_possible,
            hit_warheads,
            template_has_weapon: rules
                .templates()
                .iter()
                .map(|entity| {
                    entity.fire_from_host.is_some()
                        || weapon_abilities(rules, entity).next().is_some()
                })
                .collect(),
            engagement_observed,
            first_input_step: rules
                .abilities
                .iter()
                .map(|ability| {
                    ability.cast_steps.iter().position(|step| {
                        rules
                            .cast_steps
                            .get(step.0 as usize)
                            .is_some_and(|step| step.input.is_some())
                    })
                })
                .collect(),
            active: BitSet::default(),
            first_scan: SlotDeadlineHeap::default(),
            active_count: 0,
            cursor: None,
            diagnostics: Vec::new(),
            shots: Vec::new(),
            observations: Vec::new(),
            expired_orders: Vec::new(),
            operations: operations::WeaponOperations::default(),
            interrupted: DenseSparseSet::default(),
            suppressed_slots: DenseSparseSet::default(),
            engaged: DenseSparseSet::default(),
            lowest_ground: elevation::lowest_ground(rules, map),
            maximum_elevation_range: rules
                .elevation_model
                .range_by_delta
                .iter()
                .map(|&(_, factor)| factor)
                .max()
                .unwrap_or(1_i64 << 32)
                .max(1_i64 << 32),
        }
    }
    pub(crate) fn clear_engaged(&mut self) {
        while let Some(&slot) = self.engaged.slots.last() {
            self.engaged.remove(slot);
        }
    }
    pub(crate) fn weapon_engaged_slot(&self, entity: SlotHandle) -> bool {
        self.engaged.get(entity.slot) == Some(&entity.generation)
    }
    pub(crate) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
        while let Some(&slot) = self.interrupted.slots.last() {
            self.interrupted.remove(slot);
        }
        while let Some(&slot) = self.suppressed_slots.slots.last() {
            self.suppressed_slots.remove(slot);
        }
    }
    pub(crate) fn spawn(&mut self, entity: SlotHandle, armed: bool, frame: u64, spread: u8) {
        if !armed {
            return;
        }
        self.active.set(entity.slot as usize, true);
        self.active_count += 1;
        // Distribute a birth wave evenly without advancing the scenario RNG.
        let delay =
            (u64::from(entity.slot) + u64::from(entity.generation)) % (u64::from(spread) + 1);
        if delay != 0 {
            self.first_scan.set(EntityDeadline {
                owner: entity,
                due: frame.saturating_add(delay),
            });
        }
    }
    pub(crate) fn despawn(&mut self, entity: SlotHandle) {
        self.first_scan.remove(entity);
        self.operations.retire_shooter(entity);
        if self.active.contains(entity.slot as usize) {
            self.active.set(entity.slot as usize, false);
            self.active_count -= 1;
        }
        if self.active_count == 0 {
            self.cursor = None;
        }
    }
    pub(crate) fn hash(&self, h: &mut Fnv, generations: &[u32]) {
        self.operations.hash_schedule(h);
        h.u64(self.active_count as u64);
        for slot in self.active.iter_from(0) {
            h.u32(slot as u32);
        }
        // Slot order, never heap layout. Tags 0/1 below terminate the list.
        if self.first_scan.len() != 0 {
            for slot in self.active.iter_from(0) {
                let owner = SlotHandle {
                    slot: slot as u32,
                    generation: generations[slot],
                };
                if let Some(deadline) = self.first_scan.get(owner) {
                    h.u8(2);
                    h.u32(owner.slot);
                    h.u64(deadline.due);
                }
            }
        }
        match self.cursor {
            Some(slot) => {
                h.u8(1);
                h.u32(slot)
            }
            None => h.u8(0),
        }
    }
}

impl Sim {
    pub(crate) fn template_has_weapon(&self, template: TemplateId) -> bool {
        self.weapons.template_has_weapon(template)
    }
    /// Configure path searches and read-only automatic weapon selection together.
    /// This execution policy is not part of simulation state or its hash.
    pub fn set_simulation_workers(&mut self, workers: usize) -> bool {
        if !(1..=8).contains(&workers) {
            return false;
        }
        self.set_pathfinding_workers(workers);
        self.weapons.selection_workers = workers;
        true
    }
}

fn conditions_mention_engagement(rules: &Rules, roots: &[engine_schema::ConditionOp]) -> bool {
    let mut work: Vec<engine_schema::ConditionOp> = roots.to_vec();
    let mut seen = vec![false; rules.conditions.len()];
    while let Some(condition) = work.pop() {
        match condition {
            engine_schema::ConditionOp::WeaponEngaged(_) => return true,
            engine_schema::ConditionOp::Ref(id) => {
                let Some(seen) = seen.get_mut(id.0 as usize) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                let Some(def) = rules.conditions.get(id.0 as usize) else {
                    continue;
                };
                if let Some(op) = def.op {
                    work.push(op);
                }
                if let Some(not) = def.not {
                    work.push(engine_schema::ConditionOp::Ref(not));
                }
                work.extend(def.all.iter().copied().map(engine_schema::ConditionOp::Ref));
                work.extend(def.any.iter().copied().map(engine_schema::ConditionOp::Ref));
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn supported(rules: &Rules, entity: &engine_schema::EntityDef, has_map: bool) -> bool {
    if let Some(policy) = entity.assistance
        && (!has_map
            || !rules
                .search_areas
                .get(policy.area.0 as usize)
                .is_some_and(|&area| area_effects::supported(rules, area)))
    {
        return false;
    }
    weapon_abilities(rules, entity).all(|(_, ability)| {
        has_map
            && (1..=256).contains(&ability.burst)
            && (ability.burst == 1 || ability.burst_delay > 0)
            && ability
                .search_area
                .and_then(|id| rules.search_areas.get(id.0 as usize))
                .is_some_and(|&area| area_effects::supported(rules, area))
            && ability.activation.sustain.is_none_or(|s| {
                rules
                    .search_areas
                    .get(s.area.0 as usize)
                    .is_some_and(|&area| area_effects::supported(rules, area))
            })
            && ability
                .select_conditions
                .iter()
                .all(|&c| target_filter::condition_supported(rules, c))
            && ability
                .target_filter
                .is_none_or(|f| target_filter::supported(rules, f))
    })
}

pub(crate) fn elevation_factor(
    table: &[(i32, i64)],
    source_z: SimFixed,
    target_z: SimFixed,
) -> i64 {
    let delta = source_z
        .to_bits()
        .div_euclid(engine_math::TERRAIN_LEVEL_Q32)
        - target_z
            .to_bits()
            .div_euclid(engine_math::TERRAIN_LEVEL_Q32);
    i32::try_from(delta)
        .ok()
        .and_then(|delta| table.binary_search_by_key(&delta, |entry| entry.0).ok())
        .map_or(1_i64 << 32, |index| table[index].1)
}

fn range_base(radius: i64, modifier: i64) -> i128 {
    (i128::from(radius) * i128::from(modifier)) >> 32
}

fn elevation_radius(radius: i128, factor: i64) -> i64 {
    ((radius * i128::from(factor)) >> 32).clamp(0, i128::from(area_effects::MAX_RADIUS)) as i64
}
