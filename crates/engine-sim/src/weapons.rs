// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
mod fire;
mod gate;
mod ground;
mod hit_warhead;
mod orders;
mod selection;
mod targeting;
#[cfg(test)]
mod tests;
use super::spatial::spend;
use super::{
    events::{Event, EventRules},
    hash::Fnv,
    storage::{BitSet, DenseSparseSet},
    timers::{TimerKind, TimerTarget},
    *,
};
use engine_schema::{AbilityId, CostMode, ModifierKind, Relation, TriggerMode};

const PER_SHOOTER: usize = 2048;
const PER_FRAME: usize = 65536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ForceTarget {
    Entity(SlotHandle),
    Cell(CellCoord),
    HostileEntity(SlotHandle),
}
#[derive(Clone, Copy)]
struct FireIntent {
    source: SlotHandle,
    target: ForceTarget,
    source_owner: HouseId,
    target_owner: Option<HouseId>,
    ability: AbilityId,
    firepower: i64,
    weapon_index: u32,
    cooldown: u64,
    automatic: bool,
}

#[derive(Clone, Copy)]
struct Burst {
    target: ForceTarget,
    source_owner: HouseId,
    target_owner: Option<HouseId>,
    weapon_index: u32,
    remaining: u16,
    next_due: u64,
    automatic: bool,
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
    SplashWorkLimit,
    EffectRejected(DiagnosticKind),
    InvalidTarget,
    InvalidShooter,
    NotOwner,
}

pub(super) struct Weapons {
    // Derived once from immutable rules; it is not simulation state.
    ground_possible: Vec<bool>,
    // Unambiguous carried hit warheads derived from immutable ability graphs.
    hit_warheads: Vec<Option<engine_schema::WarheadId>>,
    active: BitSet,
    active_count: usize,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
    shots: Vec<FireIntent>,
    observations: Vec<(SlotHandle, Option<SlotHandle>)>,
    expired_orders: Vec<SlotHandle>,
    bursts: DenseSparseSet<Burst>,
    maximum_elevation_range: i64,
}
impl Weapons {
    pub(super) fn new(rules: &Rules) -> Self {
        let mut graph = ground::GroundGraph::default();
        let mut ground_possible = vec![true; rules.abilities.len()];
        let mut hit_warheads = vec![None; rules.abilities.len()];
        let mut examined = vec![false; rules.abilities.len()];
        let global_impact = rules
            .rules()
            .iter()
            .any(|event| event.global && event.event == EventKind::ReachTarget);
        for slot in &rules.weapon_slots {
            let Some(id) = slot.ability else {
                continue;
            };
            let index = id.0 as usize;
            let Some(ability) = rules.abilities.get(index) else {
                continue;
            };
            if examined[index] {
                continue;
            }
            examined[index] = true;
            ground_possible[index] = graph.possible(rules, &ability.effects);
            hit_warheads[index] = hit_warhead::resolve(rules, &ability.effects, global_impact);
        }
        Self {
            ground_possible,
            hit_warheads,
            active: BitSet::default(),
            active_count: 0,
            cursor: None,
            diagnostics: Vec::new(),
            shots: Vec::new(),
            observations: Vec::new(),
            expired_orders: Vec::new(),
            bursts: DenseSparseSet::default(),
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
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
    }
    pub(super) fn spawn(&mut self, entity: SlotHandle, count: usize) {
        if count > 0 {
            self.bursts.remove(entity.slot);
            self.active.set(entity.slot as usize, true);
            self.active_count += 1;
        }
    }
    pub(super) fn despawn(&mut self, entity: SlotHandle) {
        self.bursts.remove(entity.slot);
        if self.active.contains(entity.slot as usize) {
            self.active.set(entity.slot as usize, false);
            self.active_count -= 1;
        }
        if self.active_count == 0 {
            self.cursor = None;
        }
    }
    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.active_count as u64);
        for slot in self.active.iter_from(0) {
            h.u32(slot as u32);
        }
        match self.cursor {
            Some(slot) => {
                h.u8(1);
                h.u32(slot)
            }
            None => h.u8(0),
        }
        for slot in self.active.iter_from(0) {
            if let Some(burst) = self.bursts.get(slot as u32).copied() {
                h.u8(1);
                h.u32(slot as u32);
                h.u32(burst.weapon_index);
                h.u32(u32::from(burst.remaining));
                h.u64(burst.next_due);
                h.u8(u8::from(burst.automatic));
                h.u32(burst.source_owner.0);
                match burst.target_owner {
                    Some(owner) => {
                        h.u8(1);
                        h.u32(owner.0);
                    }
                    None => h.u8(0),
                }
                match burst.target {
                    ForceTarget::Entity(target) => {
                        h.u8(0);
                        h.u32(target.slot);
                        h.u32(target.generation);
                    }
                    ForceTarget::Cell(cell) => {
                        h.u8(1);
                        h.u32(cell.x as u32);
                        h.u32(cell.y as u32);
                    }
                    ForceTarget::HostileEntity(target) => {
                        h.u8(2);
                        h.u32(target.slot);
                        h.u32(target.generation);
                    }
                }
            }
        }
        h.u8(0);
    }
}

pub(super) fn supported(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    entity: &engine_schema::EntityDef,
    has_map: bool,
    validation: &mut effects::EventValidation,
) -> bool {
    if entity.weapon_slots.is_empty() {
        return !entity.components.contains(&Component::Weapons);
    }
    has_map
        && entity.weapon_slots.iter().all(|id| {
            let Some(slot) = rules.weapon_slots.get(id.0 as usize) else {
                return false;
            };
            let Some(ability) = slot
                .ability
                .and_then(|id| rules.abilities.get(id.0 as usize))
            else {
                return false;
            };
            slot.burst > 0
                && (slot.burst == 1 || slot.burst_delay > 0)
                && slot
                    .search_area
                    .is_some_and(|area| area_effects::supported(rules, area))
                && slot
                    .select_conditions
                    .iter()
                    .all(|&c| target_filter::condition_supported(rules, c))
                && slot
                    .target_filter
                    .is_none_or(|f| target_filter::supported(rules, f))
                && ability
                    .target_filter
                    .is_none_or(|f| target_filter::supported(rules, f))
                && ability.trigger_mode == Some(TriggerMode::Auto)
                && crate::conditions::ability_start_conditions_supported(
                    rules,
                    slot.ability.expect("validated weapon ability"),
                )
                && match (ability.cost_mode, ability.cost) {
                    (None, None) => true,
                    (Some(CostMode::PayOnCast), Some(cost)) if cost.amount > 0 => rules
                        .counters()
                        .get(cost.counter.0 as usize)
                        .is_some_and(|counter| match counter.scope {
                            Scope::House => true,
                            Scope::Entity => entity.counters.contains(&cost.counter),
                            _ => false,
                        }),
                    _ => false,
                }
                && ability.cooldown.is_some_and(|v| v > 0)
                && events::ability_effects_supported(
                    rules,
                    event_rules,
                    template,
                    ability,
                    validation,
                )
                && ability.charge_time.is_none()
                && ability.cast_steps.is_empty()
                && ability.queue_manager.is_none()
                && ability.produce_entity.is_none()
                && ability.eject_effect.is_empty()
                && ability.data_links.is_empty()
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
