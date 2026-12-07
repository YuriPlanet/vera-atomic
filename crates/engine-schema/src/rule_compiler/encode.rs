// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding of typed rule tables.
//!
//! Each table is encoded in the order below, each sequence is prefixed with a
//! little-endian u32 length, and each optional value with a one-byte presence
//! marker. Enum discriminants are explicit and must never be renumbered.
use super::cell_placement::{
    CellOccupancy, CellPlacementDef, CellPlacementOrder, WeightedChoice, WeightedChoiceDef,
};
use super::cell_query::{
    CellBlockFilter, CellOccupancyFilter, CellQueryDef, CellQueryShape, CellResourceFilter,
    CellSelector,
};
use super::terrain::{LandTypeMask, SurfaceMask};
use super::typed::*;
use crate::{CounterDef, CounterId, Scope, TagId, TemplateId};

trait Encode {
    fn encode(&self, out: &mut Vec<u8>);
}
impl Encode for LandTypeMask {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
    }
}
impl Encode for SurfaceMask {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
    }
}
impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode(&self, out: &mut Vec<u8>) {
        for value in self {
            value.encode(out);
        }
    }
}
impl Encode for u8 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.push(*self);
    }
}
impl Encode for TransformInherit {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
    }
}
impl Encode for u16 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl Encode for u32 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl Encode for u64 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl Encode for i32 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl Encode for i64 {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl Encode for bool {
    fn encode(&self, out: &mut Vec<u8>) {
        u8::from(*self).encode(out);
    }
}
impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Some(x) => {
                1u8.encode(out);
                x.encode(out);
            }
            None => 0u8.encode(out),
        }
    }
}
impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        u32::try_from(self.len())
            .expect("rule table length exceeds u32")
            .encode(out);
        for item in self {
            item.encode(out);
        }
    }
}
macro_rules! ids { ($($t:ty),* $(,)?) => { $(impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { self.0.encode(out); } })* }; }
ids!(
    TagId,
    CounterId,
    TemplateId,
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
    ArmorId,
    TileEffectId,
    WarheadId,
    ValueExprId,
    TileResourceId,
    CellPlacementId,
    WeightedChoiceId,
    CellQueryId,
    SurfaceSpanId
);
macro_rules! plain_enum { ($t:ty { $($variant:path => $n:literal),* $(,)? }) => {
    impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { let n: u8 = match self { $($variant => $n,)* }; n.encode(out); } }
}; }
plain_enum!(Scope { Scope::Entity => 0, Scope::House => 1, Scope::Ally => 2, Scope::Global => 3 });
plain_enum!(SubCellSlots { SubCellSlots::One => 1, SubCellSlots::Three => 3, SubCellSlots::Five => 5 });
plain_enum!(Component { Component::Transform => 0, Component::Vitality => 1, Component::Weapons => 4, Component::Appearance => 5, Component::Collider => 6, Component::EcaHost => 7, Component::Counters => 8, Component::Abilities => 9, Component::CommandQueue => 10, Component::UiBindings => 11 });
plain_enum!(Relation { Relation::Self_ => 0, Relation::Ally => 1, Relation::Enemy => 2, Relation::Neutral => 3 });
impl Encode for TriggerMode {
    fn encode(&self, out: &mut Vec<u8>) {
        self.bits().encode(out);
    }
}
plain_enum!(AutoSearchOrigin { AutoSearchOrigin::Self_ => 0, AutoSearchOrigin::Previous => 1 });
plain_enum!(CostMode { CostMode::Prepay => 0, CostMode::DuringCharge => 1, CostMode::PayOnCast => 2 });
plain_enum!(QueueMode { QueueMode::SingleThread => 0, QueueMode::MultiThreadParallel => 1 });
plain_enum!(SourceLost { SourceLost::Keep => 0, SourceLost::Detach => 1, SourceLost::Transfer => 2 });
plain_enum!(LocomotorMode { LocomotorMode::Ground => 0, LocomotorMode::Flight => 3, LocomotorMode::Ballistic => 4, LocomotorMode::Teleport => 5 });
plain_enum!(InitialAim { InitialAim::None => 0, InitialAim::Full => 1, InitialAim::Horizontal => 2 });
plain_enum!(SplashShape { SplashShape::Circle => 0, SplashShape::Square => 1, SplashShape::Sphere => 2 });
plain_enum!(AreaSort { AreaSort::Nearest => 0, AreaSort::Farthest => 1, AreaSort::LowestHp => 2, AreaSort::DeterministicRandom => 3, AreaSort::HighestPriority => 4 });
plain_enum!(AreaLayer { AreaLayer::Ground => 0, AreaLayer::Air => 1, AreaLayer::Subterranean => 2 });
plain_enum!(Color { Color::Blue => 0, Color::Red => 1, Color::Green => 2, Color::Yellow => 3, Color::White => 4 });
plain_enum!(CounterComparison { CounterComparison::Greater => 0, CounterComparison::GreaterOrEqual => 1, CounterComparison::Less => 2 });
impl Encode for ModifierKind {
    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }
}
plain_enum!(DestinationSelector { DestinationSelector::RallyPoint => 0, DestinationSelector::Target => 1, DestinationSelector::TargetCell => 2 });
plain_enum!(CastInput { CastInput::Entity => 0, CastInput::Cell => 1 });
macro_rules! variant { ($out:ident, $n:literal $(, $v:expr)* $(,)?) => {{ ($n as u8).encode($out); $($v.encode($out);)* }}; }
impl Encode for AreaShape {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Cylinder => variant!(out, 0),
            Self::Sphere => variant!(out, 1),
            Self::Cone { cos_half_angle } => variant!(out, 2, cos_half_angle),
            Self::Line { half_width } => variant!(out, 3, half_width),
        }
    }
}
impl Encode for RouteCycleSource {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::TileResources(resources) => variant!(out, 0, resources),
            Self::EntityFilter { filter, signal } => variant!(out, 1, filter, signal),
        }
    }
}
impl Encode for ActorSelector {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Self_ => variant!(out, 0),
            Self::Target => variant!(out, 1),
            Self::Actor => variant!(out, 2),
            Self::OwnerHouse => variant!(out, 3),
            Self::TargetGroup => variant!(out, 4),
            Self::Child => variant!(out, 5),
            Self::Source => variant!(out, 6),
            Self::OwnerAlliance => variant!(out, 8),
            Self::OwnerSide => variant!(out, 9),
            Self::Global => variant!(out, 10),
            Self::CasterHouse => variant!(out, 11),
            Self::PreviousOwner => variant!(out, 12),
            Self::NewOwner => variant!(out, 13),
        }
    }
}
impl Encode for EventOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Spawn => variant!(out, 0),
            Self::ProducedFromFactory => variant!(out, 1),
            Self::ReachTarget => variant!(out, 2),
            Self::Landed => variant!(out, 44),
            Self::LandingBlocked => variant!(out, 45),
            Self::MotionTimeout => variant!(out, 46),
            Self::Contact => variant!(out, 47),
            Self::CellEntered => variant!(out, 43),
            Self::CellContact => variant!(out, 48),
            Self::OwnerChanged => variant!(out, 49),
            Self::Fire => variant!(out, 41),
            Self::StatusExpired(status) => variant!(out, 42, status),
            Self::EnterContainer => variant!(out, 37),
            Self::ExitContainer => variant!(out, 38),
            Self::PreTakeDamage => variant!(out, 4),
            Self::PeriodicTick(n) => variant!(out, 5, n),
            Self::CustomSignal(e) => variant!(out, 6, e),
            Self::CounterChanged(c) => variant!(out, 7, c),
            Self::HouseDefeated => variant!(out, 39),
            Self::HouseTagLost(tag) => variant!(out, 40, tag),
            Self::PreFatalDamage => variant!(out, 32),
            Self::PostTakeDamage => variant!(out, 33),
            Self::PostDealDamage => variant!(out, 36),
            Self::Death => variant!(out, 34),
            Self::PreArmorDamage => variant!(out, 35),
        }
    }
}
impl Encode for ConditionOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::HasStatus(actor, status) => variant!(out, 15, actor, status),
            Self::HasTag {
                actor,
                tag,
                present,
            } => variant!(out, 0, actor, tag, present),
            Self::Ref(id) => variant!(out, 2, id),
            Self::Always => variant!(out, 3),
            Self::EntityAlive(a) => variant!(out, 4, a),
            Self::SameOwner(a, b) => variant!(out, 13, a, b),
            Self::OwnerHasEntityWithTag(t) => variant!(out, 10, t),
            Self::TriggeredTimesGte(a, e, n) => variant!(out, 11, a, e, n),
            Self::CompareValue {
                left,
                right,
                comparison,
            } => variant!(out, 12, left, right, comparison),
            Self::Chance { pct, salt } => variant!(out, 14, pct, salt),
        }
    }
}
impl Encode for EffectOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::ApplyImpulse {
                actor,
                origin,
                vector,
                radial,
                locomotor,
            } => variant!(out, 62, actor, origin, vector, radial, locomotor),
            Self::SetTag {
                actor,
                tag,
                present,
            } => variant!(out, 0, actor, tag, present),
            Self::AddCounter {
                actor,
                counter,
                delta,
            } => variant!(out, 1, actor, counter, delta),
            Self::Ref(x) => variant!(out, 2, x),
            Self::SearchArea(a, area, child) => variant!(out, 30, a, area, child),
            Self::SearchCells(center, query, child) => variant!(out, 65, center, query, child),
            Self::SetCounter(a, c, n) => variant!(out, 4, a, c, n),
            Self::ResetCounter(a, c) => variant!(out, 5, a, c),
            Self::TransferCounterScaled(a, b, c, d, n, limit) => {
                variant!(out, 6, a, b, c, d, n, limit)
            }
            Self::TransferTileCounter(resource, actor, counter, factor, limit) => {
                variant!(out, 61, resource, actor, counter, factor, limit)
            }
            Self::EnqueueAbility(a, b) => variant!(out, 9, a, b),
            Self::DealDamage(a, v, w, source) => variant!(out, 43, a, v, w, source),
            Self::Heal(a, v) => variant!(out, 47, a, v),
            Self::SetSurfaceSpan(span, enabled, policy) => {
                67_u8.encode(out);
                span.encode(out);
                enabled.encode(out);
                match policy {
                    super::OccupiedSurfacePolicy::Reject => 0_u8.encode(out),
                    super::OccupiedSurfacePolicy::Destroy => 1_u8.encode(out),
                }
            }
            Self::DestroyEntity(actor) => variant!(out, 31, actor),
            Self::MoveTo(a, destination) => variant!(out, 18, a, destination),
            Self::Relocate(a, destination) => variant!(out, 48, a, destination),
            Self::SpawnEntity(e) => variant!(out, 21, e),
            Self::PlaceEntity(profile) => variant!(out, 63, profile),
            Self::ChooseWeighted(choice) => variant!(out, 64, choice),
            Self::SignalAfter(a, e, n) => variant!(out, 22, a, e, n),
            Self::SignalAfterIf(a, e, n, c) => variant!(out, 23, a, e, n, c),
            Self::ResetTimer(a, e, n) => variant!(out, 24, a, e, n),
            Self::CancelTimer(a, e) => variant!(out, 25, a, e),
            Self::AddTimerDuration(a, e, n) => variant!(out, 26, a, e, n),
            Self::SetModifier(a, source, kind, factor) => {
                variant!(out, 27, a, source, kind, factor)
            }
            Self::RemoveModifier(a, source, kind) => variant!(out, 28, a, source, kind),
            Self::ApplyTileEffect(a, id) => variant!(out, 29, a, id),
            Self::AddTileResource(cell, resource, amount) => {
                variant!(out, 66, cell, resource, amount)
            }
            Self::PreventDeath => variant!(out, 40),
            Self::ApplyStatus(a, status) => variant!(out, 41, a, status),
            Self::RemoveStatus(a, status) => variant!(out, 42, a, status),
            Self::SetDamage(v) => variant!(out, 44, v),
            Self::EnterContainer(a, b) => variant!(out, 49, a, b),
            Self::ExitContainer(a) => variant!(out, 50, a),
            Self::AttachEntity(a, b) => variant!(out, 51, a, b),
            Self::DetachEntity(a) => variant!(out, 52, a),
            Self::PlaceBlueprint(a) => variant!(out, 53, a),
            Self::PlaceBlueprintAt(a, destination) => variant!(out, 58, a, destination),
            Self::DefeatHouse(a) => variant!(out, 59, a),
            Self::VictoryHouse(a) => variant!(out, 60, a),
            Self::TransformEntity(a, template, inherit) => variant!(out, 54, a, template, inherit),
            Self::RecordOwner(a) => variant!(out, 55, a),
            Self::TransferOwner(a, b) => variant!(out, 56, a, b),
            Self::RestoreOwner(a) => variant!(out, 57, a),
        }
    }
}
impl Encode for ValueInput {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Integer(value) => variant!(out, 0, value),
            Self::Expr(id) => variant!(out, 1, id),
            Self::Counter(actor, counter) => variant!(out, 2, actor, counter),
        }
    }
}
impl Encode for ValueOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Constant(v) => variant!(out, 0, v),
            Self::Hp(a) => variant!(out, 1, a),
            Self::MaxHp(a) => variant!(out, 2, a),
            Self::Counter(a, c) => variant!(out, 3, a, c),
            Self::Distance(a, b) => variant!(out, 4, a, b),
            Self::Raw => variant!(out, 5),
            Self::Absorbed => variant!(out, 6),
            Self::Final => variant!(out, 7),
            Self::Add => variant!(out, 8),
            Self::Sub => variant!(out, 9),
            Self::Mul => variant!(out, 10),
            Self::Div => variant!(out, 11),
            Self::Min => variant!(out, 12),
            Self::Max => variant!(out, 13),
            Self::Clamp => variant!(out, 14),
            Self::ArmorFactor(armor) => variant!(out, 15, armor),
            Self::Floor => variant!(out, 16),
            Self::IfGte => variant!(out, 17),
            Self::Integer(value) => variant!(out, 18, value),
        }
    }
}
impl Encode for SourceOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::EntityCounter(x) => variant!(out, 0, x),
        }
    }
}
macro_rules! record { ($t:ty { $($field:ident),* $(,)? }) => { impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { $(self.$field.encode(out);)* } } }; }
record!(CounterDef {
    scope,
    min,
    max,
    initial
});
impl Encode for EntityDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.occupancy.encode(out);
        self.route_cycle.encode(out);
        self.components.encode(out);
        self.tags.encode(out);
        self.max_hp.encode(out);
        self.locomotor.encode(out);
        self.weapon_slots.encode(out);
        self.events.encode(out);
        self.counters.encode(out);
        self.abilities.encode(out);
        self.ui_bindings.encode(out);
        self.alpha.encode(out);
        self.armor.encode(out);
        self.statuses.encode(out);
        self.container_capacity.encode(out);
        match self.attachment_offset {
            Some((x, y, z)) => {
                1u8.encode(out);
                x.encode(out);
                y.encode(out);
                z.encode(out);
            }
            None => 0u8.encode(out),
        }
        u32::try_from(self.footprint.len())
            .expect("footprint length exceeds u32")
            .encode(out);
        for &(x, y) in &self.footprint {
            x.encode(out);
            y.encode(out);
        }
        self.blueprint.encode(out);
        self.visibility_hidden_tag.encode(out);
        self.visibility_detector_tag.encode(out);
        self.visibility_detector_area.encode(out);
        self.collision_height.encode(out);
        self.sub_cell_slots.encode(out);
    }
}
record!(RouteCycleDef {
    source,
    counters,
    depot_filter,
    signal,
    period,
    auto_start
});
record!(StatusDef {
    override_locomotor,
    override_priority,
    modifiers,
    duration,
    period,
    pulse,
    damage_response,
    disable_validator,
    remove_validator
});
impl Encode for (ModifierKind, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
record!(EventDef {
    event,
    order,
    conditions,
    effects,
    templates,
    global
});
record!(ConditionDef { op, all, any, not });
record!(EffectDef { op, sequence, set });
record!(AbilityCost { counter, amount });
record!(AbilityDef {
    trigger_mode,
    start_conditions,
    target_filter,
    cooldown,
    effects,
    charge_time,
    cost_mode,
    cost,
    cast_steps,
    queue_manager,
    produce_entity,
    eject_effect,
    data_links
});
record!(FilterDef {
    allow_relation,
    require_tags,
    forbid_tags,
    conditions
});
record!(SearchAreaDef {
    radius,
    shape,
    sort_mode,
    max_targets,
    layer,
    surface_id,
    index_tag,
    target_filter,
    priority_profile
});
impl Encode for AreaPriorityDef {
    fn encode(&self, out: &mut Vec<u8>) {
        u32::try_from(self.templates.len())
            .expect("priority templates exceed u32")
            .encode(out);
        for (id, weight) in &self.templates {
            id.encode(out);
            weight.encode(out);
        }
        u32::try_from(self.tags.len())
            .expect("priority tags exceed u32")
            .encode(out);
        for (id, weight) in &self.tags {
            id.encode(out);
            weight.encode(out);
        }
    }
}
record!(WeaponSlotDef {
    search_area,
    ability,
    select_conditions,
    target_filter,
    burst,
    burst_delay
});
record!(UiBindingDef {
    source,
    visual_slot
});
record!(CastStepDef {
    input,
    capture_area,
    auto_search_area,
    auto_search_origin,
    target_filter,
    effects
});
record!(DataLinkDef {
    on_source_lost,
    transfer_filter,
    conditions,
    apply_to_child
});
impl Encode for (i32, i32) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
record!(QueueManagerDef {
    mode,
    scope,
    concurrency,
    capacity,
    exit_offsets,
    rally_offset
});
record!(UiButtonDef {
    panel,
    sort_weight,
    visible_conditions,
    enabled_conditions
});
record!(VectorMotionDef {
    circling_radius,
    blocked_by_tags,
    blocked_by_terrain,
    min_speed,
    acceleration,
    drag,
    gravity,
    max_fall_speed,
    turn_rate,
    homing,
    preferred_height,
    lift_rate,
    ballistic_aim,
    initial_aim,
    flight_time,
    launch_velocity,
    homing_delay,
    homing_altitude,
    scatter,
    lifetime
});
record!(LocomotorDef {
    mode,
    speed,
    surfaces,
    nav_clearance,
    speed_by_land,
    uphill_speed_factor,
    downhill_speed_factor,
    turn_rate,
    move_while_turning_angle,
    corner_speed_factor,
    carry_over_residual,
    crush_tags,
    crush_filter,
    vector_motion,
    sub_cell_slots
});
record!(UiSlotDef { color });
record!(ArmorDef { parent });
record!(WarheadDef {
    verses,
    cell_spread,
    percent_at_max,
    splash_shape,
    splash_layer,
    splash_surface_id
});
impl Encode for (ArmorId, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
impl Encode for UiPanelDef {
    fn encode(&self, _out: &mut Vec<u8>) {}
}

record!(TileEffectDef {
    duration,
    interval,
    signal
});
record!(ValueExprDef { ops });
impl Encode for (i32, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
    }
}
impl Encode for (i32, i32, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
        self.2.encode(out);
    }
}
impl Encode for (i64, i64, i64) {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
        self.1.encode(out);
        self.2.encode(out);
    }
}
record!(ElevationModelDef {
    damage_by_delta,
    range_by_delta
});
impl Encode for super::SurfacePoint {
    fn encode(&self, out: &mut Vec<u8>) {
        self.x.encode(out);
        self.y.encode(out);
        self.surface_id.encode(out);
    }
}
impl Encode for super::SurfaceSpanDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.surface_id.encode(out);
        self.from.0.encode(out);
        self.from.1.encode(out);
        self.to.0.encode(out);
        self.to.1.encode(out);
        out.extend_from_slice(&self.height.to_le_bytes());
        (self.land_type as u8).encode(out);
    }
}
record!(super::SurfaceLinkDef {
    from,
    to,
    entry_mask
});
plain_enum!(super::BlockedGoal { super::BlockedGoal::Adjacent => 0, super::BlockedGoal::Fail => 1 });
plain_enum!(super::UnreachableGoal { super::UnreachableGoal::Stop => 0, super::UnreachableGoal::Project => 1 });
plain_enum!(super::CornerMode { super::CornerMode::Loose => 0, super::CornerMode::TerrainOnly => 1, super::CornerMode::Strict => 2 });
record!(super::PathfindingDef {
    orthogonal_step_cost,
    diagonal_step_cost,
    target_cell_cost,
    blocked_goal,
    unreachable_goal,
    corner_mode,
    path_delay,
    enemy_occupied_cost,
    moving_ally_cost,
    jammed_ally_cost,
    route_around_ally_cost,
    crushable_cost,
    idle_ally_cost,
    blocked_neighbor_penalty,
    jam_lookahead_hops,
    replan_urgency_steps
});
record!(TileResourceDef {
    capacity,
    interval,
    growth,
    spread,
    pulse,
    cells,
    land_types
});

