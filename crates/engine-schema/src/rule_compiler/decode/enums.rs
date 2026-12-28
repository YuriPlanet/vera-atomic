// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit variant discriminants.
use super::*;

impl Decode for AreaShape {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Cylinder),
            1 => Ok(Self::Sphere),
            2 => Ok(Self::Cone {
                cos_half_angle: Decode::decode(r)?,
            }),
            tag @ (3 | 6) => Ok(Self::Line {
                half_width: Decode::decode(r)?,
                stop_at_target: tag == 6,
            }),
            4 => Ok(Self::Square),
            5 => Ok(Self::GridSquare),
            _ => Err("invalid AreaShape discriminant"),
        }
    }
}

impl Decode for RouteCycleSource {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::TileResources(Decode::decode(r)?)),
            1 => Ok(Self::EntityFilter {
                filter: Decode::decode(r)?,
                signal: Decode::decode(r)?,
            }),
            _ => Err("invalid RouteCycleSource discriminant"),
        }
    }
}

impl Decode for ActorSelector {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Self_),
            1 => Ok(Self::Target),
            14 => Ok(Self::TargetCell),
            16 => Ok(Self::PreviousCell),
            15 => Ok(Self::FootprintCenter),
            2 => Ok(Self::Actor),
            3 => Ok(Self::OwnerHouse),
            4 => Ok(Self::TargetGroup),
            5 => Ok(Self::Child),
            6 => Ok(Self::Source),
            8 => Ok(Self::OwnerAlliance),
            9 => Ok(Self::OwnerSide),
            10 => Ok(Self::Global),
            11 => Ok(Self::CasterHouse),
            17 => Ok(Self::SourceHouse),
            12 => Ok(Self::PreviousOwner),
            13 => Ok(Self::NewOwner),
            _ => Err("invalid ActorSelector discriminant"),
        }
    }
}

impl Decode for EventOp {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = match u8::decode(r)? {
            0 => Ok(Self::Spawn),
            52 => Ok(Self::Watch(Decode::decode(r)?)),
            53 => Ok(Self::Receipt(Decode::decode(r)?, Decode::decode(r)?)),
            1 => Ok(Self::ProducedFromFactory),
            2 => Ok(Self::ReachTarget),
            44 => Ok(Self::Landed),
            45 => Ok(Self::LandingBlocked),
            46 => Ok(Self::MotionTimeout),
            51 => Ok(Self::OrderAccepted),
            47 => Ok(Self::Contact),
            43 => Ok(Self::CellEntered),
            48 => Ok(Self::CellContact),
            49 => Ok(Self::OwnerChanged),
            41 => Ok(Self::Fire),
            54 => Ok(Self::Sustain(Decode::decode(r)?)),
            42 => Ok(Self::StatusExpired(Decode::decode(r)?)),
            37 => Ok(Self::EnterContainer),
            38 => Ok(Self::ExitContainer),
            4 => Ok(Self::PreTakeDamage),
            5 => Ok(Self::PeriodicTick(Decode::decode(r)?)),
            6 => Ok(Self::CustomSignal(Decode::decode(r)?)),
            7 => Ok(Self::CounterChanged(Decode::decode(r)?)),
            39 => Ok(Self::HouseDefeated),
            40 => Ok(Self::HouseTagChanged(
                Decode::decode(r)?,
                crate::HouseTagEdge::Lost,
            )),
            55 => Ok(Self::HouseTagChanged(
                Decode::decode(r)?,
                crate::HouseTagEdge::Any,
            )),
            32 => Ok(Self::PreFatalDamage),
            50 => Ok(Self::PostHeal),
            33 => Ok(Self::PostTakeDamage),
            36 => Ok(Self::PostDealDamage),
            34 => Ok(Self::Death),
            35 => Ok(Self::PreArmorDamage),
            _ => Err("invalid EventOp discriminant"),
        }?;
        super::super::ops::validate_event(&value)?;
        Ok(value)
    }
}

