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
mod authority;
mod effect_links;
mod entity;
mod flight;
mod reserve;
pub use reserve::*;
mod policy;
pub use policy::{
    Ascent, DEFAULT_BRAKE_FLOOR, Descent, Drift, FlightGuidance, FlightPolicy, LaunchPolicy,
    ProductPlacement, Tracking,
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

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ActorSelector {
    Self_,
    Target,
    /// A cell coordinate, valid as the center of an area search.
    TargetCell,
    PreviousCell,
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelocationMode {
    Atomic,
    Available,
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
/// The authority that owns a cast. A shared queue alone never grants an ability.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AbilitySubject {
    #[default]
    Entity,
    House,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Activation {
    /// Release only the ability ID on first committed effect of a player request.
    pub public_activation: bool,
    pub sustain: Option<SustainDef>,
    pub dispatch: Option<Dispatch>,
    pub subject: AbilitySubject,
    pub grant_tag: Option<TagId>,
    pub triggers: Option<TriggerMode>,
}

/// Arbitration of an explicit selection. No implicit broadcasts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dispatch {
    All,
    Nearest,
    LeastBusy,
}

/// Independently enabled sources of requests for an ability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TriggerMode(u8);

impl TriggerMode {
    pub const ACTIVE: Self = Self(1);
    pub const AUTO: Self = Self(2);
    pub const VACANCY: Self = Self(4);
    pub const fn dependency_driven(self) -> bool {
        self.allows_auto() || self.0 == Self::VACANCY.0
    }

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
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CostScope {
    #[default]
    Shot,
    Operation,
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
pub(crate) const MAX_SPEED_PER_TICK: i64 = 25_i64 << 28;
/// Maximum authored angular turn speed: 1/2 revolution per tick (Q32.32 turns/tick).
pub(crate) const MAX_TURN_SPEED: i64 = 1_i64 << 31;

/// Validate a compiled Q32.32 speed in cells per tick.
pub fn valid_speed_per_tick(speed: i64) -> bool {
    (1..=MAX_SPEED_PER_TICK).contains(&speed)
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
    /// Minimum propelled speed in Q32.32 cells per tick.
    pub min_speed_per_tick: i64,
    /// Propulsion thrust in Q32.32 cells per tick squared.
    pub thrust: i64,
    pub drag: i64,
    pub gravity: i64,
    pub max_fall_speed: i64,
    /// Q32.32 steering gain per tick when `LocomotorDef::turn_speed` is zero.
    pub steering_gain: i64,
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
    pub lifetime_max: Option<u16>,
    pub drift: Option<Drift>,
    pub bounce_count: u8,
    pub bounce_restitution: i64,
    pub bounce_loss: i64,
    pub bounce_min_speed: i64,
    pub ground_contact: GroundContactPolicy,
    pub landing_radius: u8,
    pub flight: FlightPolicy,
}
impl VectorMotionDef {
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
        let bounce_ok = self.bounce_count <= 16
            && (0..=one).contains(&self.bounce_restitution)
            && self.bounce_loss >= 0
            && self.bounce_min_speed >= 0
            && if self.bounce_count == 0 {
                self.bounce_restitution == one
                    && self.bounce_loss == 0
                    && self.bounce_min_speed == 0
            } else {
                mode == Some(LocomotorMode::Ballistic)
            };
        bounce_ok
            && if self.initial_aim != InitialAim::Ballistic {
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
    Watch(super::WatchDef),
    Receipt(EventId, super::ReceiptStage),
    Sustain(AbilityId),
    Spawn,
    ProducedFromFactory,
    ReachTarget,
    Landed,
    LandingBlocked,
    MotionTimeout,
    OrderAccepted,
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
    HouseTagChanged(TagId, super::HouseTagEdge),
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
    TransformFits(ActorSelector, TemplateId, bool),
    OnLayer(ActorSelector, AreaLayer),
    InPassRange(ActorSelector, u16),
    /// Tests the match clock without starting a timer on the subject.
    FramePhase {
        period: u32,
        offset: u32,
    },
    OwnerBound(ActorSelector),
    OwnerLinksGte(ActorSelector, u16),
    HitBy(WarheadId),
    OnLand(ActorSelector, LandTypeMask),
    ContentTag(ActorSelector, u16, TagId),
    HasContents(ActorSelector),
    HasAttachments(ActorSelector),
    Contains(ActorSelector, ActorSelector),
    CanEnterContainer(ActorSelector, ActorSelector),
    WeaponEngaged(ActorSelector),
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
    pub const IN_PLACE: Self = Self(8, None);
    pub const MASK: u16 =
        Self::LIFE_RATIO.0 | Self::CONTENTS.0 | Self::TARGET_CELL.0 | Self::IN_PLACE.0;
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
    VisitAttachmentHost(ActorSelector, EffectId),
    VisitAttachments(ActorSelector, EffectId),
    VisitOwned(ActorSelector, TagId, EffectId),
    ExploreMap(ActorSelector, bool),
    /// Persistent full-map visibility source controlled by an entity toggle.
    SetMapSight(ActorSelector, bool),
    /// Persistent area shroud source that suppresses map visibility for enemies.
    SetMapShroud(ActorSelector, u16, bool),
    SearchArea(ActorSelector, SearchAreaId, EffectId),
    /// Candidate area, fallback hit area, random cell radius, child.
    Distribute(ActorSelector, SearchAreaId, SearchAreaId, u8, EffectId),
    SearchCells(CellSelector, CellQueryId, EffectId),
    SetCounter(ActorSelector, CounterId, ValueInput),
    ResetCounter(ActorSelector, CounterId),
    TransferCounterScaled(
        ActorSelector,
        CounterId,
        ActorSelector,
        CounterId,
        i64,
        TransferTerms,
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
    Relocate(ActorSelector, DestinationSelector, RelocationMode),
    SpawnEntity(TemplateId),
    ReleaseAirborne(ActorSelector, LocomotorId, i64),
    EmitAt(ActorSelector, TemplateId, u8, u8, u8, Option<ActorSelector>),
    SendFlight(TemplateId, Option<TemplateId>, u16, u8),
    PlaceEntity(CellPlacementId),
    ReconcileSpan(CellPlacementId),
    ChooseWeighted(WeightedChoiceId),
    SignalAfter(ActorSelector, EventId, i64),
    SignalAfterIf(ActorSelector, EventId, i64, ConditionId),
    ResetTimer(ActorSelector, EventId, i64),
    SetTimerPaused(ActorSelector, EventId, bool),
    CancelTimer(ActorSelector, EventId),
    AddTimerDuration(ActorSelector, EventId, i64),
    SetModifier(ActorSelector, ActorSelector, ModifierKind, ModifierFactor),
    RemoveModifier(ActorSelector, ActorSelector, ModifierKind),
    ApplyStatus(ActorSelector, StatusId),
    RemoveStatus(ActorSelector, StatusId),
    EnterContainer(ActorSelector, ActorSelector),
    /// Actor and whether a blocked destination leaves this actor inside.
    ExitContainer(ActorSelector, bool),
    AttachEntity(ActorSelector, ActorSelector),
    SetAppearance(ActorSelector, AppearanceSource),
    LinkEntities(ActorSelector, ActorSelector, DataLinkId),
    DetachEntity(ActorSelector, bool),
    PlaceBlueprint(ActorSelector),
    PlaceBlueprintAt(ActorSelector, DestinationSelector),
    DefeatHouse(ActorSelector),
    VictoryHouse(ActorSelector),
    TransformEntity(ActorSelector, TemplateId, TransformInherit, (i32, i32)),
    RecordOwner(ActorSelector),
    BindOwner(ActorSelector, ActorSelector, u16, bool),
    ClaimOwner(ActorSelector, ActorSelector),
    ReleaseOwners(ActorSelector),
    TransferOwner(ActorSelector, ActorSelector),
    TransferToTaggedHouse(ActorSelector, TagId),
    RestoreOwner(ActorSelector),
}
mod transfer;
pub use transfer::TransferTerms;
/// A Q32.32 multiplier, resolved once from the event pre-state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModifierFactor {
    Fixed(i64),
    Expr(ValueExprId),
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
    AllianceCount(TagId),
    ActiveCount(HouseGroup),
    Constant(i64),
    Contributors(ActorSelector),
    ContentsCount(ActorSelector),
    FieldLevel(ActorSelector, CellFieldId),
    SiteLevel(ActorSelector, CellFieldId),
    HeightAboveSupport(ActorSelector),
    Hp(ActorSelector),
    MaxHp(ActorSelector),
    Counter(ActorSelector, CounterId),
    Distance(ActorSelector, ActorSelector),
    HealAmount,
    TagDelta,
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
    PowInt,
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

mod source;
pub use source::{SourceOp, UiBindingDef};
mod status;
pub use status::{AutoTargets, StatusDef, StatusPolicy};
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
    pub activation: Activation,
    pub start_conditions: Vec<ConditionOp>,
    pub abandon_when: Option<ConditionOp>,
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
    pub cost_scope: CostScope,
    pub payment: PaymentPlan,
    pub cast_steps: Vec<CastStepId>,
    pub queue_manager: Option<QueueManagerId>,
    pub produce_entity: Option<TemplateId>,
    pub eject_effect: Vec<EffectOp>,
    pub data_links: Vec<DataLinkId>,
}
impl Default for AbilityDef {
    fn default() -> Self {
        Self {
            activation: Activation::default(),
            start_conditions: Vec::new(),
            abandon_when: None,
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
            cost_scope: CostScope::Shot,
            payment: PaymentPlan::Free,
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
mod sustain;
pub use sustain::SustainDef;
mod area;
pub use area::{
    AreaLayer, AreaPriorityDef, AreaSample, AreaShape, AreaSort, AreaSurfaceSource, SearchAreaDef,
};
mod step;
pub use step::{CapturePlan, CastStepDef, StepAdmission};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AutoSearchOrigin {
    Self_,
    Previous,
}
mod production;
pub use production::{Cooldown, DataLinkDef, LinkOrders, QueueManagerDef};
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

mod movement;
pub use movement::*;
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
pub use super::diplomacy::{DiplomacyDef, HouseGroup};

/// A single immutable compilation consumed directly by the simulation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TypedTables {
    pub fog_of_war: super::fog::FogOfWarDef,
    pub diplomacy: Option<DiplomacyDef>,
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
pub(crate) use payment::MAX_COSTS;
pub use payment::{AbilityPayment, PaymentPlan};