plain_enum!(CellOccupancy { CellOccupancy::Exclusive => 0, CellOccupancy::NonExclusive => 1 });
plain_enum!(CellPlacementOrder { CellPlacementOrder::RowMajor => 0, CellPlacementOrder::DeterministicRandom => 1 });
record!(CellPlacementDef {
    template,
    house,
    land_types,
    count_tag,
    max_existing,
    max_candidates,
    seed,
    order
});
record!(WeightedChoice { weight, effect });
record!(WeightedChoiceDef { seed, choices });
plain_enum!(CellQueryShape { CellQueryShape::Square => 0, CellQueryShape::Circle => 1 });
plain_enum!(CellBlockFilter { CellBlockFilter::Any => 0, CellBlockFilter::Yes => 1, CellBlockFilter::No => 2 });
plain_enum!(CellOccupancyFilter { CellOccupancyFilter::Any => 0, CellOccupancyFilter::Empty => 1, CellOccupancyFilter::Occupied => 2 });
impl Encode for CellSelector {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Actor(actor) => actor.encode(out),
            Self::TargetCell => 255u8.encode(out),
        }
    }
}
impl Encode for CellResourceFilter {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Any => variant!(out, 0),
            Self::Empty => variant!(out, 1),
            Self::Absent(id) => variant!(out, 2, id),
            Self::Present(id) => variant!(out, 3, id),
        }
    }
}
record!(CellQueryDef {
    radius,
    shape,
    include_center,
    land_types,
    blocked,
    occupancy,
    resource_filter,
    max_candidates,
    max_targets,
    order,
    seed
});

