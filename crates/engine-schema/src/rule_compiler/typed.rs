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
mod reserve;
pub use reserve::*;
mod policy;
pub use policy::{
    Ascent, DEFAULT_BRAKE_FLOOR, FlightGuidance, FlightPolicy, LaunchPolicy, ProductPlacement,
    Tracking, VectorTurn,
};
mod invariants;
pub use entity::*;

macro_rules! ids { ($($name:ident),* $(,)?) => {$ (
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub struct $name(pub u32);
)*}; }
ids!(
    ValueExprId,
    ArmorId,
    WarheadId,
    CellFieldId,
    TileEffectId,
    EventId,
    StatusId,
    ConditionId,
    EffectId,
    AbilityId,
    FilterId,
    SearchAreaId,
    UiBindingId,
    CastStepId,
    DataLinkId,
    QueueManagerId,
    UiButtonId,
    LocomotorId,
    UiSlotId,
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
    /// A cell coordinate, valid as the center of an area search.
    TargetCell,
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
    FootprintCenter,
}
impl ActorSelector {
    pub(crate) fn entity_subject(self) -> Result<Self, &'static str> {
        match self {
            Self::Source | Self::Self_ | Self::Target => Ok(self),
            _ => Err("expected an entity selector (Self, Source or Target)"),
        }
    }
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
pub enum SourceLost {
    Keep,
    Detach,
    Transfer,
    FollowTransform,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocomotorMode {
    Ground,
    Flight,
    Ballistic,
    Teleport,
}
pub(crate) const LOCOMOTOR_SPEED_SCALE: i64 = 64;
pub(crate) const MAX_AUTHORED_SPEED: i64 = 100_i64 << 32;

/// Validate a compiled Q32.32 speed against the shared 1/64-cell authoring scale.
pub fn valid_compiled_locomotor_speed(speed: i64) -> bool {
    (1..=MAX_AUTHORED_SPEED / LOCOMOTOR_SPEED_SCALE).contains(&speed)
}
/// Ground contact behavior for vector locomotors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroundContactPolicy {
    LandToGrid,
    HoverClamp,
    /// Lease the supporting cell at rest and release it on a flight order.
    LandWhenIdle,
}
/// Axes used to initialize a vector controller toward its target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitialAim {
    None,
    Full,
    Horizontal,
    Ballistic,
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
    pub turn_rate: VectorTurn,
    pub tracking: Tracking,
    pub preferred_height: i64,
    pub lift_rate: i64,
    /// Axes used for target-directed velocity before adding LaunchVelocity.
    pub initial_aim: InitialAim,
    pub flight_time: u32,
    /// Q32.32 multiplier on the automatic arc duration.
    pub arc_time_scale: i64,
    /// Fraction of estimated target displacement to include in point guidance.
    pub lead_factor: i64,
    /// Q32.32 forward pivot in the source frame, before aim-space FLH.
    pub launch_pivot: i64,
    /// Positive values select cliff contact in terrain levels instead of touching the surface.
    pub terrain_step: u16,
    pub launch: LaunchPolicy,
    /// Q32.32 projectile birth offset in aim-relative forward, left and up axes.
    pub launch_offset: (i64, i64, i64),
    pub launch_velocity: (i64, i64, i64),
    pub homing_delay: u32,
    pub homing_altitude: i64,
    pub scatter: i64,
    pub lifetime: Option<u32>,
    pub ground_contact: GroundContactPolicy,
    pub landing_radius: u8,
    pub flight: FlightPolicy,
}
impl VectorMotionDef {
    pub fn valid_launch_offset(&self, mode: Option<LocomotorMode>) -> bool {
        const LIMIT: i64 = 64_i64 << 32;
        let (forward, left, up) = self.launch_offset;
        (self.launch_offset == (0, 0, 0) && self.launch_pivot == 0 && !self.launch.mirror)
            || (mode == Some(LocomotorMode::Ballistic)
                && [forward, left, up, self.launch_pivot]
                    .into_iter()
                    .all(|v| (-LIMIT..=LIMIT).contains(&v)))
    }

