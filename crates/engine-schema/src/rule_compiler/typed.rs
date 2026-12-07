// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable, typed rule tables shared by the compiler and simulator.

use super::cell_placement::{CellOccupancy, CellPlacementDef, WeightedChoiceDef};
use super::cell_query::{CellQueryDef, CellSelector};
use super::navigation::OccupiedSurfacePolicy;
use super::pathfinding::PathfindingDef;
use super::terrain::{LandType, LandTypeMask, SurfaceMask};
/// Bound per-candidate collision matching work for one vector controller.
pub const MAX_COLLISION_TAGS: usize = 8;
use crate::{CounterDef, CounterId, Scope, TagId, TemplateId};
mod entity;
pub use entity::{EntityDef, RouteCycleDef, RouteCycleSource};

macro_rules! ids { ($($name:ident),* $(,)?) => {$ (
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub struct $name(pub u32);
)*}; }
ids!(
    ValueExprId,
    ArmorId,
    WarheadId,
    TileEffectId,
    EventId,
    StatusId,
    ConditionId,
    EffectId,
    AbilityId,
    FilterId,
    SearchAreaId,
    WeaponSlotId,
    UiBindingId,
    CastStepId,
    DataLinkId,
    QueueManagerId,
    UiButtonId,
    LocomotorId,
    UiSlotId,
    UiPanelId,
    TileResourceId,
    CellPlacementId,
    WeightedChoiceId,
    CellQueryId,
    SurfaceSpanId
);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActorSelector {
    Self_,
    Target,
    Actor,
    OwnerHouse,
    CasterHouse,
    TargetGroup,
    Child,
    Source,
    OwnerAlliance,
    OwnerSide,
    Global,
    PreviousOwner,
    NewOwner,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DestinationSelector {
    RallyPoint,
    Target,
    TargetCell,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastInput {
    Entity,
    Cell,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Component {
    Transform,
    Vitality,
    Weapons,
    Appearance,
    Collider,
    EcaHost,
    Counters,
    Abilities,
    CommandQueue,
    UiBindings,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Relation {
    Self_,
    Ally,
    Enemy,
    Neutral,
}
/// Independently enabled sources of requests for an ability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerMode(u8);

impl TriggerMode {
    pub const ACTIVE: Self = Self(1);
    pub const AUTO: Self = Self(2);

    pub const fn allows_active(self) -> bool {
        self.0 & Self::ACTIVE.0 != 0
    }

    pub const fn allows_auto(self) -> bool {
        self.0 & Self::AUTO.0 != 0
    }

    pub(crate) const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for TriggerMode {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CostMode {
    Prepay,
    DuringCharge,
    PayOnCast,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueMode {
    SingleThread,
    MultiThreadParallel,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceLost {
    Keep,
    Detach,
    Transfer,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocomotorMode {
    Ground,
    Flight,
    Ballistic,
    Teleport,
}
/// Axes used to initialize a vector controller toward its target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitialAim {
    None,
    Full,
    Horizontal,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VectorMotionDef {
    /// Desired orbit radius in Q32.32 cells; zero does not force circling.
    pub circling_radius: i64,
    pub blocked_by_tags: Vec<TagId>,
    pub blocked_by_terrain: bool,
    pub min_speed: i64,
    pub acceleration: i64,
    pub drag: i64,
    pub gravity: i64,
    pub max_fall_speed: i64,
    pub turn_rate: i64,
    pub homing: bool,
    pub preferred_height: i64,
    pub lift_rate: i64,
    pub ballistic_aim: bool,
    /// Axes used for target-directed velocity before applying the launch offset.
    pub initial_aim: InitialAim,
    pub flight_time: u32,
    pub launch_velocity: (i64, i64, i64),
    pub homing_delay: u32,
    pub homing_altitude: i64,
    pub scatter: i64,
    pub lifetime: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Color {
    Blue,
    Red,
    Green,
    Yellow,
    White,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventOp {
    Spawn,
    ProducedFromFactory,
    ReachTarget,
    Landed,
    LandingBlocked,
    MotionTimeout,
    Contact,
    CellEntered,
    CellContact,
    OwnerChanged,
    Fire,
    StatusExpired(StatusId),
    EnterContainer,
    ExitContainer,
    PreTakeDamage,
    PreArmorDamage,
    PreFatalDamage,
    PostTakeDamage,
    PostDealDamage,
    Death,
    PeriodicTick(i64),
    CustomSignal(EventId),
    CounterChanged(CounterId),
    HouseDefeated,
    HouseTagLost(TagId),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterComparison {
    Greater,
    GreaterOrEqual,
    Less,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[repr(u8)]
pub enum ModifierKind {
    WeaponDamage = 0,
    DamageTaken = 1,
    MoveSpeed = 2,
    AttackSpeed = 3,
    Range = 4,
    BuildSpeed = 5,
    RechargeSpeed = 6,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConditionOp {
    HasStatus(ActorSelector, StatusId),
    HasTag {
        actor: ActorSelector,
        tag: TagId,
        present: bool,
    },
    CompareValue {
        left: ValueInput,
        right: ValueInput,
        comparison: CounterComparison,
    },
    Ref(ConditionId),
    Always,
    EntityAlive(ActorSelector),
    SameOwner(ActorSelector, ActorSelector),
    OwnerHasEntityWithTag(TagId),
    TriggeredTimesGte(ActorSelector, EventId, i64),
    /// Percentage in Q32.32 and caller-defined deterministic salt.
    Chance {
        pct: i64,
        salt: u64,
    },
}
/// Explicit inheritance bits for entity replacement. Unimplemented properties have no bits yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TransformInherit(pub u16);
impl TransformInherit {
    pub const NONE: Self = Self(0);
    pub const LIFE_RATIO: Self = Self(1);
    pub fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EffectOp {
    RevealArea {
        center: CellSelector,
        radius: u16,
        duration_frames: u32,
    },
    ShroudArea {
        center: CellSelector,
        radius: u16,
        relation: Relation,
    },
    /// Adds a world-space vector and a signed radial impulse from origin to actor.
    ApplyImpulse {
        actor: ActorSelector,
        origin: ActorSelector,
        vector: (i64, i64, i64),
        radial: i64,
        locomotor: Option<LocomotorId>,
    },
    SetTag {
        actor: ActorSelector,
        tag: TagId,
        present: bool,
    },
    AddCounter {
        actor: ActorSelector,
        counter: CounterId,
        delta: ValueInput,
    },
    Ref(EffectId),
    SearchArea(ActorSelector, SearchAreaId, EffectId),
    SearchCells(CellSelector, CellQueryId, EffectId),
    SetCounter(ActorSelector, CounterId, ValueInput),
    ResetCounter(ActorSelector, CounterId),
    TransferCounterScaled(
        ActorSelector,
        CounterId,
        ActorSelector,
        CounterId,
        i64,
        Option<i64>,
    ),
    TransferTileCounter(TileResourceId, ActorSelector, CounterId, i64, Option<i64>),
    SetDamage(ValueInput),
    EnqueueAbility(ActorSelector, AbilityId),
    Heal(ActorSelector, ValueInput),
    DealDamage(
        ActorSelector,
        ValueInput,
        Option<WarheadId>,
        Option<ActorSelector>,
    ),
    ApplyTileEffect(CellSelector, TileEffectId),
    AddTileResource(CellSelector, TileResourceId, i64),
    /// Atomically enable or disable an authored surface span.
    SetSurfaceSpan(SurfaceSpanId, bool, OccupiedSurfacePolicy),
    DestroyEntity(ActorSelector),
    PreventDeath,
    MoveTo(ActorSelector, DestinationSelector),
    Relocate(ActorSelector, DestinationSelector),
    SpawnEntity(TemplateId),
    PlaceEntity(CellPlacementId),
    ChooseWeighted(WeightedChoiceId),
    SignalAfter(ActorSelector, EventId, i64),
    SignalAfterIf(ActorSelector, EventId, i64, ConditionId),
    ResetTimer(ActorSelector, EventId, i64),
    CancelTimer(ActorSelector, EventId),
    AddTimerDuration(ActorSelector, EventId, i64),
    SetModifier(ActorSelector, ActorSelector, ModifierKind, i64),
    RemoveModifier(ActorSelector, ActorSelector, ModifierKind),
    ApplyStatus(ActorSelector, StatusId),
    RemoveStatus(ActorSelector, StatusId),
    EnterContainer(ActorSelector, ActorSelector),
    ExitContainer(ActorSelector),
    AttachEntity(ActorSelector, ActorSelector),
    DetachEntity(ActorSelector),
    PlaceBlueprint(ActorSelector),
    PlaceBlueprintAt(ActorSelector, DestinationSelector),
    DefeatHouse(ActorSelector),
    VictoryHouse(ActorSelector),
    TransformEntity(ActorSelector, TemplateId, TransformInherit),
    RecordOwner(ActorSelector),
    TransferOwner(ActorSelector, ActorSelector),
    RestoreOwner(ActorSelector),
}
/// A numeric operand. Direct integers and counters retain their full signed range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueInput {
    Integer(i64),
    Expr(ValueExprId),
    Counter(ActorSelector, CounterId),
}

/// Flat postfix value expression. Fractional constants are signed Q32.32.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueOp {
    Constant(i64),
    Hp(ActorSelector),
    MaxHp(ActorSelector),
    Counter(ActorSelector, CounterId),
    Distance(ActorSelector, ActorSelector),
    Raw,
    Absorbed,
    Final,
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
    Clamp,
    ArmorFactor(ArmorId),
    Floor,
    IfGte,
    Integer(i64),
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ValueExprDef {
    pub ops: Vec<ValueOp>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SourceOp {
    EntityCounter(CounterId),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StatusDef {
    pub override_locomotor: Option<LocomotorId>,
    pub override_priority: i32,
    pub modifiers: Vec<(ModifierKind, i64)>,
    pub duration: Option<u64>,
    pub period: Option<u64>,
    pub pulse: Option<EventId>,
    pub damage_response: Option<EventId>,
    pub disable_validator: Option<ConditionId>,
    pub remove_validator: Option<ConditionId>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventDef {
    pub event: EventOp,
    /// Optional order within a synchronous damage phase.
    pub order: Option<i32>,
    pub conditions: Vec<ConditionOp>,
    pub effects: Vec<EffectOp>,
    pub templates: Vec<TemplateId>,
    pub global: bool,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ConditionDef {
    pub op: Option<ConditionOp>,
    pub all: Vec<ConditionId>,
    pub any: Vec<ConditionId>,
    pub not: Option<ConditionId>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EffectDef {
    pub op: Option<EffectOp>,
    pub sequence: Vec<EffectId>,
    pub set: Vec<EffectId>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbilityCost {
    pub counter: CounterId,
    pub amount: i64,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AbilityDef {
    pub trigger_mode: Option<TriggerMode>,
    pub start_conditions: Vec<ConditionOp>,
    pub target_filter: Option<FilterId>,
    pub cooldown: Option<i64>,
    pub effects: Vec<EffectOp>,
    pub charge_time: Option<i64>,
    pub cost_mode: Option<CostMode>,
    pub cost: Option<AbilityCost>,
    pub cast_steps: Vec<CastStepId>,
    pub queue_manager: Option<QueueManagerId>,
    pub produce_entity: Option<TemplateId>,
    pub eject_effect: Vec<EffectOp>,
    pub data_links: Vec<DataLinkId>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FilterDef {
    pub allow_relation: Vec<Relation>,
    pub require_tags: Vec<TagId>,
    pub forbid_tags: Vec<TagId>,
    pub conditions: Vec<ConditionOp>,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaShape {
    #[default]
    Cylinder,
    Sphere,
    Cone {
        cos_half_angle: i64,
    },
    Line {
        half_width: i64,
    },
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaSort {
    #[default]
    Nearest,
    Farthest,
    LowestHp,
    DeterministicRandom,
    HighestPriority,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaLayer {
    #[default]
    Ground,
    Air,
    Subterranean,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchAreaDef {
    /// Radius in Q32.32 cells.
    pub radius: i64,
    pub shape: AreaShape,
    pub sort_mode: AreaSort,
    pub max_targets: u16,
    pub layer: Option<AreaLayer>,
    pub surface_id: Option<u16>,
    pub index_tag: Option<TagId>,
    pub target_filter: Option<FilterId>,
    pub priority_profile: Option<u32>,
}
impl Default for SearchAreaDef {
    fn default() -> Self {
        Self {
            radius: 0,
            shape: AreaShape::Cylinder,
            sort_mode: AreaSort::Nearest,
            max_targets: 1,
            layer: None,
            surface_id: None,
            index_tag: None,
            target_filter: None,
            priority_profile: None,
        }
    }
}
/// Authored additive weights, evaluated only for priority-ranked searches.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AreaPriorityDef {
    pub templates: Vec<(TemplateId, i32)>,
    pub tags: Vec<(TagId, i32)>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WeaponSlotDef {
    pub search_area: Option<SearchAreaDef>,
    pub ability: Option<AbilityId>,
    pub select_conditions: Vec<ConditionOp>,
    pub target_filter: Option<FilterId>,
    pub burst: u16,
    pub burst_delay: u32,
}
impl Default for WeaponSlotDef {
    fn default() -> Self {
        Self {
            search_area: None,
            ability: None,
            select_conditions: Vec::new(),
            target_filter: None,
            burst: 1,
            burst_delay: 0,
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiBindingDef {
    pub source: Option<SourceOp>,
    pub visual_slot: Option<UiSlotId>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CastStepDef {
    pub input: Option<CastInput>,
    pub capture_area: Option<SearchAreaId>,
    /// Automatic selection area; independent of the area captured afterwards.
    pub auto_search_area: Option<SearchAreaId>,
    /// Defaults to Self when an automatic search area is configured.
    pub auto_search_origin: Option<AutoSearchOrigin>,
    pub target_filter: Option<FilterId>,
    pub effects: Vec<EffectOp>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AutoSearchOrigin {
    Self_,
    Previous,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DataLinkDef {
    pub on_source_lost: Option<SourceLost>,
    pub transfer_filter: Option<FilterId>,
    pub conditions: Vec<ConditionOp>,
    pub apply_to_child: Vec<EffectOp>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QueueManagerDef {
    pub mode: Option<QueueMode>,
    pub scope: Option<Scope>,
    pub concurrency: Option<u16>,
    pub capacity: Option<u16>,
    pub exit_offsets: Vec<(i32, i32)>,
    pub rally_offset: Option<(i32, i32)>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiButtonDef {
    pub panel: Option<UiPanelId>,
    pub sort_weight: Option<i64>,
    pub visible_conditions: Vec<ConditionOp>,
    pub enabled_conditions: Vec<ConditionOp>,
}
/// Number of deterministic, symmetric positions available to a ground entity.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SubCellSlots {
    #[default]
    One,
    Three,
    Five,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocomotorDef {
    pub mode: Option<LocomotorMode>,
    /// Q32.32 cells per frame.
    pub speed: Option<i64>,
    pub surfaces: SurfaceMask,
    /// Minimum static clearance in cells, anchored at the movement cell.
    pub nav_clearance: u8,
    /// Per-material speed multipliers in stable LandType order (Q32.32).
    pub speed_by_land: [i64; 9],
    /// Positive ground speed factors for ascending and descending transitions (Q32.32).
    pub uphill_speed_factor: i64,
    pub downhill_speed_factor: i64,
    /// Ground turn limit in 1/65536 turns per frame; 32768 is immediate.
    pub turn_rate: u16,
    /// Maximum angular error for moving while turning, in 1/65536 turns.
    pub move_while_turning_angle: u16,
    /// Speed factor during an incomplete turn, in Q32.32.
    pub corner_speed_factor: i64,
    pub carry_over_residual: bool,
    pub crush_tags: Vec<TagId>,
    pub crush_filter: Option<FilterId>,
    pub vector_motion: Option<VectorMotionDef>,
    pub sub_cell_slots: SubCellSlots,
}

/// Whether a non-default slope factor retains positive fixed-point speed on
/// every usable nonzero terrain multiplier. Unity preserves existing ground behavior.
pub fn slope_speed_resolves(
    speed: i64,
    speed_by_land: &[i64; 9],
    surfaces: SurfaceMask,
    slope_factor: i64,
) -> bool {
    if speed <= 0 || slope_factor <= 0 {
        return false;
    }
    if slope_factor == 1_i64 << 32 {
        return true;
    }
    speed_by_land
        .iter()
        .enumerate()
        .filter(|(land, factor)| {
            let surface = if *land == LandType::Water as usize {
                SurfaceMask::WATER
            } else {
                SurfaceMask::GROUND
            };
            **factor > 0 && surfaces.contains(surface)
        })
        .all(|(_, factor)| {
            let terrain = (i128::from(speed) * i128::from(*factor)) >> 32;
            (terrain.saturating_mul(i128::from(slope_factor)) >> 32) > 0
        })
}

impl Default for LocomotorDef {
    fn default() -> Self {
        Self {
            mode: None,
            speed: None,
            surfaces: SurfaceMask::GROUND,
            nav_clearance: 1,
            speed_by_land: [1_i64 << 32; 9],
            uphill_speed_factor: 1_i64 << 32,
            downhill_speed_factor: 1_i64 << 32,
            turn_rate: 32768,
            move_while_turning_angle: 0,
            corner_speed_factor: 1_i64 << 32,
            carry_over_residual: true,
            crush_tags: Vec::new(),
            crush_filter: None,
            vector_motion: None,
            sub_cell_slots: SubCellSlots::One,
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiSlotDef {
    pub color: Option<Color>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiPanelDef {}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ArmorDef {
    pub parent: Option<ArmorId>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SplashShape {
    #[default]
    Circle,
    Square,
    Sphere,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WarheadDef {
    pub verses: Vec<(ArmorId, i64)>,
    /// Maximum splash radius in Q32.32 cells; zero is a direct hit.
    pub cell_spread: i64,
    /// Q32.32 multiplier at the radius boundary.
    pub percent_at_max: i64,
    pub splash_shape: SplashShape,
    pub splash_layer: AreaLayer,
    pub splash_surface_id: u16,
}

/// A generic timed effect applied to one map cell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileEffectDef {
    pub duration: i64,
    pub interval: i64,
    pub signal: EventId,
}
/// Multipliers keyed by signed differences of discrete world height levels.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ElevationModelDef {
    pub damage_by_delta: Vec<(i32, i64)>,
    pub range_by_delta: Vec<(i32, i64)>,
}
/// A sparse map resource with deterministic growth and spreading.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileResourceDef {
    pub capacity: i64,
    pub interval: u64,
    pub growth: i64,
    pub spread: i64,
    pub pulse: Option<EventId>,
    pub cells: Vec<(i32, i32, i64)>,
    pub land_types: LandTypeMask,
}
/// A single immutable compilation consumed directly by the simulation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TypedTables {
    pub fog_of_war: super::fog::FogOfWarDef,
    pub cell_queries: Vec<CellQueryDef>,
    pub cell_placements: Vec<CellPlacementDef>,
    pub weighted_choices: Vec<WeightedChoiceDef>,
    pub tag_count: usize,
    pub counters: Vec<CounterDef>,
    pub entities: Vec<EntityDef>,
    pub events: Vec<EventDef>,
    pub statuses: Vec<StatusDef>,
    pub conditions: Vec<ConditionDef>,
    pub effects: Vec<EffectDef>,
    pub abilities: Vec<AbilityDef>,
    pub filters: Vec<FilterDef>,
    pub search_areas: Vec<SearchAreaDef>,
    pub area_priorities: Vec<AreaPriorityDef>,
    pub weapon_slots: Vec<WeaponSlotDef>,
    pub ui_bindings: Vec<UiBindingDef>,
    pub cast_steps: Vec<CastStepDef>,
    pub data_links: Vec<DataLinkDef>,
    pub queue_managers: Vec<QueueManagerDef>,
    pub ui_buttons: Vec<UiButtonDef>,
    pub locomotors: Vec<LocomotorDef>,
    pub ui_slots: Vec<UiSlotDef>,
    pub ui_panels: Vec<UiPanelDef>,
    pub armors: Vec<ArmorDef>,
    pub warheads: Vec<WarheadDef>,
    pub tile_effects: Vec<TileEffectDef>,
    pub value_exprs: Vec<ValueExprDef>,
    pub elevation_model: ElevationModelDef,
    pub pathfinding: PathfindingDef,
    pub surface_spans: Vec<super::SurfaceSpanDef>,
    pub surface_links: Vec<super::SurfaceLinkDef>,
    pub tile_resources: Vec<TileResourceDef>,
}