impl Decode for ConditionOp {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = match u8::decode(r)? {
            15 => Ok(Self::HasStatus(Decode::decode(r)?, Decode::decode(r)?)),
            0 => Ok(Self::HasTag {
                actor: Decode::decode(r)?,
                tag: Decode::decode(r)?,
                present: Decode::decode(r)?,
            }),
            2 => Ok(Self::Ref(Decode::decode(r)?)),
            3 => Ok(Self::Always),
            32 => Ok(Self::FramePhase {
                period: Decode::decode(r)?,
                offset: Decode::decode(r)?,
            }),
            18 => Ok(Self::LinkedSurface(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            19 => Ok(Self::OnLayer(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            23 => {
                let actor = ActorSelector::decode(r)?.terrain_subject()?;
                let lands = super::super::LandTypeMask::decode(r)?;
                if lands.0 == 0 {
                    return Err("empty terrain selection");
                }
                Ok(Self::OnLand(actor, lands))
            }
            22 => Ok(Self::ContentTag(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            20 => Ok(Self::HasContents(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            24 => Ok(Self::HasAttachments(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            25 => Ok(Self::Contains(
                ActorSelector::decode(r)?.entity_subject()?,
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            21 => Ok(Self::CanEnterContainer(
                ActorSelector::decode(r)?.entity_subject()?,
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            31 => Ok(Self::WeaponEngaged(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            29 => Ok(Self::OwnerBound(Decode::decode(r)?)),
            30 => Ok(Self::OwnerLinksGte(Decode::decode(r)?, Decode::decode(r)?)),
            28 => Ok(Self::HitBy(Decode::decode(r)?)),
            27 => Ok(Self::InPassRange(Decode::decode(r)?, Decode::decode(r)?)),
            26 => Ok(Self::TransformFits(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            17 => Ok(Self::NavigationIdle(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            4 => Ok(Self::EntityAlive(Decode::decode(r)?)),
            16 => Ok(Self::SameAlliance(Decode::decode(r)?, Decode::decode(r)?)),
            13 => Ok(Self::SameOwner(Decode::decode(r)?, Decode::decode(r)?)),
            10 => Ok(Self::OwnerHasEntityWithTag(Decode::decode(r)?)),
            11 => Ok(Self::TriggeredTimesGte(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            12 => Ok(Self::CompareValue {
                left: Decode::decode(r)?,
                right: Decode::decode(r)?,
                comparison: Decode::decode(r)?,
            }),
            14 => Ok(Self::Chance {
                pct: Decode::decode(r)?,
                salt: Decode::decode(r)?,
            }),
            _ => Err("invalid ConditionOp discriminant"),
        }?;
        super::super::ops::validate_condition(&value)?;
        Ok(value)
    }
}

impl Decode for EffectOp {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let value = match u8::decode(r)? {
            code @ (68 | 70..=72) => Ok(Self::RevealArea {
                center: Decode::decode(r)?,
                radius: Decode::decode(r)?,
                duration_frames: Decode::decode(r)?,
                if_hidden: code >= 71,
                beneficiary: matches!(code, 70 | 72)
                    .then(|| Decode::decode(r))
                    .transpose()?,
            }),
            69 => Ok(Self::ShroudArea {
                center: Decode::decode(r)?,
                radius: Decode::decode(r)?,
                relation: Decode::decode(r)?,
            }),
            62 => Ok(Self::ApplyImpulse {
                actor: Decode::decode(r)?,
                origin: Decode::decode(r)?,
                vector: Decode::decode(r)?,
                radial: Decode::decode(r)?,
                locomotor: Decode::decode(r)?,
            }),
            0 => Ok(Self::SetTag {
                actor: Decode::decode(r)?,
                tag: Decode::decode(r)?,
                present: Decode::decode(r)?,
            }),
            1 => Ok(Self::AddCounter {
                actor: Decode::decode(r)?,
                counter: Decode::decode(r)?,
                delta: Decode::decode(r)?,
            }),
            2 => Ok(Self::Ref(Decode::decode(r)?)),
            79 => Ok(Self::VisitOwned(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            80 => Ok(Self::ExploreMap(Decode::decode(r)?, Decode::decode(r)?)),
            99 => Ok(Self::Notify(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            92 => Ok(Self::SetMapSight(Decode::decode(r)?, Decode::decode(r)?)),
            93 => Ok(Self::SetMapShroud(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            74 => Ok(Self::VisitContents(Decode::decode(r)?, Decode::decode(r)?)),
            94 => Ok(Self::VisitAttachmentHost(
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            96 => Ok(Self::SetAppearance(Decode::decode(r)?, Decode::decode(r)?)),
            95 => Ok(Self::LinkEntities(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            82 => Ok(Self::VisitAttachments(
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            73 => Ok(Self::VisitLinks(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            91 => {
                let actor = Decode::decode(r)?;
                let area = Decode::decode(r)?;
                let contact = Decode::decode(r)?;
                let radius = u8::decode(r)?;

                Ok(Self::Distribute(
                    actor,
                    area,
                    contact,
                    radius,
                    Decode::decode(r)?,
                ))
            }
            30 => Ok(Self::SearchArea(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            65 => Ok(Self::SearchCells(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            4 => Ok(Self::SetCounter(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            5 => Ok(Self::ResetCounter(Decode::decode(r)?, Decode::decode(r)?)),
            6 => Ok(Self::TransferCounterScaled(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                {
                    let flags = u8::decode(r)?;
                    if flags > 7 {
                        return Err("invalid transfer flags");
                    }
                    crate::TransferTerms {
                        share: if flags & 4 != 0 {
                            Some(i64::decode(r)?)
                        } else {
                            None
                        },
                        limit: if flags & 1 != 0 {
                            Some(i64::decode(r)?)
                        } else {
                            None
                        },
                        scale: if flags & 2 != 0 {
                            Some((Decode::decode(r)?, Decode::decode(r)?))
                        } else {
                            None
                        },
                    }
                },
            )),
            61 => Ok(Self::TransferTileCounter(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            9 => Ok(Self::EnqueueAbility(Decode::decode(r)?, Decode::decode(r)?)),
            43 => Ok(Self::DealDamage(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            47 => Ok(Self::Heal(Decode::decode(r)?, Decode::decode(r)?)),
            31 => Ok(Self::DestroyEntity(Decode::decode(r)?)),
            18 => Ok(Self::MoveTo(Decode::decode(r)?, Decode::decode(r)?)),
            48 => Ok(Self::Relocate(
                Decode::decode(r)?,
                Decode::decode(r)?,
                RelocationMode::Atomic,
            )),
            86 => Ok(Self::Relocate(
                Decode::decode(r)?,
                Decode::decode(r)?,
                RelocationMode::Available,
            )),
            98 => Ok(Self::Relocate(
                Decode::decode(r)?,
                Decode::decode(r)?,
                RelocationMode::AvailableOnMismatch(Decode::decode(r)?),
            )),
            21 => Ok(Self::SpawnEntity(Decode::decode(r)?)),
            81 => Ok(Self::ReconcileSpan(Decode::decode(r)?)),
            84 => Ok(Self::ReleaseAirborne(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            90 => Ok(Self::EmitAt(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            83 => Ok(Self::SendFlight(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            63 => Ok(Self::PlaceEntity(Decode::decode(r)?)),
            64 => Ok(Self::ChooseWeighted(Decode::decode(r)?)),
            22 => Ok(Self::SignalAfter(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            23 => Ok(Self::SignalAfterIf(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            24 => Ok(Self::ResetTimer(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            85 => Ok(Self::SetTimerPaused(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            25 => Ok(Self::CancelTimer(Decode::decode(r)?, Decode::decode(r)?)),
            26 => Ok(Self::AddTimerDuration(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            27 => Ok(Self::SetModifier(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                match i64::decode(r)? {
                    -1 => crate::ModifierFactor::Expr(Decode::decode(r)?),
                    value if value >= 0 => crate::ModifierFactor::Fixed(value),
                    _ => return Err("invalid modifier factor"),
                },
            )),
            28 => Ok(Self::RemoveModifier(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            76 => Ok(Self::AddField(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            29 => Ok(Self::ApplyTileEffect(
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            66 => Ok(Self::AddTileResource(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            40 => Ok(Self::PreventDeath),
            41 => Ok(Self::ApplyStatus(Decode::decode(r)?, Decode::decode(r)?)),
            42 => Ok(Self::RemoveStatus(Decode::decode(r)?, Decode::decode(r)?)),
            44 => Ok(Self::SetDamage(Decode::decode(r)?)),
            49 => Ok(Self::EnterContainer(Decode::decode(r)?, Decode::decode(r)?)),
            50 => Ok(Self::ExitContainer(Decode::decode(r)?, false)),
            77 => Ok(Self::ExitContainer(Decode::decode(r)?, true)),
            51 => Ok(Self::AttachEntity(Decode::decode(r)?, Decode::decode(r)?)),
            52 => Ok(Self::DetachEntity(Decode::decode(r)?, false)),
            97 => Ok(Self::DetachEntity(Decode::decode(r)?, true)),
            53 => Ok(Self::PlaceBlueprint(Decode::decode(r)?)),
            58 => Ok(Self::PlaceBlueprintAt(
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            59 => Ok(Self::DefeatHouse(Decode::decode(r)?)),
            60 => Ok(Self::VictoryHouse(Decode::decode(r)?)),
            54 => {
                let actor = Decode::decode(r)?;
                let template = Decode::decode(r)?;
                let inherit = Decode::decode(r)?;
                let offset: (i32, i32) = Decode::decode(r)?;
                if !valid_transform_offset(offset) {
                    return Err("invalid transform offset");
                }
                Ok(Self::TransformEntity(actor, template, inherit, offset))
            }
            55 => Ok(Self::RecordOwner(Decode::decode(r)?)),
            78 => Ok(Self::TransferToTaggedHouse(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            87 => {
                let a = Decode::decode(r)?;
                let b = Decode::decode(r)?;
                let n = u16::decode(r)?;
                let replace = bool::decode(r)?;
                if n == 0 || replace && n != 1 {
                    return Err("invalid owner capacity");
                }
                Ok(Self::BindOwner(a, b, n, replace))
            }
            88 => Ok(Self::ClaimOwner(Decode::decode(r)?, Decode::decode(r)?)),
            89 => Ok(Self::ReleaseOwners(Decode::decode(r)?)),
            56 => Ok(Self::TransferOwner(Decode::decode(r)?, Decode::decode(r)?)),
            57 => Ok(Self::RestoreOwner(Decode::decode(r)?)),
            75 => Ok(Self::SetLinkedSurface(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            67 => Ok(Self::SetSurfaceSpan(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            _ => Err("invalid EffectOp discriminant"),
        }?;
        super::super::ops::validate_effect(&value)?;
        Ok(value)
    }
}

impl Decode for ValueInput {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Integer(Decode::decode(r)?)),
            1 => Ok(Self::Expr(Decode::decode(r)?)),
            2 => Ok(Self::Counter(Decode::decode(r)?, Decode::decode(r)?)),
            _ => Err("invalid ValueInput discriminant"),
        }
    }
}

impl Decode for ValueOp {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Constant(Decode::decode(r)?)),
            1 => Ok(Self::Hp(Decode::decode(r)?)),
            2 => Ok(Self::MaxHp(Decode::decode(r)?)),
            3 => Ok(Self::Counter(Decode::decode(r)?, Decode::decode(r)?)),
            4 => Ok(Self::Distance(Decode::decode(r)?, Decode::decode(r)?)),
            35 => Ok(Self::Distance3D(
                ActorSelector::decode(r)?.entity_subject()?,
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            5 => Ok(Self::Raw),
            6 => Ok(Self::Absorbed),
            7 => Ok(Self::Final),
            8 => Ok(Self::Add),
            9 => Ok(Self::Sub),
            10 => Ok(Self::Mul),
            11 => Ok(Self::Div),
            12 => Ok(Self::Min),
            13 => Ok(Self::Max),
            14 => Ok(Self::Clamp),
            15 => Ok(Self::ArmorFactor(Decode::decode(r)?)),
            16 => Ok(Self::Floor),
            17 => Ok(Self::IfGte),
            18 => Ok(Self::Integer(Decode::decode(r)?)),
            26 => Ok(Self::Draw(Decode::decode(r)?, Decode::decode(r)?)),
            27 => Ok(Self::OwnedCount(
                ActorSelector::OwnerHouse,
                Decode::decode(r)?,
            )),
            36 => Ok(Self::OwnedCount(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            34 => Ok(Self::AllianceCount(Decode::decode(r)?)),
            30 => Ok(Self::ActiveCount(crate::HouseGroup::House)),
            31 => Ok(Self::ActiveCount(crate::HouseGroup::Alliance)),
            32 => Ok(Self::ActiveCount(crate::HouseGroup::Side)),
            28 => Ok(Self::PowInt),
            20 => Ok(Self::HealAmount),
            33 => Ok(Self::TagDelta),
            21 => Ok(Self::Side(Decode::decode(r)?)),
            23 => Ok(Self::FieldLevel(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            24 => Ok(Self::SiteLevel(
                ActorSelector::decode(r)?.entity_subject()?,
                Decode::decode(r)?,
            )),
            25 => Ok(Self::HeightAboveSupport(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            22 => Ok(Self::Contributors(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            29 => Ok(Self::ContentsCount(
                ActorSelector::decode(r)?.entity_subject()?,
            )),
            19 => Ok(Self::AreaDistance),
            _ => Err("invalid ValueOp discriminant"),
        }
    }
}

impl Decode for SourceOp {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::EntityCounter(Decode::decode(r)?)),
            1 => Ok(Self::PublicTimer(
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
                Decode::decode(r)?,
            )),
            _ => Err("invalid SourceOp discriminant"),
        }
    }
}

impl Decode for CellResourceFilter {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        match u8::decode(r)? {
            0 => Ok(Self::Any),
            1 => Ok(Self::Empty),
            2 => Ok(Self::Absent(Decode::decode(r)?)),
            3 => Ok(Self::Present(Decode::decode(r)?)),
            4 => Ok(Self::PresentAny),
            _ => Err("invalid CellResourceFilter discriminant"),
        }
    }
}
