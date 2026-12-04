// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic, single-writer fixed-step simulation.
//!
//! A step applies commands in order, then processes their root events in order.
//! Invalid inputs are fail-stop: a step may have committed changes
//! before returning an error, and no subsequent step is accepted. Discard or
//! restore the simulation after an error.

#![forbid(unsafe_code)]

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
pub use engine_schema::Rules;
use engine_schema::{
    ActorSelector, Component, Condition, CounterId, Effect, EventId, EventKind, Scope, TagId,
    TemplateId, TileResourceId,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HouseId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllianceId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SideId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct SlotHandle {
    pub slot: u32,
    pub generation: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeTarget {
    Entity(EntityId),
    House(HouseId),
    Ally(AllianceId),
    Side(SideId),
    Global,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SlotTarget {
    Entity(SlotHandle),
    House(HouseId),
    Ally(AllianceId),
    Side(SideId),
    Global,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseSetup {
    pub side: u32,
    pub alliance: u32,
}
#[derive(Default)]
struct Group {
    tags: storage::ScopedTags,
    counters: Vec<(CounterId, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub x: SimFixed,
    pub y: SimFixed,
}
/// Spatial domain of an entity. Surface 0 is the currently supported ground surface.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ground = 0,
    Air = 1,
    Subterranean = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialPose {
    pub position: Position,
    pub z: SimFixed,
    pub layer: Layer,
    pub surface_id: u16,
}
impl Position {
    fn at_cell_center(cell: CellCoord) -> Self {
        Self {
            x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
        }
    }

    /// Convert fixed-point coordinates to a cell, rounding toward negative infinity.
    pub fn cell_floor(self) -> CellCoord {
        CellCoord {
            x: (self.x.to_bits() >> 32) as i32,
            y: (self.y.to_bits() >> 32) as i32,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Spawn {
        template: TemplateId,
        house: HouseId,
        position: Position,
    },
    Despawn {
        entity: EntityId,
    },
    AddCounter {
        target: ScopeTarget,
        counter: CounterId,
        delta: i64,
    },
    SetAlliance {
        house: HouseId,
        alliance: u32,
    },
    Move {
        house: HouseId,
        entities: Vec<EntityId>,
        target: CellCoord,
        append: bool,
    },
    Patrol {
        house: HouseId,
        entities: Vec<EntityId>,
        points: Vec<CellCoord>,
        append: bool,
    },
    AttackMove {
        house: HouseId,
        entities: Vec<EntityId>,
        target: CellCoord,
        append: bool,
    },
    Stop {
        house: HouseId,
        entities: Vec<EntityId>,
    },
    Guard {
        house: HouseId,
        entities: Vec<EntityId>,
        /// With no destination, each unit guards its own movement anchor.
        target: Option<CellCoord>,
    },
    Attack {
        house: HouseId,
        entities: Vec<EntityId>,
        target: EntityId,
    },
    ForceAttack {
        house: HouseId,
        entities: Vec<EntityId>,
        target: AbilityTarget,
    },
    SetRallyPoint {
        house: HouseId,
        factories: Vec<EntityId>,
        target: CellCoord,
    },
    RequestAbility {
        house: HouseId,
        caster: EntityId,
        ability: engine_schema::AbilityId,
    },
    CancelOperation {
        house: HouseId,
        operation: OperationId,
    },
    SelectAbilityTarget {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        target: AbilityTarget,
    },
    Gather {
        house: HouseId,
        entities: Vec<EntityId>,
        resource: TileResourceId,
        /// With no selected cell, the gatherer finds a nearby source.
        target: Option<CellCoord>,
    },
    Scatter {
        house: HouseId,
        entities: Vec<EntityId>,
    },
    SetProductionHold {
        house: HouseId,
        operation: OperationId,
        held: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperationId {
    EntityProduction {
        entity: EntityId,
        order: ProductionOrderId,
    },
    EntityCast {
        entity: EntityId,
        cast: CastId,
    },
    HouseProduction {
        manager: engine_schema::QueueManagerId,
        order: ProductionOrderId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    Halted,
    FrameOverflow,
    InvalidHouse(HouseId),
    InvalidEntity(EntityId),
    InvalidTemplate(TemplateId),
    InvalidCounter(CounterId),
    CounterScopeMismatch(CounterId),
    EntityCapacity,
    InvalidPosition,
    InvalidProjectileSource,
    InvalidProjectileTarget,
    InvalidProjectileTemplate(TemplateId),
}

mod runtime_support;
pub use runtime_support::{
    AbilityEffectSite, InitError, RuntimeUnsupported, RuntimeUnsupportedDetail,
    RuntimeUnsupportedEffect, RuntimeUnsupportedReason,
};

pub const MAX_PLAYERS: u32 = 32;
pub const MAX_ENTITIES: usize = 20_000;
pub const MAX_WAYPOINTS: usize = 8;
pub const MAX_EVENT_DEPTH: u8 = 16;
pub const MAX_DERIVED_EVENTS: usize = 256;
pub const MAX_FRAME_DERIVED_EVENTS: usize = 4096;
/// Maximum occupancy probes and candidate visits by splash effects per frame.
pub const MAX_FRAME_SPLASH_WORK: usize = 65_536;
/// Maximum condition, value, named-effect and direct staged/action work per frame.
pub const MAX_FRAME_EFFECT_WORK: usize = 65_536;
/// Maximum chunk, candidate and filter work used by event area queries per frame.
pub const MAX_FRAME_AREA_WORK: usize = 65_536;
/// Maximum status validation candidate, condition and value instruction work per frame.
pub const MAX_FRAME_STATUS_WORK: usize = 65_536;
/// Total swept-vector work available across all motion phases in one frame.
pub const VECTOR_COLLISION_BUDGET: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    InvalidTopology,
    TopologyWorkLimit,
    DepthLimit,
    EventLimit,
    FrameEventLimit,
    SplashWorkLimit,
    TilePlacementLimit,
    TileCapacityLimit,
    EntityCapacity,
    EffectWorkLimit,
    PlacementNoLegalCell,
    PlacementSearchExhausted,
    AreaWorkLimit,
    ConflictingDamageWrites,
    ConflictingCounterWrites,
    ConflictingImpulseProfiles,
    ConflictingLocomotorOverrides,
    InvalidImpulse,
    ConflictingHouseOutcomeWrites,
    InvalidDamageRewrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub frame: u64,
    pub rule: EventId,
    pub kind: DiagnosticKind,
}

mod abilities;
mod cooldowns;
pub use abilities::{
    AbilityDiagnostic, AbilityDiagnosticKind, AbilityTarget, AbilityWork, CastId, CastPhase,
    CastSnapshot, MAX_ABILITY_ATTEMPTS_PER_FRAME,
};
mod trace;
pub use trace::{
    CastTraceOutcome, MAX_RULE_TRACE_PER_FRAME, RuleTraceContext, RuleTraceEvent, RuleTraceRecord,
    TraceBudget, TraceRuleOutcome, TraceStatusChange, TraceWeaponOutcome,
};
mod air_flight;
mod airborne;
mod area_effects;
mod cell_iteration;
mod auto_production;
mod conditions;
mod damage;
mod data_link;
mod effective_modifiers;
mod effects;
mod entity_view;
pub use entity_view::{RenderAimTarget, RenderEntityView};
mod events;
mod frame;
mod frame_observer;
pub use frame_observer::{FrameObserver, FramePhase, FrameStats};
mod gather;
mod hash;
mod house_outcome;
pub use house_outcome::HouseOutcome;
mod house_tags;
mod identity;
pub use identity::EntityId;
mod inspection;
mod modifiers;
mod movement;
mod nonexclusive;
mod operation_charge;
mod operation_store;
mod operations;
mod owner;
mod payer_index;
pub use movement::{
    MovementDiagnostic, MovementDiagnosticKind, MovementStatus, MovementWork, PATHS_PER_FRAME,
};
mod path_queue;
mod presentation;
pub use presentation::{MAX_PRESENTATION_EVENTS_PER_FRAME, PresentationEvent};
mod production;
pub use production::{
    MAX_PRODUCTION_ATTEMPTS_PER_FRAME, ProductionDiagnostic, ProductionDiagnosticKind,
    ProductionOperationView, ProductionOrderId, ProductionOrderSnapshot, ProductionWork,
};
mod projectile;
mod projectile_math;
#[cfg(test)]
mod projectile_spatial_tests;
mod scene;
mod scopes;
pub use scene::{
    InitialEntitySpawn, InitialScene, InitialTileResource, SceneInitError, SceneProblem,
};
mod search;
mod slot_deadline;
mod sparse_cell;
mod spatial;
mod spawn;
mod splash;
mod status;
mod storage;
mod target_filter;
mod tile_effects;
mod tile_resources;
mod timers;
mod topology;
mod vector_body;
mod vector_collision;
mod vector_motion;
pub use topology::preview::{BlueprintPreview, BlueprintPreviewCell, BlueprintPreviewError};
mod ui_view;
pub use ui_view::*;
mod values;
mod visibility;
pub use visibility::VisibilityError;
mod weapons;
mod work_clock;
use events::{Bucket, Event};
use storage::{EntityStore, House, track};
pub use tile_effects::{
    MAX_ACTIVE_TILE_EFFECTS, TILE_EFFECTS_PER_FRAME, TILE_PLACEMENTS_PER_FRAME,
    TileEffectDiagnostic,
};
pub use tile_resources::{MAX_ACTIVE_TILE_RESOURCES, TileResourceDiagnostic, TileResourceView};
pub use weapons::{WeaponDiagnostic, WeaponDiagnosticKind};

pub struct Sim {
    rules: Rules,
    rules_fingerprint: u64,
    frame: u64,
    halted: bool,
    entities: EntityStore,
    registry: identity::EntityRegistry,
    houses: Vec<House>,
    house_outcomes: Vec<HouseOutcome>,
    house_tags: house_tags::HouseTags,
    auto_production: auto_production::AutoProduction,
    house_setup: Vec<HouseSetup>,
    alliances: Vec<(u32, Group)>,
    sides: Vec<(u32, Group)>,
    global: Group,
    map: Option<Arc<StaticMap>>,
    map_fingerprint: Option<u64>,
    movement: movement::Movement,
    house_counter_index: Vec<Option<usize>>,
    roots: Vec<Event>,
    cell_entry_events: Vec<Event>,
    nonexclusive: nonexclusive::Nonexclusive,
    cell_contact_work_remaining: usize,
    cell_contact_budget_exhausted: bool,
    operation_counter_events: Vec<Event>,
    pending_operation_funds: Vec<operation_store::OperationHandle>,
    flushing_operation_funds: bool,
    retiring_accounts: Vec<SlotHandle>,
    chain: Vec<Event>,
    diagnostics: Vec<Diagnostic>,
    event_rules: events::EventRules,
    event_writes: events::BucketWrites,
    sequences: events::Sequences,
    timers: timers::Timers,
    cooldowns: cooldowns::Cooldowns,
    elapsed_timers: Vec<timers::TimerOccurrence>,
    damage: damage::Damage,
    tile_effects: tile_effects::TileEffects,
    tile_resources: tile_resources::TileResources,
    gather: gather::Gather,
    vector_scratch: vector_body::Scratch,
    vector_collision_budget_exhausted: bool,
    splash_work_remaining: usize,
    effect_work_remaining: usize,
    topology_work_remaining: usize,
    attachment_slots: Vec<u32>,
    area_work_remaining: usize,
    tile_placements_remaining: usize,
    weapons: weapons::Weapons,
    spatial: spatial::SpatialIndex,
    // Derived from immutable detector areas; excluded from simulation state.
    visibility_detector_radius: Option<i64>,
    production: production::Production,
    abilities: abilities::Abilities,
    operation_store: operation_store::OperationStore,
    // Derived from immutable rules; UI-only and intentionally excluded from state_hash.
    ui_button_validation: ui_view::UiButtonValidationCache,
    rule_trace: Option<trace::RuleTrace>,
    presentation: Option<presentation::PresentationCapture>,
}

impl Sim {
    /// Combined Q32.32 factor in stable source order, or None for a stale entity ID.
    pub fn modifier_factor(
        &self,
        entity: EntityId,
        kind: engine_schema::ModifierKind,
    ) -> Option<i64> {
        self.registry
            .get(entity)
            .map(|handle| self.combined_modifier(handle, kind))
    }
    pub fn new(rules: Rules, house_count: u32) -> Self {
        Self::try_new(rules, house_count).expect("simulation rules contain unsupported operations")
    }
    /// Rejects attached operations that this simulation cannot execute.
    pub fn try_new(rules: Rules, house_count: u32) -> Result<Self, InitError> {
        if house_count > MAX_PLAYERS {
            return Err(InitError {
                player_limit_exceeded: true,
                ..InitError::default()
            });
        }
        let setups = (0..house_count)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        Self::try_new_inner(rules, setups, None, None)
    }
    pub fn try_new_on_map(
        rules: Rules,
        houses: Vec<HouseSetup>,
        map: Arc<StaticMap>,
    ) -> Result<Self, InitError> {
        if houses.len() > MAX_PLAYERS as usize {
            return Err(InitError {
                player_limit_exceeded: true,
                ..InitError::default()
            });
        }
        Self::try_new_inner(rules, houses, Some(map), None)
    }
    fn try_new_inner(
        rules: Rules,
        setups: Vec<HouseSetup>,
        map: Option<Arc<StaticMap>>,
        prepared_resources: Option<tile_resources::TileResources>,
    ) -> Result<Self, InitError> {
        let house_count = setups.len() as u32;
        let event_rules = events::EventRules::new(&rules);
        let mut unsupported = events::compute_unsupported(&rules, &event_rules, map.is_some());
        events::validate_placement_houses(&rules, house_count, &mut unsupported);
        let gather = gather::Gather::new(&rules, map.is_some(), &mut unsupported);
        if !unsupported.details.is_empty() {
            return Err(unsupported);
        }
        let ui_button_validation = ui_view::UiButtonValidationCache::new(&rules);
        let tag_count = rules.tag_count();
        let counter_count = rules.counters().len();
        let mut timers = timers::Timers::default();
        event_rules.arm_global(&mut timers);
        let mut house_counter_index = vec![None; counter_count];
        let mut initials = Vec::new();
        for (id, def) in rules.counters().iter().enumerate() {
            if def.scope == Scope::House {
                house_counter_index[id] = Some(initials.len());
                initials.push(def.initial);
            }
        }
        let houses = (0..house_count)
            .map(|_| House {
                counters: initials.clone(),
                ..House::default()
            })
            .collect();
        let rules_fingerprint = rules.fingerprint();
        let auto_production = auto_production::AutoProduction::new(&rules, house_count as usize);
        let mut house_tags = house_tags::HouseTags::new(house_count as usize);
        house_tags.watch_rules(&rules);
        let map_fingerprint = map.as_ref().map(|map| map.fingerprint());
        let mut movement = movement::Movement::new(map.as_deref());
        movement.prewarm_zones(map.as_deref(), &rules);
        let tile_effects = tile_effects::TileEffects::new(map.as_deref());
        let nonexclusive = nonexclusive::Nonexclusive::new(map.as_deref());
        let tile_resources = match prepared_resources {
            Some(resources) => resources,
            None => tile_resources::TileResources::prepare(map.as_deref(), &rules, None).map_err(
                |error| match error {
                    tile_resources::TileResourceInitError::Rule(id) => {
                        scene::resource_rule_error(id)
                    }
                    _ => unreachable!("no scene entries"),
                },
            )?,
        };
        let weapons = weapons::Weapons::new(&rules);
        let visibility_detector_radius = visibility::max_detector_radius(&rules);
        let mut spatial = spatial::SpatialIndex::new(map.as_deref());
        spatial.configure_tags(
            rules.tag_count(),
            rules
                .search_areas
                .iter()
                .filter_map(|area| area.index_tag)
                .chain(
                    rules
                        .weapon_slots
                        .iter()
                        .filter_map(|slot| slot.search_area.and_then(|area| area.index_tag)),
                )
                .chain(
                    rules
                        .templates()
                        .iter()
                        .filter_map(|entity| entity.visibility_detector_tag),
                ),
        );
        Ok(Self {
            rules,
            rules_fingerprint,
            frame: 0,
            halted: false,
            entities: EntityStore::new(tag_count, counter_count),
            registry: identity::EntityRegistry::default(),
            houses,
            house_outcomes: vec![HouseOutcome::Active; house_count as usize],
            house_tags,
            auto_production,
            alliances: scopes::new_groups(setups.iter().map(|h| h.alliance)),
            sides: scopes::new_groups(setups.iter().map(|h| h.side)),
            house_setup: setups,
            global: Group::default(),
            map,
            map_fingerprint,
            movement,
            house_counter_index,
            roots: Vec::new(),
            cell_entry_events: Vec::new(),
            nonexclusive,
            cell_contact_work_remaining: nonexclusive::CONTACT_WORK_PER_FRAME,
            cell_contact_budget_exhausted: false,
            operation_counter_events: Vec::new(),
            pending_operation_funds: Vec::new(),
            flushing_operation_funds: false,
            retiring_accounts: Vec::new(),
            chain: Vec::new(),
            diagnostics: Vec::new(),
            event_rules,
            event_writes: events::BucketWrites::default(),
            sequences: events::Sequences::default(),
            timers,
            cooldowns: cooldowns::Cooldowns::default(),
            elapsed_timers: Vec::new(),
            damage: damage::Damage::default(),
            tile_effects,
            tile_resources,
            gather,
            vector_scratch: vector_body::Scratch::default(),
            vector_collision_budget_exhausted: false,
            splash_work_remaining: MAX_FRAME_SPLASH_WORK,
            effect_work_remaining: MAX_FRAME_EFFECT_WORK,
            topology_work_remaining: topology::preflight::MAX_TOPOLOGY_WORK,
            attachment_slots: Vec::new(),
            area_work_remaining: MAX_FRAME_AREA_WORK,
            tile_placements_remaining: TILE_PLACEMENTS_PER_FRAME,
            weapons,
            spatial,
            visibility_detector_radius,
            production: production::Production::default(),
            abilities: abilities::Abilities::default(),
            operation_store: operation_store::OperationStore::new(counter_count),
            ui_button_validation,
            rule_trace: None,
            presentation: None,
        })
    }
    /// Diagnostics from the most recent attempted frame, in deterministic order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Whether a vector step was deferred because its collision work was exhausted.
    pub fn vector_collision_budget_exhausted(&self) -> bool {
        self.vector_collision_budget_exhausted
    }
    fn despawn_entity<const TRACE: bool>(&mut self, entity: SlotHandle) {
        self.despawn_entity_with_refund::<TRACE>(entity, true);
    }
    fn despawn_entity_with_refund<const TRACE: bool>(&mut self, entity: SlotHandle, refund: bool) {
        self.remove_entity::<TRACE>(entity, refund, false);
    }
    fn destroy_entity_with_refund<const TRACE: bool>(&mut self, entity: SlotHandle, refund: bool) {
        self.remove_entity::<TRACE>(entity, refund, true);
    }
    fn remove_entity<const TRACE: bool>(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        destroyed: bool,
    ) {
        let owns_retirement = self.retiring_accounts.is_empty();
        if owns_retirement {
            // Topology has a single, acyclic parent; each descendant occurs once.
            let mut pending = std::mem::take(&mut self.retiring_accounts);
            pending.push(entity);
            let mut index = 0;
            while index < pending.len() {
                let current = pending[index];
                pending.extend_from_slice(self.container_children(current));
                pending.extend_from_slice(self.attachment_children(current));
                index += 1;
            }
            pending.sort_unstable();
            self.retiring_accounts = pending;
        }
        let owns_link_batch = !self.data_link_batch_active();
        if owns_link_batch {
            self.set_data_link_retirements(&[]);
        }
        let observation = if destroyed {
            self.capture_presentation_entity_event(entity, true)
        } else {
            None
        };
        self.retire_entity_operations(entity, refund);
        self.operation_store.detach_entity_payer(entity);
        self.despawn_topology_children::<TRACE>(entity, refund, destroyed);
        self.remove_data_links(entity);
        let slot = entity.slot;
        let house = self.entities.owners[slot as usize];
        self.auto_production.unmount(house, entity);
        for &tag in &self.entities.entity_components[slot as usize].tags {
            self.house_tags.change(house, TagId(tag), false);
            self.auto_production.wake_tag(house, TagId(tag));
        }
        if let Some(pose) = self.spatial_pose_slot(entity) {
            let membership =
                spatial::Membership::for_pose(pose, self.entities.health.get(slot).is_some());
            self.spatial.remove(entity, pose.position, membership);
        }
        self.spatial.clear_tags(entity);
        self.weapons.despawn(entity);
        self.timers.remove_entity(entity);
        self.cooldowns.retire_all(entity);
        self.release_topology_occupancy(entity);
        if let Some(observation) = observation {
            self.record_presentation(observation);
        }
        if TRACE {
            let id = self.registry.id(entity);
            for status in self.entities.statuses.ids(entity) {
                self.trace_entity(
                    id,
                    RuleTraceEvent::Status {
                        status,
                        change: TraceStatusChange::Removed,
                        validator: None,
                        pulse: None,
                    },
                );
            }
        }
        self.registry.remove(entity);
        let speed_targets = self.entities.modifiers.speed_targets(entity);
        self.entities.despawn(entity);
        for target in speed_targets {
            self.operation_speed_changed(target);
        }
        if owns_link_batch {
            self.finalize_data_link_transfers();
            self.clear_data_link_retirements();
        }
        if owns_retirement {
            self.retiring_accounts.clear();
        }
    }
    fn add_counter(&mut self, target: SlotTarget, id: CounterId, delta: i64) -> bool {
        let Some(value) = self.counter_candidate(target, id, i128::from(delta)) else {
            return false;
        };
        self.set_counter(target, id, value);
        true
    }
    fn counter_candidate(&self, target: SlotTarget, id: CounterId, delta: i128) -> Option<i64> {
        let def = &self.rules.counters()[id.0 as usize];
        let old = self.counter_slot(target, id).expect("valid counter target");
        let value =
            (i128::from(old) + delta).clamp(i128::from(def.min), i128::from(def.max)) as i64;
        (value != old).then_some(value)
    }
    fn set_entity_tag(&mut self, slot: u32, tag: TagId, present: bool) {
        let entity = SlotHandle {
            slot,
            generation: self.entities.generations[slot as usize],
        };
        let old = self.has_tag_slot(SlotTarget::Entity(entity), tag);
        self.entities.set_tag(slot, tag.0, present);
        self.sync_link_tag(entity, tag, old);
    }
    fn set_counter(&mut self, target: SlotTarget, id: CounterId, value: i64) {
        let nondefault = value != self.rules.counters()[id.0 as usize].initial;
        match target {
            SlotTarget::Entity(e) => {
                let increased = self.counter_slot(target, id).is_some_and(|old| value > old);
                self.entities.set_counter(e.slot, id.0, value, nondefault);
                self.auto_production.wake_entity_counter(e, id, increased);
                if increased {
                    self.queue_operation_funds(operation_store::PayerAccount::Entity(e), id);
                }
            }
            SlotTarget::House(h) => {
                let house = &mut self.houses[h.0 as usize];
                let old = &mut house.counters[self.house_counter_index[id.0 as usize].unwrap()];
                let increased = value > *old;
                self.auto_production.wake_counter(h, id, increased);
                *old = value;
                track(&mut house.changed_counters, id.0, nondefault);
                if increased {
                    self.queue_operation_funds(operation_store::PayerAccount::House(h), id);
                }
            }
            target => {
                if let SlotTarget::Ally(AllianceId(group)) = target {
                    scopes::ensure_group(&mut self.alliances, group);
                }
                let group = self.group_mut(target).expect("valid group");
                match (
                    group.counters.binary_search_by_key(&id, |entry| entry.0),
                    nondefault,
                ) {
                    (Ok(i), true) => group.counters[i].1 = value,
                    (Err(i), true) => group.counters.insert(i, (id, value)),
                    (Ok(i), false) => {
                        group.counters.remove(i);
                    }
                    (Err(_), false) => {}
                }
                self.prune_unreferenced_group(target);
            }
        }
    }
}

#[cfg(test)]
mod pose_tests;
#[cfg(test)]
mod tests;