pub(super) fn encode(tables: &TypedTables) -> Vec<u8> {
    let mut out = vec![0x56, 0x41, 0, 34];
    u32::try_from(tables.tag_count)
        .expect("tag count exceeds u32")
        .encode(&mut out);
    tables.counters.encode(&mut out);
    tables.entities.encode(&mut out);
    tables.events.encode(&mut out);
    tables.conditions.encode(&mut out);
    tables.effects.encode(&mut out);
    tables.abilities.encode(&mut out);
    tables.filters.encode(&mut out);
    tables.search_areas.encode(&mut out);
    tables.area_priorities.encode(&mut out);
    tables.weapon_slots.encode(&mut out);
    tables.ui_bindings.encode(&mut out);
    tables.cast_steps.encode(&mut out);
    tables.data_links.encode(&mut out);
    tables.queue_managers.encode(&mut out);
    tables.ui_buttons.encode(&mut out);
    tables.locomotors.encode(&mut out);
    tables.ui_slots.encode(&mut out);
    tables.ui_panels.encode(&mut out);
    tables.armors.encode(&mut out);
    tables.warheads.encode(&mut out);
    tables.tile_effects.encode(&mut out);
    tables.value_exprs.encode(&mut out);
    tables.statuses.encode(&mut out);
    tables.elevation_model.encode(&mut out);
    tables.tile_resources.encode(&mut out);
    tables.cell_placements.encode(&mut out);
    tables.weighted_choices.encode(&mut out);
    tables.cell_queries.encode(&mut out);
    tables.pathfinding.encode(&mut out);
    tables.surface_spans.encode(&mut out);
    tables.surface_links.encode(&mut out);
    out
}

#[cfg(test)]
mod tests;
