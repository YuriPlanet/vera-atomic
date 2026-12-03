// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding of typed rule tables.
//!
//! Each table is encoded in the order below, each sequence is prefixed with a
//! little-endian u32 length, and each optional value with a one-byte presence
//! marker. Enum discriminants are explicit and must never be renumbered.
use super::typed::*;
use crate::{CounterDef, CounterId, Scope, TagId, TemplateId};

trait Encode {
    fn encode(&self, out: &mut Vec<u8>);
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
    TileResourceId
);
macro_rules! plain_enum { ($t:ty { $($variant:path => $n:literal),* $(,)? }) => {
    impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { let n: u8 = match self { $($variant => $n,)* }; n.encode(out); } }
}; }
plain_enum!(Scope { Scope::Entity => 0, Scope::House => 1, Scope::Ally => 2, Scope::Global => 3 });
plain_enum!(Component { Component::Transform => 0, Component::Vitality => 1, Component::Weapons => 4, Component::Appearance => 5, Component::Collider => 6, Component::EcaHost => 7, Component::Counters => 8, Component::Abilities => 9, Component::CommandQueue => 10, Component::UiBindings => 11 });
plain_enum!(Relation { Relation::Self_ => 0, Relation::Ally => 1, Relation::Enemy => 2, Relation::Neutral => 3 });
plain_enum!(TriggerMode { TriggerMode::Active => 0, TriggerMode::Auto => 1 });
plain_enum!(CostMode { CostMode::Prepay => 0, CostMode::DuringCharge => 1, CostMode::PayOnCast => 2 });
plain_enum!(QueueMode { QueueMode::SingleThread => 0, QueueMode::MultiThreadParallel => 1 });
plain_enum!(SourceLost { SourceLost::Keep => 0, SourceLost::Detach => 1, SourceLost::Transfer => 2 });
plain_enum!(LocomotorMode { LocomotorMode::GroundTrack => 0, LocomotorMode::GroundWheel => 1, LocomotorMode::Infantry => 2, LocomotorMode::Flight => 3, LocomotorMode::Ballistic => 4 });
plain_enum!(Trajectory { Trajectory::Linear => 0, Trajectory::Arc => 1, Trajectory::Guided => 2, Trajectory::Vertical => 3, Trajectory::Raise => 4 });
plain_enum!(SplashShape { SplashShape::Circle => 0, SplashShape::Square => 1 });
plain_enum!(AreaShape { AreaShape::Cylinder => 0, AreaShape::Sphere => 1 });
plain_enum!(AreaSort { AreaSort::Nearest => 0, AreaSort::Farthest => 1, AreaSort::LowestHp => 2, AreaSort::DeterministicRandom => 3 });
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
        }
    }
}
impl Encode for EventOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Spawn => variant!(out, 0),
            Self::ProducedFromFactory => variant!(out, 1),
            Self::ReachTarget => variant!(out, 2),
            Self::CellEntered => variant!(out, 43),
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
            Self::DestroyEntity(actor) => variant!(out, 31, actor),
            Self::MoveTo(a, destination) => variant!(out, 18, a, destination),
            Self::Relocate(a, destination) => variant!(out, 48, a, destination),
            Self::SpawnEntity(e) => variant!(out, 21, e),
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
    }
}
record!(RouteCycleDef {
    resources,
    counters,
    depot_filter,
    signal,
    period,
    auto_start
});
record!(StatusDef {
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
    target_filter
});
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
    target_filter,
    effects
});
record!(DataLinkDef {
    on_source_lost,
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
record!(ProjectileFlightDef {
    trajectory,
    height,
    flight_time,
    scatter,
    turn_rate,
    lifetime
});
record!(LocomotorDef {
    mode,
    speed,
    projectile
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
record!(ElevationModelDef {
    damage_by_delta,
    range_by_delta
});
record!(TileResourceDef {
    capacity,
    interval,
    growth,
    spread,
    pulse,
    cells
});

pub(super) fn encode(tables: &TypedTables) -> Vec<u8> {
    let mut out = vec![0x56, 0x41, 0, 23];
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m4b_operations_use_explicit_codes_and_numeric_operands() {
        let mut bytes = Vec::new();
        EventOp::Fire.encode(&mut bytes);
        EventOp::StatusExpired(StatusId(258)).encode(&mut bytes);
        EventOp::CellEntered.encode(&mut bytes);
        assert_eq!(bytes, [41, 42, 2, 1, 0, 0, 43]);
        bytes.clear();
        ConditionOp::Chance {
            pct: 50_i64 << 32,
            salt: 7,
        }
        .encode(&mut bytes);
        let mut expected = vec![14];
        expected.extend_from_slice(&(50_i64 << 32).to_le_bytes());
        expected.extend_from_slice(&7_u64.to_le_bytes());
        assert_eq!(bytes, expected);
        bytes.clear();
        EffectOp::TransferTileCounter(
            TileResourceId(2),
            ActorSelector::Self_,
            CounterId(3),
            4,
            Some(5),
        )
        .encode(&mut bytes);
        let mut expected = vec![61];
        expected.extend_from_slice(&2_u32.to_le_bytes());
        expected.push(0);
        expected.extend_from_slice(&3_u32.to_le_bytes());
        expected.extend_from_slice(&4_i64.to_le_bytes());
        expected.push(1);
        expected.extend_from_slice(&5_i64.to_le_bytes());
        assert_eq!(bytes, expected);
    }

    #[test]
    fn production_records_have_stable_encodings() {
        let mut bytes = Vec::new();
        AbilityCost {
            counter: CounterId(258),
            amount: 100,
        }
        .encode(&mut bytes);
        assert_eq!(bytes, [2, 1, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0]);
        bytes.clear();
        AbilityDef {
            cost_mode: Some(CostMode::Prepay),
            cost: Some(AbilityCost {
                counter: CounterId(258),
                amount: 100,
            }),
            ..AbilityDef::default()
        }
        .encode(&mut bytes);
        let mut expected = vec![0; 7]; // trigger, empty start conditions, filter, cooldown
        expected.extend_from_slice(&[0; 4]); // effects
        expected.extend_from_slice(&[0, 1, 0, 1]); // charge and cost presence
        expected.extend_from_slice(&[2, 1, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0]);
        expected.extend_from_slice(&[0; 4]); // cast steps
        expected.extend_from_slice(&[0, 0]); // queue and entity
        expected.extend_from_slice(&[0; 4]); // eject effects
        expected.extend_from_slice(&[0; 4]); // data links
        assert_eq!(bytes, expected);
        bytes.clear();
        QueueManagerDef {
            mode: Some(QueueMode::SingleThread),
            scope: None,
            concurrency: None,
            capacity: Some(256),
            exit_offsets: vec![(1, -2), (-64, 64)],
            rally_offset: None,
        }
        .encode(&mut bytes);
        assert_eq!(
            bytes,
            [
                1, 0, 0, 0, 1, 0, 1, 2, 0, 0, 0, 1, 0, 0, 0, 254, 255, 255, 255, 192, 255, 255,
                255, 64, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn same_owner_and_limited_transfer_have_explicit_layouts() {
        let mut bytes = Vec::new();
        ConditionOp::SameOwner(ActorSelector::Self_, ActorSelector::Target).encode(&mut bytes);
        assert_eq!(bytes, [13, 0, 1]);
        bytes.clear();
        AbilityDef {
            trigger_mode: Some(TriggerMode::Active),
            start_conditions: vec![ConditionOp::SameOwner(
                ActorSelector::Self_,
                ActorSelector::Target,
            )],
            ..AbilityDef::default()
        }
        .encode(&mut bytes);
        assert_eq!(&bytes[..9], &[1, 0, 1, 0, 0, 0, 13, 0, 1]);
        bytes.clear();
        EffectOp::TransferCounterScaled(
            ActorSelector::Self_,
            CounterId(258),
            ActorSelector::OwnerHouse,
            CounterId(3),
            25,
            Some(2),
        )
        .encode(&mut bytes);
        assert_eq!(
            bytes,
            [
                6, 0, 2, 1, 0, 0, 3, 3, 0, 0, 0, 25, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 0, 0
            ]
        );
        bytes.clear();
        EffectOp::TransferCounterScaled(
            ActorSelector::Self_,
            CounterId(0),
            ActorSelector::Target,
            CounterId(1),
            1,
            None,
        )
        .encode(&mut bytes);
        assert_eq!(
            bytes,
            [6, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn cast_inputs_and_relocation_have_stable_layouts() {
        let mut bytes = Vec::new();
        EffectOp::Relocate(ActorSelector::TargetGroup, DestinationSelector::TargetCell)
            .encode(&mut bytes);
        assert_eq!(bytes, [48, 4, 2]);
        bytes.clear();
        EffectOp::PlaceBlueprintAt(ActorSelector::Self_, DestinationSelector::TargetCell)
            .encode(&mut bytes);
        assert_eq!(bytes, [58, 0, 2]);
        bytes.clear();
        CastStepDef {
            input: Some(CastInput::Cell),
            capture_area: Some(SearchAreaId(258)),
            ..CastStepDef::default()
        }
        .encode(&mut bytes);
        assert_eq!(bytes, [1, 1, 1, 2, 1, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn topology_operations_have_explicit_encodings() {
        let mut bytes = Vec::new();
        EventOp::EnterContainer.encode(&mut bytes);
        EventOp::ExitContainer.encode(&mut bytes);
        EffectOp::EnterContainer(ActorSelector::Self_, ActorSelector::Target).encode(&mut bytes);
        EffectOp::ExitContainer(ActorSelector::Self_).encode(&mut bytes);
        EffectOp::AttachEntity(ActorSelector::Child, ActorSelector::Source).encode(&mut bytes);
        EffectOp::DetachEntity(ActorSelector::Child).encode(&mut bytes);
        EffectOp::PlaceBlueprint(ActorSelector::Self_).encode(&mut bytes);
        EffectOp::TransformEntity(
            ActorSelector::Self_,
            TemplateId(258),
            TransformInherit::LIFE_RATIO,
        )
        .encode(&mut bytes);
        EffectOp::RecordOwner(ActorSelector::Self_).encode(&mut bytes);
        EffectOp::TransferOwner(ActorSelector::Target, ActorSelector::OwnerHouse)
            .encode(&mut bytes);
        EffectOp::RestoreOwner(ActorSelector::Target).encode(&mut bytes);
        assert_eq!(
            bytes,
            [
                37, 38, 49, 0, 1, 50, 0, 51, 5, 6, 52, 5, 53, 0, 54, 0, 2, 1, 0, 0, 1, 0, 55, 0,
                56, 1, 3, 57, 1
            ]
        );
        bytes.clear();
        EntityDef {
            container_capacity: Some(256),
            attachment_offset: Some((1, -2, 3)),
            footprint: vec![(0, 0)],
            blueprint: Some(true),
            ..EntityDef::default()
        }
        .encode(&mut bytes);
        let mut expected = vec![0; 37]; // Includes the absent route cycle.
        expected.extend_from_slice(&[1, 0, 1, 1]); // capacity, offset presence
        expected.extend_from_slice(&1i64.to_le_bytes());
        expected.extend_from_slice(&(-2i64).to_le_bytes());
        expected.extend_from_slice(&3i64.to_le_bytes());
        expected.extend_from_slice(&[1, 0, 0, 0]); // footprint length
        expected.extend_from_slice(&[0; 8]);
        expected.extend_from_slice(&[1, 1]); // blueprint presence and value
        expected.extend_from_slice(&[0, 0, 0]); // visibility fields absent
        assert_eq!(bytes, expected);
        bytes.clear();
        QueueManagerDef {
            mode: None,
            rally_offset: Some((-1, 2)),
            ..QueueManagerDef::default()
        }
        .encode(&mut bytes);
        assert_eq!(
            bytes,
            [0, 0, 0, 0, 0, 0, 0, 0, 1, 255, 255, 255, 255, 2, 0, 0, 0]
        );
    }

    #[test]
    fn house_outcomes_have_explicit_encodings() {
        let mut bytes = Vec::new();
        EventOp::HouseDefeated.encode(&mut bytes);
        EffectOp::DefeatHouse(ActorSelector::OwnerHouse).encode(&mut bytes);
        EffectOp::VictoryHouse(ActorSelector::CasterHouse).encode(&mut bytes);
        assert_eq!(bytes, [39, 59, 3, 60, 11]);
    }

    #[test]
    fn area_effects_have_explicit_stable_encodings() {
        let mut bytes = Vec::new();
        EffectOp::SearchArea(ActorSelector::Target, SearchAreaId(258), EffectId(3))
            .encode(&mut bytes);
        assert_eq!(bytes, [30, 1, 2, 1, 0, 0, 3, 0, 0, 0]);
        bytes.clear();
        EffectOp::DestroyEntity(ActorSelector::Target).encode(&mut bytes);
        assert_eq!(bytes, [31, 1]);
        bytes.clear();
        EffectOp::ApplyStatus(ActorSelector::Target, StatusId(0x12345678)).encode(&mut bytes);
        assert_eq!(bytes, [41, 1, 0x78, 0x56, 0x34, 0x12]);
        bytes.clear();
        EffectOp::RemoveStatus(ActorSelector::Self_, StatusId(0)).encode(&mut bytes);
        assert_eq!(bytes, [42, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn value_and_damage_operation_codes_are_stable() {
        let mut bytes = Vec::new();
        EventOp::PreArmorDamage.encode(&mut bytes);
        ActorSelector::CasterHouse.encode(&mut bytes);
        ValueOp::Raw.encode(&mut bytes);
        ValueOp::Clamp.encode(&mut bytes);
        EffectOp::SetDamage(ValueInput::Expr(ValueExprId(258))).encode(&mut bytes);
        assert_eq!(bytes, [35, 11, 5, 14, 44, 1, 2, 1, 0, 0]);
        bytes.clear();
        EventOp::PostDealDamage.encode(&mut bytes);
        EffectOp::Heal(ActorSelector::Target, ValueInput::Expr(ValueExprId(258)))
            .encode(&mut bytes);
        assert_eq!(bytes, [36, 47, 1, 1, 2, 1, 0, 0]);
        bytes.clear();
        EffectOp::DealDamage(
            ActorSelector::Target,
            ValueInput::Expr(ValueExprId(258)),
            None,
            Some(ActorSelector::Self_),
        )
        .encode(&mut bytes);
        assert_eq!(bytes, [43, 1, 1, 2, 1, 0, 0, 0, 1, 0]);
    }
}