    pub fn valid_ballistic_aim(&self, mode: Option<LocomotorMode>) -> bool {
        let one = 1_i64 << 32;
        if self.terrain_step > 0
            && (!self.blocked_by_terrain || mode != Some(LocomotorMode::Ballistic))
        {
            return false;
        }
        if !(1..=one * 4).contains(&self.arc_time_scale)
            || !(0..=one).contains(&self.lead_factor)
            || (self.lead_factor != 0 && self.tracking.enabled())
        {
            return false;
        }
        if (self.arc_time_scale != one || self.lead_factor != 0)
            && (mode != Some(LocomotorMode::Ballistic)
                || self.initial_aim != InitialAim::Ballistic
                || self.flight_time != 0)
        {
            return false;
        }
        if self.initial_aim != InitialAim::Ballistic {
            self.flight_time == 0
        } else if self.flight_time > 0 {
            self.lifetime.is_none_or(|n| self.flight_time <= n)
        } else {
            mode == Some(LocomotorMode::Ballistic)
                && self.gravity > 0
                && self.lifetime.is_none_or(|n| n >= 2)
        }
    }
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
    PostHeal,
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
    LinkedSurface(ActorSelector, bool),
    NavigationIdle(ActorSelector),
    OnLayer(ActorSelector, AreaLayer),
    OnLand(ActorSelector, LandTypeMask),
    ContentTag(ActorSelector, u16, TagId),
    HasContents(ActorSelector),
    CanEnterContainer(ActorSelector, ActorSelector),
    SameOwner(ActorSelector, ActorSelector),
    SameAlliance(ActorSelector, ActorSelector),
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
pub struct TransformInherit(pub u16, pub Option<CounterId>);
impl TransformInherit {
    pub const NONE: Self = Self(0, None);
    pub const LIFE_RATIO: Self = Self(1, None);
    pub const CONTENTS: Self = Self(2, None);
    pub const TARGET_CELL: Self = Self(4, None);
    pub const MASK: u16 = Self::LIFE_RATIO.0 | Self::CONTENTS.0 | Self::TARGET_CELL.0;
    pub fn contains(self, flag: Self) -> bool {
        self.0 & flag.0 == flag.0
    }
}

/// Largest useful displacement within a map bounded to 512 cells per axis.
pub const MAX_TRANSFORM_OFFSET: i32 = 511;

/// Validate a signed cell offset from compiled or authored rules.
pub fn valid_transform_offset(offset: (i32, i32)) -> bool {
    (-MAX_TRANSFORM_OFFSET..=MAX_TRANSFORM_OFFSET).contains(&offset.0)
        && (-MAX_TRANSFORM_OFFSET..=MAX_TRANSFORM_OFFSET).contains(&offset.1)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EffectOp {
    RevealArea {
        beneficiary: Option<ActorSelector>,
        if_hidden: bool,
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
    VisitLinks(ActorSelector, DataLinkId, EffectId),
    VisitContents(ActorSelector, EffectId),
    VisitOwned(ActorSelector, TagId, EffectId),
    ExploreMap(ActorSelector),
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
    AddField(CellSelector, CellFieldId, ValueInput, u16),
    ApplyTileEffect(CellSelector, TileEffectId),
    AddTileResource(CellSelector, TileResourceId, i64),
    /// Atomically enable or disable an authored surface span.
    SetLinkedSurface(ActorSelector, bool, OccupiedSurfacePolicy),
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
    /// Actor and whether a blocked destination leaves this actor inside.
    ExitContainer(ActorSelector, bool),
    AttachEntity(ActorSelector, ActorSelector),
    DetachEntity(ActorSelector),
    PlaceBlueprint(ActorSelector),
    PlaceBlueprintAt(ActorSelector, DestinationSelector),
    DefeatHouse(ActorSelector),
    VictoryHouse(ActorSelector),
    TransformEntity(ActorSelector, TemplateId, TransformInherit, (i32, i32)),
    RecordOwner(ActorSelector),
    TransferOwner(ActorSelector, ActorSelector),
    TransferToTaggedHouse(ActorSelector, TagId),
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
    Draw(u32, u64),
    OwnedCount(TagId),
    Constant(i64),
    Contributors(ActorSelector),
    FieldLevel(ActorSelector, CellFieldId),
    SiteLevel(ActorSelector, CellFieldId),
    HeightAboveSupport(ActorSelector),
    Hp(ActorSelector),
    MaxHp(ActorSelector),
    Counter(ActorSelector, CounterId),
    Distance(ActorSelector, ActorSelector),
    HealAmount,
    Side(ActorSelector),
    /// Distance from the current area search origin to its selected target.
    AreaDistance,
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AbilityDef {
    pub trigger_mode: Option<TriggerMode>,
    pub start_conditions: Vec<ConditionOp>,
    pub search_area: Option<SearchAreaId>,
    pub select_conditions: Vec<ConditionOp>,
    pub burst: u16,
    pub burst_delay: u32,
    pub target_filter: Option<FilterId>,
    pub cooldown: Cooldown,
    pub effects: Vec<EffectOp>,
    pub charge_time: Option<i64>,
    pub charge_modifier: ModifierKind,
    pub product_placement: ProductPlacement,
    pub payment: Option<AbilityPayment>,
    pub cast_steps: Vec<CastStepId>,
    pub queue_manager: Option<QueueManagerId>,
    pub produce_entity: Option<TemplateId>,
    pub eject_effect: Vec<EffectOp>,
    pub data_links: Vec<DataLinkId>,
}
impl Default for AbilityDef {
    fn default() -> Self {
        Self {
            trigger_mode: None,
            start_conditions: Vec::new(),
            search_area: None,
            select_conditions: Vec::new(),
            burst: 1,
            burst_delay: 0,
            target_filter: None,
            cooldown: Cooldown::None,
            effects: Vec::new(),
            charge_time: None,
            charge_modifier: ModifierKind::RechargeSpeed,
            product_placement: ProductPlacement::Target,
            payment: None,
            cast_steps: Vec::new(),
            queue_manager: None,
            produce_entity: None,
            eject_effect: Vec::new(),
            data_links: Vec::new(),
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FilterDef {
    pub allow_relation: Vec<Relation>,
    pub require_tags: Vec<TagId>,
    pub forbid_tags: Vec<TagId>,
    pub conditions: Vec<ConditionOp>,
}
mod area;
pub use area::{AreaLayer, AreaPriorityDef, AreaShape, AreaSort, SearchAreaDef};
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiBindingDef {
    pub source: Option<SourceOp>,
    pub visual_slot: Option<UiSlotId>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CastStepDef {
    pub approach_adjacent: bool,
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
mod production;
pub use production::{Cooldown, DataLinkDef, QueueManagerDef};
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiButtonDef {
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CornerArc {
    #[default]
    None,
    CellArc,
    /// Q32.32 earliest release after an explicit replacement order.
    Cut(i64),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocomotorDef {
    pub mode: Option<LocomotorMode>,
    pub corner_arc: CornerArc,
    /// Ground corner arc radius in cells (Q32.32).
    pub corner_arc_radius: i64,
    /// Ground motion magnitudes, in Q32.32.
    pub acceleration: i64,
    pub deceleration: i64,
    pub slowdown_distance: i64,
    pub brake_floor: i64,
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
    pub vector_motion: Option<VectorMotionDef>,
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
            corner_arc: CornerArc::None,
            corner_arc_radius: 1_i64 << 31,
            acceleration: 0,
            deceleration: 0,
            slowdown_distance: 0,
            brake_floor: DEFAULT_BRAKE_FLOOR,
            speed: None,
            surfaces: SurfaceMask::GROUND,
            nav_clearance: 1,
            speed_by_land: [1_i64 << 32; 9],
            uphill_speed_factor: 1_i64 << 32,
            downhill_speed_factor: 1_i64 << 32,
            turn_rate: 32768,
            move_while_turning_angle: 0,
            corner_speed_factor: 1_i64 << 32,
            vector_motion: None,
        }
    }
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiSlotDef {}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ArmorDef {
    pub parent: Option<ArmorId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WarheadDef {
    pub verses: Vec<(ArmorId, i64)>,
}

mod fields;
pub use fields::{CellFieldDef, TileEffectDef};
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
    pub growth_batch: Option<entity::ResourceBatch>,
    pub spread_batch: Option<entity::ResourceBatch>,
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
    pub ui_bindings: Vec<UiBindingDef>,
    pub cast_steps: Vec<CastStepDef>,
    pub data_links: Vec<DataLinkDef>,
    pub queue_managers: Vec<QueueManagerDef>,
    pub ui_buttons: Vec<UiButtonDef>,
    pub locomotors: Vec<LocomotorDef>,
    pub ui_slots: Vec<UiSlotDef>,
    pub armors: Vec<ArmorDef>,
    pub warheads: Vec<WarheadDef>,
    pub cell_fields: Vec<CellFieldDef>,
    pub tile_effects: Vec<TileEffectDef>,
    pub value_exprs: Vec<ValueExprDef>,
    pub elevation_model: ElevationModelDef,
    pub pathfinding: PathfindingDef,
    pub surface_spans: Vec<super::SurfaceSpanDef>,
    pub surface_links: Vec<super::SurfaceLinkDef>,
    pub tile_resources: Vec<TileResourceDef>,
}

mod payment;
pub use payment::AbilityPayment;
