// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding of typed rule tables.
//!
//! Each table is encoded in the order below, each sequence is prefixed with a
//! little-endian u32 length, and each optional value with a one-byte presence
//! marker. Enum discriminants are explicit and must never be renumbered.
use super::RULES_MAGIC;
use super::cell_placement::{
    CellOccupancy, CellPlacementDef, CellPlacementOrder, LandVariant, PlacementHouse, SpanRule,
    WeightedChoice, WeightedChoiceDef,
};
use super::cell_query::{
    CellBlockFilter, CellOccupancyFilter, CellQueryDef, CellQueryShape, CellResourceFilter,
    CellSelector, CellSite,
};
use super::decode::{Decode, Decoder};
use super::terrain::{LandTypeMask, SurfaceMask};
use super::typed::*;
use crate::{CounterDef, CounterId, Scope, TagId, TemplateId};

pub(super) trait Encode {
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
        self.1.encode(out);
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
impl Encode for i16 {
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
    UiBindingId,
    CastStepId,
    DataLinkId,
    QueueManagerId,
    UiButtonId,
    LocomotorId,
    UiSlotId,
    ArmorId,
    CellFieldId,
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
    impl Decode for $t { fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> { match u8::decode(r)? { $($n => Ok($variant),)* _ => Err("invalid enum value") } } }
}; }
plain_enum!(Scope { Scope::Entity => 0, Scope::House => 1, Scope::Ally => 2, Scope::Global => 3 });
impl Encode for CornerArc {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::None => out.push(0),
            Self::CellArc => out.push(1),
            Self::Cut(t) => {
                out.push(2);
                t.encode(out);
            }
        }
    }
}
impl Decode for CornerArc {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::None),
            1 => Ok(Self::CellArc),
            2 => {
                let t = i64::decode(r)?;
                if !(1..1_i64 << 32).contains(&t) {
                    return Err("invalid arc cut");
                }
                Ok(Self::Cut(t))
            }
            _ => Err("invalid arc policy"),
        }
    }
}
plain_enum!(SubCellSlots { SubCellSlots::One => 1, SubCellSlots::Three => 3, SubCellSlots::Five => 5 });
plain_enum!(Relation { Relation::Self_ => 0, Relation::Ally => 1, Relation::Enemy => 2, Relation::Neutral => 3 });
impl Encode for TriggerMode {
    fn encode(&self, out: &mut Vec<u8>) {
        self.bits().encode(out);
    }
}
plain_enum!(AutoSearchOrigin { AutoSearchOrigin::Self_ => 0, AutoSearchOrigin::Previous => 1 });
plain_enum!(CostMode { CostMode::Prepay => 0, CostMode::DuringCharge => 1, CostMode::PayOnCast => 2 });
plain_enum!(CostScope { CostScope::Shot => 0, CostScope::Operation => 1 });
plain_enum!(SourceLost { SourceLost::Keep => 0, SourceLost::Detach => 1, SourceLost::Transfer => 2, SourceLost::FollowTransform => 3 });
plain_enum!(LocomotorMode { LocomotorMode::Ground => 0, LocomotorMode::Flight => 3, LocomotorMode::Ballistic => 4, LocomotorMode::Teleport => 5 });
// The 1..=16 distance and one source bit form a single optional probe setting.
impl Encode for Clearance {
    fn encode(&self, out: &mut Vec<u8>) {
        let flag = match self.source {
            ClearanceSource::Occupied => 0,
            ClearanceSource::Surface => 0x80,
        };
        let steps = if self.valid() { self.steps } else { 0 };
        (steps | flag).encode(out);
    }
}
impl Decode for Clearance {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = u8::decode(r)?;
        let source = if value & 0x80 != 0 {
            ClearanceSource::Surface
        } else {
            ClearanceSource::Occupied
        };
        let steps = value & 0x7f;
        let probe = Self { steps, source };
        probe
            .valid()
            .then_some(probe)
            .ok_or("invalid clearance distance or reserved bits")
    }
}
plain_enum!(FlightGuidance { FlightGuidance::Direct => 0, FlightGuidance::Course => 1 });
impl Encode for ProductPlacement {
    fn encode(&self, out: &mut Vec<u8>) {
        match *self {
            Self::Target => out.push(0),
            Self::Exit {
                delay: 0,
                transfer: false,
            } => out.push(1),
            Self::Exit { delay, transfer } => {
                out.push(if transfer { 3 } else { 2 });
                delay.encode(out);
            }
        }
    }
}
impl Decode for ProductPlacement {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Target),
            1 => Ok(Self::Exit {
                delay: 0,
                transfer: false,
            }),
            kind @ (2 | 3) => match u16::decode(r)? {
                0 => Err("noncanonical zero exit delay"),
                delay => Ok(Self::Exit {
                    delay,
                    transfer: kind == 3,
                }),
            },
            _ => Err("invalid product placement"),
        }
    }
}
plain_enum!(GroundContactPolicy { GroundContactPolicy::LandToGrid => 0, GroundContactPolicy::HoverClamp => 1, GroundContactPolicy::LandWhenIdle => 2 });
plain_enum!(InitialAim { InitialAim::None => 0, InitialAim::Full => 1, InitialAim::Horizontal => 2, InitialAim::Ballistic => 3 });
plain_enum!(AreaSort { AreaSort::Nearest => 0, AreaSort::Farthest => 1, AreaSort::LowestHp => 2, AreaSort::DeterministicRandom => 3, AreaSort::HighestPriority => 4 });
plain_enum!(AreaLayer { AreaLayer::Ground => 0, AreaLayer::Air => 1, AreaLayer::Subterranean => 2 });
plain_enum!(AreaSample { AreaSample::Auto => 0, AreaSample::Occupied => 1, AreaSample::Center => 2, AreaSample::Anchor => 3 });
plain_enum!(AreaSurfaceSource { AreaSurfaceSource::Fixed => 0, AreaSurfaceSource::Contact => 1, AreaSurfaceSource::Support => 2 });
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
            Self::Line {
                half_width,
                stop_at_target: false,
            } => variant!(out, 3, half_width),
            Self::Line {
                half_width,
                stop_at_target: true,
            } => variant!(out, 6, half_width),
            Self::Square => variant!(out, 4),
            Self::GridSquare => variant!(out, 5),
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
            Self::TargetCell => variant!(out, 14),
            Self::FootprintCenter => variant!(out, 15),
            Self::Actor => variant!(out, 2),
            Self::OwnerHouse => variant!(out, 3),
            Self::TargetGroup => variant!(out, 4),
            Self::PreviousCell => variant!(out, 16),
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
            Self::Watch(watch) => variant!(out, 52, watch),
            Self::Receipt(event, stage) => variant!(out, 53, event, stage),
            Self::ProducedFromFactory => variant!(out, 1),
            Self::ReachTarget => variant!(out, 2),
            Self::Landed => variant!(out, 44),
            Self::LandingBlocked => variant!(out, 45),
            Self::MotionTimeout => variant!(out, 46),
            Self::OrderAccepted => variant!(out, 51),
            Self::Contact => variant!(out, 47),
            Self::CellEntered => variant!(out, 43),
            Self::CellContact => variant!(out, 48),
            Self::OwnerChanged => variant!(out, 49),
            Self::Fire => variant!(out, 41),
            Self::Sustain(a) => variant!(out, 54, a),
            Self::StatusExpired(status) => variant!(out, 42, status),
            Self::EnterContainer => variant!(out, 37),
            Self::ExitContainer => variant!(out, 38),
            Self::PreTakeDamage => variant!(out, 4),
            Self::PeriodicTick(n) => variant!(out, 5, n),
            Self::CustomSignal(e) => variant!(out, 6, e),
            Self::CounterChanged(c) => variant!(out, 7, c),
            Self::HouseDefeated => variant!(out, 39),
            Self::HouseTagChanged(tag, crate::HouseTagEdge::Lost) => variant!(out, 40, tag),
            Self::HouseTagChanged(tag, crate::HouseTagEdge::Any) => variant!(out, 55, tag),
            Self::PreFatalDamage => variant!(out, 32),
            Self::PostHeal => variant!(out, 50),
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
            Self::FramePhase { period, offset } => variant!(out, 32, period, offset),
            Self::LinkedSurface(a, b) => variant!(out, 18, a, b),
            Self::OwnerBound(a) => variant!(out, 29, a),
            Self::OwnerLinksGte(a, n) => variant!(out, 30, a, n),
            Self::HitBy(id) => variant!(out, 28, id),
            Self::InPassRange(a, n) => variant!(out, 27, a, n),
            Self::OnLand(a, m) => variant!(out, 23, a, m),
            Self::OnLayer(a, l) => variant!(out, 19, a, l),
            Self::ContentTag(a, i, t) => variant!(out, 22, a, i, t),
            Self::HasContents(a) => variant!(out, 20, a),
            Self::HasAttachments(a) => variant!(out, 24, a),
            Self::Contains(a, b) => variant!(out, 25, a, b),
            Self::CanEnterContainer(a, b) => variant!(out, 21, a, b),
            Self::WeaponEngaged(a) => variant!(out, 31, a),
            Self::NavigationIdle(a) => variant!(out, 17, a),
            Self::TransformFits(a, t, carry) => variant!(out, 26, a, t, carry),
            Self::EntityAlive(a) => variant!(out, 4, a),
            Self::SameAlliance(a, b) => variant!(out, 16, a, b),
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
            Self::RevealArea {
                center,
                radius,
                duration_frames,
                beneficiary,
                if_hidden,
            } => match (beneficiary, if_hidden) {
                (None, false) => variant!(out, 68, center, radius, duration_frames),
                (Some(actor), false) => variant!(out, 70, center, radius, duration_frames, actor),
                (None, true) => variant!(out, 71, center, radius, duration_frames),
                (Some(actor), true) => variant!(out, 72, center, radius, duration_frames, actor),
            },
            Self::ShroudArea {
                center,
                radius,
                relation,
            } => variant!(out, 69, center, radius, relation),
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
            Self::VisitOwned(a, tag, e) => variant!(out, 79, a, tag, e),
            Self::ExploreMap(a, v) => variant!(out, 80, a, v),
            Self::SetMapSight(a, present) => variant!(out, 92, a, present),
            Self::SetMapShroud(a, radius, present) => variant!(out, 93, a, radius, present),
            Self::VisitContents(a, child) => variant!(out, 74, a, child),
            Self::VisitAttachmentHost(a, child) => variant!(out, 94, a, child),
            Self::VisitAttachments(a, child) => variant!(out, 82, a, child),
            Self::VisitLinks(a, link, child) => variant!(out, 73, a, link, child),
            Self::Distribute(a, area, contact, radius, child) => {
                variant!(out, 91, a, area, contact, radius, child)
            }
            Self::SearchArea(a, area, child) => variant!(out, 30, a, area, child),
            Self::SearchCells(center, query, child) => variant!(out, 65, center, query, child),
            Self::SetCounter(a, c, n) => variant!(out, 4, a, c, n),
            Self::ResetCounter(a, c) => variant!(out, 5, a, c),
            Self::TransferCounterScaled(a, b, c, d, n, terms) => {
                let flags = u8::from(terms.limit.is_some())
                    | (u8::from(terms.scale.is_some()) << 1)
                    | (u8::from(terms.share.is_some()) << 2);
                variant!(out, 6, a, b, c, d, n, flags);
                if let Some(share) = terms.share {
                    share.encode(out);
                }
                if let Some(limit) = terms.limit {
                    limit.encode(out);
                }
                if let Some((id, carry)) = terms.scale {
                    id.encode(out);
                    carry.encode(out);
                }
            }
            Self::TransferTileCounter(resource, actor, counter, factor, limit) => {
                variant!(out, 61, resource, actor, counter, factor, limit)
            }
            Self::EnqueueAbility(a, b) => variant!(out, 9, a, b),
            Self::DealDamage(a, v, w, source) => variant!(out, 43, a, v, w, source),
            Self::Heal(a, v) => variant!(out, 47, a, v),
            Self::SetLinkedSurface(a, b, c) => variant!(
                out,
                75,
                a,
                b,
                u8::from(matches!(c, super::OccupiedSurfacePolicy::Destroy))
            ),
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
            Self::Relocate(a, destination, RelocationMode::Atomic) => {
                variant!(out, 48, a, destination)
            }
            Self::Relocate(a, destination, RelocationMode::Available) => {
                variant!(out, 86, a, destination)
            }
            Self::SpawnEntity(e) => variant!(out, 21, e),
            Self::ReconcileSpan(profile) => variant!(out, 81, profile),
            Self::ReleaseAirborne(h, p, d) => variant!(out, 84, h, p, d),
            Self::EmitAt(a, t, r, n, g, from) => variant!(out, 90, a, t, r, n, g, from),
            Self::SendFlight(t, c, n, p) => variant!(out, 83, t, c, n, p),
            Self::PlaceEntity(profile) => variant!(out, 63, profile),
            Self::ChooseWeighted(choice) => variant!(out, 64, choice),
            Self::SignalAfter(a, e, n) => variant!(out, 22, a, e, n),
            Self::SignalAfterIf(a, e, n, c) => variant!(out, 23, a, e, n, c),
            Self::ResetTimer(a, e, n) => variant!(out, 24, a, e, n),
            Self::SetTimerPaused(a, e, p) => variant!(out, 85, a, e, p),
            Self::CancelTimer(a, e) => variant!(out, 25, a, e),
            Self::AddTimerDuration(a, e, n) => variant!(out, 26, a, e, n),
            Self::SetModifier(a, source, kind, factor) => match factor {
                crate::ModifierFactor::Fixed(bits) => variant!(out, 27, a, source, kind, bits),
                crate::ModifierFactor::Expr(id) => variant!(out, 27, a, source, kind, (-1_i64), id),
            },
            Self::RemoveModifier(a, source, kind) => variant!(out, 28, a, source, kind),
            Self::AddField(a, id, level, radius) => variant!(out, 76, a, id, level, radius),
            Self::ApplyTileEffect(a, id) => variant!(out, 29, a, id),
            Self::AddTileResource(cell, resource, amount) => {
                variant!(out, 66, cell, resource, amount)
            }
            Self::PreventDeath => variant!(out, 40),
            Self::ApplyStatus(a, status) => variant!(out, 41, a, status),
            Self::RemoveStatus(a, status) => variant!(out, 42, a, status),
            Self::SetDamage(v) => variant!(out, 44, v),
            Self::EnterContainer(a, b) => variant!(out, 49, a, b),
            Self::ExitContainer(a, false) => variant!(out, 50, a),
            Self::ExitContainer(a, true) => variant!(out, 77, a),
            Self::AttachEntity(a, b) => variant!(out, 51, a, b),
            Self::SetAppearance(actor, source) => variant!(out, 96, actor, source),
            Self::LinkEntities(a, b, link) => variant!(out, 95, a, b, link),
            Self::DetachEntity(a, false) => variant!(out, 52, a),
            Self::DetachEntity(a, true) => variant!(out, 97, a),
            Self::PlaceBlueprint(a) => variant!(out, 53, a),
            Self::PlaceBlueprintAt(a, destination) => variant!(out, 58, a, destination),
            Self::DefeatHouse(a) => variant!(out, 59, a),
            Self::VictoryHouse(a) => variant!(out, 60, a),
            Self::TransformEntity(a, template, inherit, offset) => {
                variant!(out, 54, a, template, inherit, offset)
            }
            Self::RecordOwner(a) => variant!(out, 55, a),
            Self::TransferToTaggedHouse(a, t) => variant!(out, 78, a, t),
            Self::BindOwner(a, b, n, r) => variant!(out, 87, a, b, n, r),
            Self::ClaimOwner(a, b) => variant!(out, 88, a, b),
            Self::ReleaseOwners(a) => variant!(out, 89, a),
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
            Self::PowInt => variant!(out, 28),
            Self::Min => variant!(out, 12),
            Self::Max => variant!(out, 13),
            Self::Clamp => variant!(out, 14),
            Self::ArmorFactor(armor) => variant!(out, 15, armor),
            Self::Floor => variant!(out, 16),
            Self::IfGte => variant!(out, 17),
            Self::Integer(value) => variant!(out, 18, value),
            Self::Draw(max, salt) => variant!(out, 26, max, salt),
            Self::OwnedCount(tag) => variant!(out, 27, tag),
            Self::AllianceCount(tag) => variant!(out, 34, tag),
            Self::ActiveCount(crate::HouseGroup::House) => variant!(out, 30),
            Self::ActiveCount(crate::HouseGroup::Alliance) => variant!(out, 31),
            Self::ActiveCount(crate::HouseGroup::Side) => variant!(out, 32),
            Self::HealAmount => variant!(out, 20),
            Self::TagDelta => variant!(out, 33),
            Self::FieldLevel(a, id) => variant!(out, 23, a, id),
            Self::SiteLevel(a, id) => variant!(out, 24, a, id),
            Self::HeightAboveSupport(a) => variant!(out, 25, a),
            Self::Contributors(a) => variant!(out, 22, a),
            Self::ContentsCount(a) => variant!(out, 29, a),
            Self::Side(actor) => variant!(out, 21, actor),
            Self::AreaDistance => variant!(out, 19),
        }
    }
}
impl Encode for SourceOp {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::EntityCounter(x) => variant!(out, 0, x),
            Self::PublicTimer(ability, ordinal, stock, tag) => {
                variant!(out, 1, ability, ordinal, stock, tag)
            }
        }
    }
}
macro_rules! record { ($t:ty { $($field:ident),* $(,)? }) => {
    impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { $(self.$field.encode(out);)* } }
    impl Decode for $t { fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> { Ok(Self { $($field: Decode::decode(r)?,)* }) } }
}; }
macro_rules! record_partial { ($t:ty { $($field:ident),* $(,)? }) => {
    impl Encode for $t { fn encode(&self, out: &mut Vec<u8>) { $(self.$field.encode(out);)* } }
    impl Decode for $t { fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> { Ok(Self { $($field: Decode::decode(r)?,)* ..Default::default() }) } }
}; }
mod navigation_map;
mod records;
mod watch;
record!(ServiceDef {
    offset,
    facing,
    period,
    pulse,
    resource,
    client_tag,
    dispatch,
    release,
    off_map,
    maintain_full,
    dependent,
    retry_delay,
    vacancy_delay,
    queue_vacancies,
    target_filter
});
record!(ResourceBatch {
    interval,
    percent,
    min,
    max
});
record!(TileResourceDef {
    capacity,
    interval,
    growth,
    growth_batch,
    spread_batch,
    spread,
    pulse,
    cells,
    land_types
});

