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
    TemplateId,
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
    RequestAbility {
        house: HouseId,
        caster: EntityId,
        ability: engine_schema::AbilityId,
    },
    CancelProduction {
        house: HouseId,
        factory: EntityId,
        order: ProductionOrderId,
    },
    SelectAbilityTarget {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        target: AbilityTarget,
    },
    CancelAbility {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeUnsupported {
    Event(EventId),
    Counter(CounterId),
    Entity(TemplateId),
    Status(engine_schema::StatusId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitError {
    pub unsupported_operations: Vec<RuntimeUnsupported>,
    pub player_limit_exceeded: bool,
}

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
    AreaWorkLimit,
    ConflictingDamageWrites,
    InvalidDamageRewrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub frame: u64,
    pub rule: EventId,
    pub kind: DiagnosticKind,
}

mod abilities;
pub use abilities::{
    AbilityDiagnostic, AbilityDiagnosticKind, AbilityTarget, AbilityWork, CastId, CastPhase,
    CastSnapshot, MAX_ABILITY_ATTEMPTS_PER_FRAME,
};
mod trace;
pub use trace::{CastTraceOutcome, RuleTraceEvent, RuleTraceRecord};
mod area_effects;
mod auto_production;
mod conditions;
mod damage;
mod data_link;
mod effects;
mod events;
mod hash;
mod house_tags;
mod identity;
pub use identity::EntityId;
mod modifiers;
mod movement;
mod owner;
pub use movement::{
    MovementDiagnostic, MovementDiagnosticKind, MovementStatus, MovementWork, PATHS_PER_FRAME,
};
mod path_queue;
mod production;
pub use production::{
    MAX_PRODUCTION_ATTEMPTS_PER_FRAME, ProductionDiagnostic, ProductionDiagnosticKind,
    ProductionOrderId, ProductionOrderSnapshot, ProductionWork,
};
mod projectile;
mod projectile_math;
#[cfg(test)]
mod projectile_spatial_tests;
mod scopes;
mod search;
mod spatial;
mod spawn;
mod splash;
mod status;
mod storage;
mod target_filter;
mod tile_effects;
mod timers;
mod topology;
mod values;
mod weapons;
use events::{Bucket, Event};
use storage::{EntityStore, House, track};
pub use tile_effects::{
    MAX_ACTIVE_TILE_EFFECTS, TILE_EFFECTS_PER_FRAME, TILE_PLACEMENTS_PER_FRAME,
    TileEffectDiagnostic,
};
pub use weapons::{WeaponDiagnostic, WeaponDiagnosticKind};

pub struct Sim {
    rules: Rules,
    rules_fingerprint: u64,
    frame: u64,
    halted: bool,
    entities: EntityStore,
    registry: identity::EntityRegistry,
    houses: Vec<House>,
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
    chain: Vec<Event>,
    diagnostics: Vec<Diagnostic>,
    event_rules: events::EventRules,
    event_writes: events::BucketWrites,
    sequences: events::Sequences,
    timers: timers::Timers,
    elapsed_timers: Vec<timers::TimerOccurrence>,
    damage: damage::Damage,
    tile_effects: tile_effects::TileEffects,
    projectile_updates: Vec<projectile::FlightUpdate>,
    splash_work_remaining: usize,
    effect_work_remaining: usize,
    topology_work_remaining: usize,
    attachment_slots: Vec<u32>,
    area_work_remaining: usize,
    tile_placements_remaining: usize,
    weapons: weapons::Weapons,
    spatial: spatial::SpatialIndex,
    production: production::Production,
    abilities: abilities::Abilities,
    rule_trace: Option<Vec<RuleTraceRecord>>,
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
                unsupported_operations: Vec::new(),
                player_limit_exceeded: true,
            });
        }
        let setups = (0..house_count)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        Self::try_new_inner(rules, setups, None)
    }
    pub fn try_new_on_map(
        rules: Rules,
        houses: Vec<HouseSetup>,
        map: Arc<StaticMap>,
    ) -> Result<Self, InitError> {
        if houses.len() > MAX_PLAYERS as usize {
            return Err(InitError {
                unsupported_operations: Vec::new(),
                player_limit_exceeded: true,
            });
        }
        Self::try_new_inner(rules, houses, Some(map))
    }
    fn try_new_inner(
        rules: Rules,
        setups: Vec<HouseSetup>,
        map: Option<Arc<StaticMap>>,
    ) -> Result<Self, InitError> {
        let house_count = setups.len() as u32;
        let event_rules = events::EventRules::new(&rules);
        let unsupported_operations =
            events::compute_unsupported(&rules, &event_rules, map.is_some());
        if !unsupported_operations.is_empty() {
            return Err(InitError {
                unsupported_operations,
                player_limit_exceeded: false,
            });
        }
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
        let map_fingerprint = map.as_ref().map(|map| map.fingerprint());
        let movement = movement::Movement::new(map.as_deref());
        let tile_effects = tile_effects::TileEffects::new(map.as_deref());
        let weapons = weapons::Weapons::new();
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
            house_tags: house_tags::HouseTags::new(house_count as usize),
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
            chain: Vec::new(),
            diagnostics: Vec::new(),
            event_rules,
            event_writes: events::BucketWrites::default(),
            sequences: events::Sequences::default(),
            timers,
            elapsed_timers: Vec::new(),
            damage: damage::Damage::default(),
            tile_effects,
            projectile_updates: Vec::new(),
            splash_work_remaining: MAX_FRAME_SPLASH_WORK,
            effect_work_remaining: MAX_FRAME_EFFECT_WORK,
            topology_work_remaining: topology::preflight::MAX_TOPOLOGY_WORK,
            attachment_slots: Vec::new(),
            area_work_remaining: MAX_FRAME_AREA_WORK,
            tile_placements_remaining: TILE_PLACEMENTS_PER_FRAME,
            weapons,
            spatial,
            production: production::Production::default(),
            abilities: abilities::Abilities::default(),
            rule_trace: None,
        })
    }
    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.slot_handles()
            .map(|handle| self.registry.id(handle).expect("registered live entity"))
    }
    pub fn is_alive(&self, id: EntityId) -> bool {
        self.registry.get(id).is_some_and(|e| self.is_alive_slot(e))
    }
    pub fn position(&self, id: EntityId) -> Option<Position> {
        self.position_slot(self.registry.get(id)?)
    }
    pub fn spatial_pose(&self, id: EntityId) -> Option<SpatialPose> {
        self.spatial_pose_slot(self.registry.get(id)?)
    }
    pub fn owner(&self, id: EntityId) -> Option<HouseId> {
        self.owner_slot(self.registry.get(id)?)
    }
    pub fn template(&self, id: EntityId) -> Option<TemplateId> {
        self.template_slot(self.registry.get(id)?)
    }
    pub fn facing(&self, id: EntityId) -> Option<u16> {
        self.facing_slot(self.registry.get(id)?)
    }
    pub fn has_tag(&self, target: ScopeTarget, tag: TagId) -> bool {
        self.resolve_target(target)
            .is_some_and(|t| self.has_tag_slot(t, tag))
    }
    pub fn counter(&self, target: ScopeTarget, id: CounterId) -> Option<i64> {
        self.counter_slot(self.resolve_target(target)?, id)
    }
    fn resolve_target(&self, target: ScopeTarget) -> Option<SlotTarget> {
        Some(match target {
            ScopeTarget::Entity(e) => SlotTarget::Entity(self.registry.get(e)?),
            ScopeTarget::House(h) => SlotTarget::House(h),
            ScopeTarget::Ally(a) => SlotTarget::Ally(a),
            ScopeTarget::Side(s) => SlotTarget::Side(s),
            ScopeTarget::Global => SlotTarget::Global,
        })
    }
    fn movement_entities(&self, entities: &[EntityId]) -> Vec<SlotHandle> {
        let invalid = SlotHandle {
            slot: MAX_ENTITIES as u32,
            generation: 0,
        };
        entities
            .iter()
            .map(|&id| self.registry.get(id).unwrap_or(invalid))
            .collect()
    }
    fn slot_handles(&self) -> impl Iterator<Item = SlotHandle> + '_ {
        self.entities
            .live
            .iter()
            .enumerate()
            .filter(|(_, live)| **live)
            .map(|(slot, _)| SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            })
    }
    fn is_alive_slot(&self, entity: SlotHandle) -> bool {
        self.entities
            .live
            .get(entity.slot as usize)
            .copied()
            .unwrap_or(false)
            && self.entities.generations[entity.slot as usize] == entity.generation
    }
    fn position_slot(&self, entity: SlotHandle) -> Option<Position> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.entities.positions[entity.slot as usize])
    }
    fn spatial_pose_slot(&self, entity: SlotHandle) -> Option<SpatialPose> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.stored_spatial_pose(entity.slot as usize))
    }
    fn stored_spatial_pose(&self, i: usize) -> SpatialPose {
        SpatialPose {
            position: self.entities.positions[i],
            z: self.entities.heights[i],
            layer: self.entities.layers[i],
            surface_id: self.entities.surfaces[i],
        }
    }
    fn indexed_pose(&self, slot: u32) -> Option<(SlotHandle, SpatialPose)> {
        let entity = SlotHandle {
            slot,
            generation: *self.entities.generations.get(slot as usize)?,
        };
        Some((entity, self.spatial_pose_slot(entity)?))
    }
    fn terrain_z(&self, position: Position) -> Option<SimFixed> {
        let cell = self.map.as_ref()?.cell(position.cell_floor())?;
        Some(engine_math::terrain_level_z(cell.height))
    }
    fn commit_spatial_pose(&mut self, entity: SlotHandle, pose: SpatialPose) {
        let old = self.spatial_pose_slot(entity).expect("live entity");
        let moved = old.position != pose.position;
        let reclassified = old.layer != pose.layer || old.surface_id != pose.surface_id;
        if moved || reclassified {
            let vitality = self.entities.health.get(entity.slot).is_some();
            let old_membership = spatial::Membership::for_pose(old, vitality);
            let new_membership = spatial::Membership::for_pose(pose, vitality);
            if old_membership == new_membership {
                self.spatial
                    .moved(entity, old.position, pose.position, old_membership);
            } else {
                self.spatial.remove(entity, old.position, old_membership);
                self.spatial.insert(entity, pose.position, new_membership);
            }
        }
        let i = entity.slot as usize;
        if moved {
            self.entities.positions[i] = pose.position;
        }
        self.entities.heights[i] = pose.z;
        if reclassified {
            self.entities.layers[i] = pose.layer;
            self.entities.surfaces[i] = pose.surface_id;
        }
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    fn owner_slot(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.owners[entity.slot as usize])
    }
    fn template_slot(&self, entity: SlotHandle) -> Option<TemplateId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.templates[entity.slot as usize])
    }
    fn facing_slot(&self, entity: SlotHandle) -> Option<u16> {
        self.is_alive_slot(entity)
            .then(|| self.topology_facing(entity))
    }
    fn has_tag_slot(&self, target: SlotTarget, tag: TagId) -> bool {
        let i = tag.0 as usize;
        match target {
            SlotTarget::Entity(e) => {
                self.is_alive_slot(e)
                    && self
                        .entities
                        .entity_tags
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.contains(e.slot as usize))
            }
            SlotTarget::House(h) => self
                .houses
                .get(h.0 as usize)
                .is_some_and(|house| house.tags.contains(i)),
            target => self
                .group(target)
                .is_some_and(|group| group.tags.contains(tag.0 as usize)),
        }
    }
    fn counter_slot(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let def = self.rules.counters().get(id.0 as usize)?;
        match (target, def.scope) {
            (SlotTarget::Entity(e), Scope::Entity) if self.is_alive_slot(e) => Some(
                self.entities.entity_counters[id.0 as usize]
                    .as_ref()
                    .and_then(|s| s.get(e.slot))
                    .copied()
                    .unwrap_or(def.initial),
            ),
            (SlotTarget::House(h), Scope::House) => self
                .houses
                .get(h.0 as usize)
                .map(|house| house.counters[self.house_counter_index[id.0 as usize].unwrap()]),
            (target @ SlotTarget::Ally(_), Scope::Ally)
            | (target @ SlotTarget::Global, Scope::Global) => {
                Some(self.group(target).map_or(def.initial, |group| {
                    group
                        .counters
                        .binary_search_by_key(&id, |entry| entry.0)
                        .ok()
                        .map_or(def.initial, |i| group.counters[i].1)
                }))
            }
            _ => None,
        }
    }
    /// Diagnostics from the most recent attempted frame, in deterministic order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
    /// Advances one frame. The first successful step returns frame 1.
    pub fn step(&mut self, commands: &[Command]) -> Result<u64, StepError> {
        if self.halted {
            return Err(StepError::Halted);
        }
        let result = self.step_inner(commands);
        if result.is_err() {
            self.halted = true;
        }
        result
    }
    fn step_inner(&mut self, commands: &[Command]) -> Result<u64, StepError> {
        self.diagnostics.clear();
        self.splash_work_remaining = MAX_FRAME_SPLASH_WORK;
        self.effect_work_remaining = MAX_FRAME_EFFECT_WORK;
        self.topology_work_remaining = topology::preflight::MAX_TOPOLOGY_WORK;
        self.area_work_remaining = MAX_FRAME_AREA_WORK;
        self.tile_placements_remaining = TILE_PLACEMENTS_PER_FRAME;
        self.movement.clear_diagnostics();
        self.tile_effects.clear_diagnostic();
        self.weapons.clear_diagnostics();
        self.reset_production_work();
        self.reset_ability_diagnostics();
        self.roots.clear();
        self.frame = self.frame.checked_add(1).ok_or(StepError::FrameOverflow)?;
        for command in commands {
            let root = match *command {
                Command::Spawn {
                    template,
                    house,
                    position,
                } => {
                    if house.0 as usize >= self.houses.len() {
                        return Err(StepError::InvalidHouse(house));
                    }
                    if self.rules.templates().get(template.0 as usize).is_none() {
                        return Err(StepError::InvalidTemplate(template));
                    }
                    if self.rules.templates()[template.0 as usize]
                        .locomotor
                        .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                        .is_some_and(|locomotor| {
                            locomotor.mode == Some(engine_schema::LocomotorMode::Ballistic)
                        })
                    {
                        return Err(StepError::InvalidProjectileTemplate(template));
                    }
                    if !self.can_spawn_topology(template, position) {
                        return Err(StepError::InvalidPosition);
                    }
                    let pose = SpatialPose {
                        position,
                        z: self.terrain_z(position).unwrap_or(SimFixed::from_bits(0)),
                        layer: Layer::Ground,
                        surface_id: 0,
                    };
                    let entity = self.register_spawn(template, house, pose)?;
                    self.spawn_topology(entity, template, position);
                    Some(Event {
                        bucket: Some(Bucket::Spawn),
                        subject: SlotTarget::Entity(entity),
                        source: None,
                        caster_house: Some(house),
                        target: None,
                        depth: 0,
                        sequence_parent: None,
                    })
                }
                Command::Despawn { entity } => {
                    let entity = self
                        .registry
                        .get(entity)
                        .ok_or(StepError::InvalidEntity(entity))?;
                    self.despawn_entity(entity);
                    None
                }
                Command::AddCounter {
                    target,
                    counter,
                    delta,
                } => {
                    let target = match self.resolve_target(target) {
                        Some(SlotTarget::House(h)) if h.0 as usize >= self.houses.len() => {
                            return Err(StepError::InvalidHouse(h));
                        }
                        Some(target) => target,
                        None => {
                            let ScopeTarget::Entity(id) = target else {
                                unreachable!("only entity targets need registry resolution");
                            };
                            return Err(StepError::InvalidEntity(id));
                        }
                    };
                    if self.rules.counters().get(counter.0 as usize).is_none() {
                        return Err(StepError::InvalidCounter(counter));
                    }
                    if self.counter_slot(target, counter).is_none() {
                        return Err(StepError::CounterScopeMismatch(counter));
                    }
                    self.add_counter(target, counter, delta)
                        .then(|| Event::counter(target, counter, 0))
                }
                Command::SetAlliance { house, alliance } => {
                    let Some(setup) = self.house_setup.get_mut(house.0 as usize) else {
                        return Err(StepError::InvalidHouse(house));
                    };
                    let old_alliance = setup.alliance;
                    setup.alliance = alliance;
                    scopes::ensure_group(&mut self.alliances, alliance);
                    if old_alliance != alliance
                        && !self.house_setup.iter().any(|h| h.alliance == old_alliance)
                    {
                        scopes::remove_empty_group(&mut self.alliances, old_alliance);
                    }
                    None
                }
                Command::RequestAbility {
                    house,
                    caster,
                    ability,
                } => {
                    if self
                        .rules
                        .abilities
                        .get(ability.0 as usize)
                        .is_some_and(|def| {
                            def.queue_manager.is_some() || def.produce_entity.is_some()
                        })
                    {
                        self.request_production(house, caster, ability)
                    } else {
                        self.trace_event(RuleTraceEvent::Request {
                            house,
                            caster,
                            ability,
                        });
                        self.request_active_ability(house, caster, ability);
                        None
                    }
                }
                Command::CancelProduction {
                    house,
                    factory,
                    order,
                } => {
                    self.request_cancel_production(house, factory, order);
                    None
                }
                Command::SelectAbilityTarget {
                    house,
                    caster,
                    cast,
                    target,
                } => {
                    self.trace_event(RuleTraceEvent::Select {
                        house,
                        caster,
                        cast,
                        target,
                    });
                    self.select_active_target(house, caster, cast, target);
                    None
                }
                Command::CancelAbility {
                    house,
                    caster,
                    cast,
                } => {
                    self.trace_event(RuleTraceEvent::Cancel {
                        house,
                        caster,
                        cast,
                    });
                    self.cancel_active_ability(house, caster, cast);
                    None
                }
                Command::Move {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    let entities = self.movement_entities(entities);
                    self.issue_movement(house, &entities, &[target], append, false);
                    None
                }
                Command::Patrol {
                    house,
                    ref entities,
                    ref points,
                    append,
                } => {
                    let entities = self.movement_entities(entities);
                    self.issue_movement(house, &entities, points, append, true);
                    None
                }
            };
            if let Some(root) = root {
                self.roots.push(root);
            }
            self.collect_production_counter_roots();
            self.collect_ability_counter_roots();
        }
        self.begin_status_frame();
        let mut roots = std::mem::take(&mut self.roots);
        let mut frame_derived = 0;
        let mut frame_fused = false;
        for root in roots.drain(..) {
            if !frame_fused {
                self.drain(root, &[], &mut frame_derived, &mut frame_fused);
            }
        }
        self.roots = roots;
        self.advance_movement();
        self.refresh_attachments();
        self.advance_projectiles(&mut frame_derived, &mut frame_fused);
        self.advance_tile_effects(&mut frame_derived, &mut frame_fused);
        self.settle_effects(&mut frame_derived, &mut frame_fused);
        self.drain_production_counters(&mut frame_derived, &mut frame_fused);
        self.advance_production(&mut frame_derived, &mut frame_fused);
        self.advance_abilities(&mut frame_derived, &mut frame_fused);
        if !frame_fused {
            self.auto_weapons(&mut frame_derived, &mut frame_fused);
            self.settle_effects(&mut frame_derived, &mut frame_fused);
        }
        self.drain_due_events(&mut frame_derived, &mut frame_fused);
        self.settle_effects(&mut frame_derived, &mut frame_fused);
        self.drain_due_statuses(&mut frame_derived, &mut frame_fused);
        self.settle_effects(&mut frame_derived, &mut frame_fused);
        self.drain_production_counters(&mut frame_derived, &mut frame_fused);
        self.drain_ability_counter_events(&mut frame_derived, &mut frame_fused);
        self.advance_auto_production(&mut frame_derived, &mut frame_fused);
        Ok(self.frame)
    }
    fn despawn_entity(&mut self, entity: SlotHandle) {
        self.despawn_entity_with_refund(entity, true);
    }
    fn despawn_entity_with_refund(&mut self, entity: SlotHandle, refund: bool) {
        self.remove_factory_production(entity, refund);
        self.remove_ability_entity(entity);
        self.despawn_topology_children(entity, refund);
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
        self.release_topology_occupancy(entity);
        self.registry.remove(entity);
        self.entities.despawn(entity);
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
                self.entities.set_counter(e.slot, id.0, value, nondefault);
            }
            SlotTarget::House(h) => {
                let house = &mut self.houses[h.0 as usize];
                let old = &mut house.counters[self.house_counter_index[id.0 as usize].unwrap()];
                // Only increased balances can make a new automatic order affordable.
                if value > *old {
                    self.auto_production.wake_counter(h, id);
                }
                *old = value;
                track(&mut house.changed_counters, id.0, nondefault);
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
