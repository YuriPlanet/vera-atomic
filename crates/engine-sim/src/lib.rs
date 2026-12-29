// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic, single-writer fixed-step simulation.
//!
//! A step applies commands in order, then processes their root events in order.
//! Invalid inputs are fail-stop: a step may have committed changes
//! before returning an error, and no subsequent step is accepted. Discard or
//! restore the simulation after an error.

#![forbid(unsafe_code)]

pub mod following_trail;
pub mod threat;

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
pub use engine_schema::Rules;
use engine_schema::{
    ActorSelector, Condition, CounterId, Effect, EventId, EventKind, Scope, TagId, TemplateId,
    TileResourceId,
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
/// An explicit layered surface point. Surface 0 is a real surface, never a null target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceTarget {
    pub node: engine_map::SurfaceNode,
    pub position: Position,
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
    /// Trusted scene spawn on a specific static ground surface.
    SpawnOnSurface {
        template: TemplateId,
        house: HouseId,
        position: Position,
        surface_id: u16,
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
    /// Move or attack-move with an explicit nonzero threat-avoidance override.
    MoveWithThreatAvoidance {
        house: HouseId,
        entities: Vec<EntityId>,
        target: CellCoord,
        append: bool,
        attack_move: bool,
        coefficient: std::num::NonZeroU32,
    },
    /// Move to a specific surface using the ordinary ground movement executor.
    MoveOnSurface {
        house: HouseId,
        entities: Vec<EntityId>,
        target: engine_map::SurfaceNode,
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
        /// Permit damage-driven retaliation independently of normal acquisition.
        retaliate: bool,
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
    /// The server validates the selection, ranks candidates and admits each
    /// surviving actor through the ordinary operation path.
    DispatchAbility {
        house: HouseId,
        entities: Vec<EntityId>,
        ability: engine_schema::AbilityId,
        target: Option<AbilityTarget>,
    },
    RequestAbility {
        house: HouseId,
        caster: AbilityCaster,
        ability: engine_schema::AbilityId,
    },
    CancelOperation {
        house: HouseId,
        operation: OperationId,
    },
    SelectAbilityTarget {
        house: HouseId,
        caster: AbilityCaster,
        cast: CastId,
        /// Zero-based index in the cast sequence that requested this input.
        stage: u16,
        /// Generation of this prompt. Only reopening a consumed input advances it.
        attempt: u16,
        target: AbilityTarget,
    },
    Gather {
        house: HouseId,
        entities: Vec<EntityId>,
        resource: TileResourceId,
        /// With no selected cell, the gatherer finds a nearby source.
        target: Option<CellCoord>,
    },
    /// Observer-only signal. No ability, charge, order or entity set is modified.
    SignalUi {
        house: HouseId,
        slot: engine_schema::UiSlotId,
    },
    Scatter {
        house: HouseId,
        entities: Vec<EntityId>,
    },
    SetOperationHold {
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
    Cast {
        caster: AbilityCaster,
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

pub use core::navigation_map::{NavigationInitError, NavigationProblem};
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
    InvalidAbilityTarget,
    TopologyWorkLimit,
    DepthLimit,
    EventLimit,
    FrameEventLimit,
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
    ConflictingAppearanceWrites,
    InvalidDamageRewrite,
    FogWorkLimit,
    WatchWorkLimit,
    WatchCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub frame: u64,
    pub rule: EventId,
    pub kind: DiagnosticKind,
}

mod core;
mod watch;
pub use core::hash::StateHashWork;
pub(crate) use core::{
    frame_observer, hash, identity, operations, runtime_support, scene, scopes, slot_deadline,
    sparse_cell, storage, trace, values, work_clock,
};
pub use watch::WatchStats;
mod rules_eval;
pub(crate) use rules_eval::{
    conditions, effective_modifiers, effects, modifiers, target_filter, timers,
};
#[path = "events/mod.rs"]
mod events_domain;
pub(crate) use events_domain::events;
#[path = "abilities/mod.rs"]
mod abilities_domain;
pub(crate) use abilities_domain::{
    abilities, auto_production, cooldowns, operation_charge, operation_store, payer_index,
    production,
};
mod motion;
pub(crate) use motion::{
    air_flight, cell_iteration, movement, nonexclusive, search, vector_body, vector_motion,
};
mod combat;
pub(crate) use combat::{area_effects, damage, projectile, projectile_math, status, weapons};
mod world;
pub(crate) use abilities::CastActor;
pub use abilities::{
    AbilityCaster, AbilityDiagnostic, AbilityDiagnosticKind, AbilityTarget, AbilityWork, CastId,
    CastPhase, CastSnapshot, DispatchSummary, MAX_ABILITY_ATTEMPTS_PER_FRAME,
};
pub use core::receipts::{AbilityReceipts, CommandRejection};
pub use entity_view::{RenderAimTarget, RenderEntityView};
use events::{Bucket, Event};
pub use frame_observer::{FogOperation, FrameObserver, FramePhase, FrameStats};
pub use house_outcome::HouseOutcome;
pub use identity::EntityId;
pub use movement::{
    DebugArc, DebugLease, DebugMovement, DebugPathStep, GroundReservation, MovementDiagnostic,
    MovementDiagnosticKind, MovementStatus, MovementWork, PATHS_PER_FRAME,
};
pub use presentation::{
    ChargePhase, CounterReceipt, MAX_PRESENTATION_EVENTS_PER_FRAME, Notice, OperationFeedback,
    OperationPhase, PresentationEvent, SiteAnnouncement,
};
pub use production::{
    MAX_PRODUCTION_ATTEMPTS_PER_FRAME, ProductionDiagnostic, ProductionDiagnosticKind,
    ProductionOperationView, ProductionOrderId, ProductionOrderSnapshot, ProductionWork,
};
pub use scene::{
    InitialEntitySpawn, InitialScene, InitialTileResource, SceneInitError, SceneProblem,
};
use storage::{EntityStore, House, track};
pub use tile_effects::{
    MAX_ACTIVE_TILE_EFFECTS, TILE_EFFECTS_PER_FRAME, TILE_PLACEMENTS_PER_FRAME,
    TileEffectDiagnostic,
};
pub use tile_resources::{MAX_ACTIVE_TILE_RESOURCES, TileResourceDiagnostic, TileResourceView};
pub use topology::preview::{BlueprintPreview, BlueprintPreviewCell, BlueprintPreviewError};
pub use topology::{template_clearance_allows_cell, template_terrain_allows_cell};
pub use trace::{
    CastTraceOutcome, MAX_RULE_TRACE_PER_FRAME, RuleTraceContext, RuleTraceEvent, RuleTraceRecord,
    TraceBudget, TraceRuleOutcome, TraceStatusChange, TraceWeaponOutcome,
};
pub use ui_view::*;
pub use visibility::VisibilityError;
pub use weapons::{WeaponDiagnostic, WeaponDiagnosticKind};
pub use world::fog::FogCell;
pub(crate) use world::fog::{FogOp, PreparedFog};
pub use world::owner::OwnerBinding;
pub use world::visibility::{ObservedIdentity, ObservedIntent, VisibilityAccess};
pub(crate) use world::{
    data_link, entity_view, gather, house_outcome, house_tags, presentation, spatial, tile_effects,
    tile_resources, topology, ui_view, visibility,
};

pub struct Sim {
    rules: Rules,
    rules_fingerprint: u64,
    threat_sources_fingerprint: u64,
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
    surface_passability: core::passability::SurfacePassability,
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
    watches: Option<Box<watch::WatchState>>,
    event_writes: events::BucketWrites,
    sequences: events::Sequences,
    timers: timers::Timers,
    cooldowns: cooldowns::Cooldowns,
    elapsed_timers: Vec<timers::TimerOccurrence>,
    damage: damage::Damage,
    fields: world::fields::CellFields,
    tile_effects: tile_effects::TileEffects,
    tile_resources: tile_resources::TileResources,
    gather: gather::Gather,
    vector_scratch: vector_body::Scratch,
    vector_collision_budget_exhausted: bool,
    vector_body_credit: u32,
    effect_work_remaining: usize,
    topology_work_remaining: usize,
    attachment_slots: Vec<u32>,
    area_work_remaining: usize,
    tile_placements_remaining: usize,
    weapons: weapons::Weapons,
    spatial: spatial::SpatialIndex,
    fog: Option<world::fog::FogState>,
    // Derived from immutable detector areas; excluded from simulation state.
    detection_bounds: visibility::DetectionBounds,
    production: production::Production,
    // Derived from immutable rules; admission cache is not simulation state.
    queue_automatic_inputs: Vec<bool>,
    abilities: abilities::Abilities,
    operation_store: operation_store::OperationStore,
    // Derived from immutable rules; UI-only and intentionally excluded from state_hash.
    ui_button_validation: ui_view::UiButtonValidationCache,
    rule_trace: Option<trace::RuleTrace>,
    presentation: Option<presentation::PresentationCapture>,
}