plain_enum!(CellOccupancy { CellOccupancy::Exclusive => 0, CellOccupancy::NonExclusive => 1 });
plain_enum!(CellPlacementOrder { CellPlacementOrder::RowMajor => 0, CellPlacementOrder::DeterministicRandom => 1, CellPlacementOrder::NearSubject => 2, CellPlacementOrder::NearTarget => 3 });
impl Encode for PlacementHouse {
    fn encode(&self, out: &mut Vec<u8>) {
        out.push(match self {
            Self::Fixed(id) => *id,
            Self::Owner => 32,
            Self::Caster => 33,
        });
    }
}
impl Decode for PlacementHouse {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            id @ 0..=31 => Ok(Self::Fixed(id)),
            32 => Ok(Self::Owner),
            33 => Ok(Self::Caster),
            _ => Err("invalid placement house"),
        }
    }
}
record!(LandVariant {
    template,
    land_types
});
record!(SpanRule {
    axis_y,
    endpoint,
    displace
});
mod placement;
record!(WeightedChoice { weight, effect });
record!(WeightedChoiceDef {
    seed,
    min_draws,
    max_draws,
    choices
});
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
            Self::PresentAny => variant!(out, 4),
        }
    }
}
record!(CellSite {
    template,
    radius,
    keep_within,
    min_gain
});
record!(CellQueryDef {
    site,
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

mod fog;
mod navigation;

fn encode_base(tables: &TypedTables) -> Vec<u8> {
    let mut out = RULES_MAGIC.to_vec();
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
    tables.ui_bindings.encode(&mut out);
    tables.cast_steps.encode(&mut out);
    tables.data_links.encode(&mut out);
    tables.queue_managers.encode(&mut out);
    tables.ui_buttons.encode(&mut out);
    tables.locomotors.encode(&mut out);
    tables.ui_slots.encode(&mut out);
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

fn extensions(t: &TypedTables, out: &mut Vec<u8>) {
    if !t.cell_fields.is_empty() {
        out.extend_from_slice(b"FIELDS\0");
        t.cell_fields.encode(out);
    }
    if let Some(d) = t.diplomacy {
        out.extend_from_slice(b"DIPLOMACY\0");
        d.auto_target_lease_delay.encode(out);
        d.initial_scan_spread.encode(out);
        d.change_condition.encode(out);
        d.minimum_alliances.encode(out);
        d.auto_target_exempt_tag.encode(out);
    }
}
pub(super) fn encode(tables: &TypedTables) -> Vec<u8> {
    let mut out = encode_base(tables);
    tables.fog_of_war.encode(&mut out);
    navigation::encode(tables, &mut out, true);
    extensions(tables, &mut out);
    out
}
pub(super) fn encode_simulation(tables: &TypedTables) -> Vec<u8> {
    let mut out = encode_base(tables);
    tables.fog_of_war.encode(&mut out);
    navigation::encode(tables, &mut out, false);
    extensions(tables, &mut out);
    out
}
pub(super) fn threat_sources_fingerprint(tables: &TypedTables) -> u64 {
    navigation::threat_sources_fingerprint(tables)
}

#[cfg(test)]
mod tests;
