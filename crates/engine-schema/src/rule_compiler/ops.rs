// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::parse::{Fixed, Index, Parse, call};
use super::typed::*;
use super::{CellSelector, OccupiedSurfacePolicy};
use crate::{CounterId, TagId, TemplateId};

mod transfer;
impl ActorSelector {
    /// Only these selectors denote a player or an entity with a player owner.
    pub fn resolves_owner(self) -> bool {
        matches!(
            self,
            Self::Self_ | Self::Source | Self::Target | Self::CasterHouse | Self::OwnerHouse
        )
    }

    pub(crate) fn entity_subject(self) -> Result<Self, &'static str> {
        match self {
            Self::Source | Self::Self_ | Self::Target => Ok(self),
            _ => Err("expected an entity selector (Self, Source or Target)"),
        }
    }
}

impl Parse for ModifierKind {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "WeaponDamage" => Ok(Self::WeaponDamage),
            "DamageTaken" => Ok(Self::DamageTaken),
            "MoveSpeed" => Ok(Self::MoveSpeed),
            "BuildSpeed" => Ok(Self::BuildSpeed),
            "RechargeSpeed" => Ok(Self::RechargeSpeed),
            "AttackSpeed" => Ok(Self::AttackSpeed),
            "Range" => Ok(Self::Range),
            _ => Err(format!("invalid modifier kind {s}")),
        }
    }
}

// FootprintCenter is a location, never an entity subject.
fn area_origin(s: &str, i: &mut Index) -> Result<ActorSelector, String> {
    if s.trim() == "FootprintCenter" {
        Ok(ActorSelector::FootprintCenter)
    } else {
        ActorSelector::parse(s, i)
    }
}

impl Parse for ActorSelector {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        Ok(match s.trim() {
            "Self" => Self::Self_,
            "Target" => Self::Target,
            "TargetCell" => Self::TargetCell,
            "PreviousCell" => Self::PreviousCell,
            "Actor" => Self::Actor,
            "OwnerHouse" => Self::OwnerHouse,
            "CasterHouse" => Self::CasterHouse,
            "OwnerAlliance" => Self::OwnerAlliance,
            "OwnerSide" => Self::OwnerSide,
            "Global" => Self::Global,
            "PreviousOwner" => Self::PreviousOwner,
            "NewOwner" => Self::NewOwner,
            "TargetGroup" => Self::TargetGroup,
            "Child" => Self::Child,
            "Source" => Self::Source,
            _ => return Err(format!("invalid actor {s}")),
        })
    }
}
impl Parse for EventOp {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("OnSpawn", []) => Self::Spawn,
            ("OnCounterChanged", [a0]) => Self::CounterChanged(CounterId::parse(a0, i)?),
            ("OnHouseDefeated", []) => Self::HouseDefeated,
            ("OnHouseTagLost", [tag]) => Self::HouseTagLost(TagId::parse(tag, i)?),
            ("OnProducedFromFactory", []) => Self::ProducedFromFactory,
            ("OnReachTarget", []) => Self::ReachTarget,
            ("OnLanded", []) => Self::Landed,
            ("OnLandingBlocked", []) => Self::LandingBlocked,
            ("OnMotionTimeout", []) => Self::MotionTimeout,
            ("OnOrderAccepted", []) => Self::OrderAccepted,
            ("OnContact", []) => Self::Contact,
            ("OnCellEntered", []) => Self::CellEntered,
            ("OnCellContact", []) => Self::CellContact,
            ("OnOwnerChanged", []) => Self::OwnerChanged,
            ("OnFire", []) => Self::Fire,
            ("OnStatusExpired", [status]) => Self::StatusExpired(StatusId::parse(status, i)?),
            ("OnEnterContainer", []) => Self::EnterContainer,
            ("OnExitContainer", []) => Self::ExitContainer,
            ("OnPreTakeDamage", []) => Self::PreTakeDamage,
            ("OnPreArmorDamage", []) => Self::PreArmorDamage,
            ("OnPreFatalDamage", []) => Self::PreFatalDamage,
            ("OnPostHeal", []) => Self::PostHeal,
            ("OnPostTakeDamage", []) => Self::PostTakeDamage,
            ("OnPostDealDamage", []) => Self::PostDealDamage,
            ("OnDeath", []) => Self::Death,
            ("OnPeriodicTick", [a0]) => Self::PeriodicTick(i64::parse(a0, i)?),
            ("OnCustomSignal", [a0]) => Self::CustomSignal(EventId::parse(a0, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        validate_event(&result).map_err(str::to_owned)?;
        Ok(result)
    }
}
impl Parse for ConditionOp {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("Cond_Always", []) => Self::Always,
            ("Cond_FramePhase", [period, offset]) => Self::FramePhase {
                period: u32::parse(period, i)?,
                offset: u32::parse(offset, i)?,
            },
            ("Cond_Chance", [pct]) | ("Cond_Chance", [pct, _]) => {
                let pct = Fixed::parse(pct.strip_suffix('%').unwrap_or(pct), i)?.0;
                let salt = args.get(1).map_or(Ok(0), |salt| u64::parse(salt, i))?;
                Self::Chance { pct, salt }
            }
            ("Cond_LinkedSurface", [a, state]) => Self::LinkedSurface(
                ActorSelector::parse(a, i)?.entity_subject()?,
                bool::parse(state, i)?,
            ),
            ("Cond_OwnerBound", [a]) => {
                Self::OwnerBound(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Cond_OwnerLinksGTE", [a, n]) => Self::OwnerLinksGte(
                ActorSelector::parse(a, i)?.entity_subject()?,
                u16::parse(n, i)?,
            ),
            ("Cond_HitBy", [warhead]) => Self::HitBy(WarheadId::parse(warhead, i)?),
            ("Cond_InPassRange", [a, n]) => {
                Self::InPassRange(ActorSelector::parse(a, i)?, u16::parse(n, i)?)
            }
            ("Cond_OnLand", [a, lands @ ..]) if !lands.is_empty() => Self::OnLand(
                ActorSelector::parse(a, i)?.entity_subject()?,
                super::LandTypeMask::parse(&lands.join(","), i)?,
            ),
            ("Cond_OnLayer", [a, l]) => Self::OnLayer(
                ActorSelector::parse(a, i)?.entity_subject()?,
                AreaLayer::parse(l, i)?,
            ),
            ("Cond_ContentTag", [a, index, tag]) => Self::ContentTag(
                ActorSelector::parse(a, i)?.entity_subject()?,
                u16::parse(index, i)?,
                TagId::parse(tag, i)?,
            ),
            ("Cond_HasContents", [a]) => {
                Self::HasContents(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Cond_HasAttachments", [a]) => {
                Self::HasAttachments(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Cond_Contains", [a, b]) => Self::Contains(
                ActorSelector::parse(a, i)?.entity_subject()?,
                ActorSelector::parse(b, i)?.entity_subject()?,
            ),
            ("Cond_CanEnterContainer", [a, b]) => Self::CanEnterContainer(
                ActorSelector::parse(a, i)?.entity_subject()?,
                ActorSelector::parse(b, i)?.entity_subject()?,
            ),
            ("Cond_WeaponEngaged", [a]) => {
                Self::WeaponEngaged(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Cond_TransformFits", [a, t, contents]) => Self::TransformFits(
                ActorSelector::parse(a, i)?.entity_subject()?,
                TemplateId::parse(t, i)?,
                bool::parse(contents, i)?,
            ),
            ("Cond_NavigationIdle", [a]) => {
                Self::NavigationIdle(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Cond_EntityAlive", [a0]) => Self::EntityAlive(ActorSelector::parse(a0, i)?),
            ("Cond_HasStatus", [actor, status]) => {
                Self::HasStatus(ActorSelector::parse(actor, i)?, StatusId::parse(status, i)?)
            }
            ("Cond_SameAlliance", [a, b]) => {
                Self::SameAlliance(ActorSelector::parse(a, i)?, ActorSelector::parse(b, i)?)
            }
            ("Cond_SameOwner", [a, b]) => {
                Self::SameOwner(ActorSelector::parse(a, i)?, ActorSelector::parse(b, i)?)
            }
            ("Cond_TriggeredTimesGTE", [a, e, n]) => Self::TriggeredTimesGte(
                ActorSelector::parse(a, i)?,
                EventId::parse(e, i)?,
                i64::parse(n, i)?,
            ),
            ("Cond_HasTag", [a, tag]) => Self::HasTag {
                actor: ActorSelector::parse(a, i)?,
                tag: TagId::parse(tag, i)?,
                present: true,
            },
            ("Cond_HasTag", [a, tag, present]) => Self::HasTag {
                actor: ActorSelector::parse(a, i)?,
                tag: TagId::parse(tag, i)?,
                present: bool::parse(present, i)?,
            },
            (name @ ("Cond_ValueGT" | "Cond_ValueGTE" | "Cond_ValueLT"), [left, right]) => {
                Self::CompareValue {
                    left: ValueInput::parse(left, i)?,
                    right: ValueInput::parse(right, i)?,
                    comparison: match name {
                        "Cond_ValueGT" => CounterComparison::Greater,
                        "Cond_ValueGTE" => CounterComparison::GreaterOrEqual,
                        _ => CounterComparison::Less,
                    },
                }
            }
            ("Cond_OwnerHasEntityWithTag", [a0]) => {
                Self::OwnerHasEntityWithTag(TagId::parse(a0, i)?)
            }
            (_, []) if !s.contains('(') => Self::Ref(ConditionId::parse(s, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        validate_condition(&result).map_err(str::to_owned)?;
        Ok(result)
    }
}
impl Parse for EffectOp {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("Eff_RevealArea", [center, radius, duration, rest @ ..]) => {
                let radius = u16::parse(radius, i)?;
                let mut beneficiary = None;
                let mut if_hidden = None;
                for option in rest {
                    match option.split_once('=') {
                        Some(("Beneficiary", value)) if beneficiary.is_none() => {
                            beneficiary = Some(ActorSelector::parse(value.trim(), i)?)
                        }
                        Some(("IfHidden", value)) if if_hidden.is_none() => {
                            if_hidden = Some(bool::parse(value.trim(), i)?)
                        }
                        _ => return Err("invalid or duplicate RevealArea option".into()),
                    }
                }
                Self::RevealArea {
                    beneficiary,
                    if_hidden: if_hidden.unwrap_or(false),
                    center: CellSelector::parse(center, i)?,
                    radius,
                    duration_frames: u32::parse(duration, i)?,
                }
            }
            ("Eff_ShroudArea", [center, radius, relation]) => {
                let radius = u16::parse(radius, i)?;
                Self::ShroudArea {
                    center: CellSelector::parse(center, i)?,
                    radius,
                    relation: Relation::parse(relation, i)?,
                }
            }
            (kind @ ("Eff_SetSurfaceSpan" | "Eff_SetLinkedSurface"), [span, enabled, policy]) => {
                let enabled = bool::parse(enabled, i)?;
                let policy = match *policy {
                    "Reject" => OccupiedSurfacePolicy::Reject,
                    "Destroy" => OccupiedSurfacePolicy::Destroy,
                    _ => return Err("occupied surface policy must be Reject or Destroy".into()),
                };
                if kind == "Eff_SetSurfaceSpan" {
                    Self::SetSurfaceSpan(SurfaceSpanId::parse(span, i)?, enabled, policy)
                } else {
                    Self::SetLinkedSurface(
                        ActorSelector::parse(span, i)?.entity_subject()?,
                        enabled,
                        policy,
                    )
                }
            }
            ("Eff_SearchCells", [center, query, child]) => Self::SearchCells(
                CellSelector::parse(center, i)?,
                CellQueryId::parse(query, i)?,
                EffectId::parse(child, i)?,
            ),
            ("Eff_AddTileResource", [cell, resource, amount]) => {
                let amount = i64::parse(amount, i)?;
                Self::AddTileResource(
                    CellSelector::parse(cell, i)?,
                    TileResourceId::parse(resource, i)?,
                    amount,
                )
            }
            ("Eff_ReconcileSpan", [profile]) => {
                Self::ReconcileSpan(CellPlacementId::parse(profile, i)?)
            }
            ("Eff_ReleaseAirborne", [host, profile, lateral]) => {
                let offset = Fixed::parse(lateral, i)?.0;
                if !(0..=1_i64 << 32).contains(&offset) {
                    return Err("lateral offset must be in 0..1".into());
                }
                Self::ReleaseAirborne(
                    ActorSelector::parse(host, i)?,
                    LocomotorId::parse(profile, i)?,
                    offset,
                )
            }
            ("Eff_EmitAt", [actor, name, tail @ ..]) => {
                let a = ActorSelector::parse(actor, i)?;
                let (tail, from) = match tail.split_last() {
                    Some((arg, rest)) if arg.starts_with("From=") => {
                        (rest, Some(ActorSelector::parse(&arg[5..], i)?))
                    }
                    _ => (tail, None),
                };
                let (radius, tries, gap) =
                    match tail {
                        [] => (0, 1, 0),
                        [r, n, g] => (
                            r.parse::<u8>().map_err(|_| "expected scatter radius")?,
                            n.parse::<u8>().map_err(|_| "expected candidate count")?,
                            g.parse::<u8>().map_err(|_| "expected separation")?,
                        ),
                        _ => return Err(
                            "expected origin, template and optional radius, attempts, separation"
                                .into(),
                        ),
                    };
                Self::EmitAt(a, TemplateId::parse(name, i)?, radius, tries, gap, from)
            }
            ("Eff_SendFlight", [host]) => Self::SendFlight(TemplateId::parse(host, i)?, None, 0, 1),
            ("Eff_SendFlight", [host, child, n]) | ("Eff_SendFlight", [host, child, n, _]) => {
                let passes = args
                    .get(3)
                    .map(|v| u8::parse(v, i))
                    .transpose()?
                    .unwrap_or(1);
                if passes == 0 || passes == u8::MAX {
                    return Err("pass count must be 1..254".into());
                }
                let n = u16::parse(n, i)?;
                if !(1..=64).contains(&n) {
                    return Err("flight manifest requires 1..64 members".into());
                }
                Self::SendFlight(
                    TemplateId::parse(host, i)?,
                    Some(TemplateId::parse(child, i)?),
                    n,
                    passes,
                )
            }
            ("Eff_PlaceEntity", [profile]) => {
                Self::PlaceEntity(CellPlacementId::parse(profile, i)?)
            }
            ("Eff_ChooseWeighted", _) => {
                Self::ChooseWeighted(super::cell_placement::weighted(&args, i)?)
            }
            ("Eff_ApplyImpulse", [actor, origin, x, y, z, radial])
            | ("Eff_ApplyImpulse", [actor, origin, x, y, z, radial, _]) => Self::ApplyImpulse {
                actor: ActorSelector::parse(actor, i)?,
                origin: ActorSelector::parse(origin, i)?,
                vector: (
                    Fixed::parse(x, i)?.0,
                    Fixed::parse(y, i)?.0,
                    Fixed::parse(z, i)?.0,
                ),
                radial: Fixed::parse(radial, i)?.0,
                locomotor: args.get(6).map(|v| LocomotorId::parse(v, i)).transpose()?,
            },
            ("Eff_TransferTileCounter", [resource, actor, counter, factor])
            | ("Eff_TransferTileCounter", [resource, actor, counter, factor, _]) => {
                let factor = i64::parse(factor, i)?;
                let limit = args.get(4).map(|value| i64::parse(value, i)).transpose()?;
                Self::TransferTileCounter(
                    TileResourceId::parse(resource, i)?,
                    ActorSelector::parse(actor, i)?,
                    CounterId::parse(counter, i)?,
                    factor,
                    limit,
                )
            }
            ("Eff_ApplyStatus", [actor, status]) => {
                Self::ApplyStatus(ActorSelector::parse(actor, i)?, StatusId::parse(status, i)?)
            }
            ("Eff_RemoveStatus", [actor, status]) => {
                Self::RemoveStatus(ActorSelector::parse(actor, i)?, StatusId::parse(status, i)?)
            }
            ("Eff_EnterContainer", [a, b]) => {
                Self::EnterContainer(ActorSelector::parse(a, i)?, ActorSelector::parse(b, i)?)
            }
            ("Eff_ExitContainer", [a]) => Self::ExitContainer(ActorSelector::parse(a, i)?, false),
            ("Eff_ExitContainer", [a, mode]) if *mode == "Blocked=Stay" => {
                Self::ExitContainer(ActorSelector::parse(a, i)?, true)
            }
            ("Eff_AttachEntity", [a, b]) => {
                Self::AttachEntity(ActorSelector::parse(a, i)?, ActorSelector::parse(b, i)?)
            }
            ("Eff_LinkEntities", [a, b, link]) => Self::LinkEntities(
                ActorSelector::parse(a, i)?,
                ActorSelector::parse(b, i)?,
                DataLinkId::parse(link, i)?,
            ),
            ("Eff_DetachEntity", [a]) => Self::DetachEntity(ActorSelector::parse(a, i)?),
            ("Eff_PlaceBlueprint", [a]) => Self::PlaceBlueprint(ActorSelector::parse(a, i)?),
            ("Eff_PlaceBlueprintAt", [actor, destination]) => Self::PlaceBlueprintAt(
                ActorSelector::parse(actor, i)?,
                DestinationSelector::parse(destination, i)?,
            ),
            ("Eff_DefeatHouse", [actor]) => Self::DefeatHouse(ActorSelector::parse(actor, i)?),
            ("Eff_VictoryHouse", [actor]) => Self::VictoryHouse(ActorSelector::parse(actor, i)?),
            ("Eff_RecordOwner", [a]) => Self::RecordOwner(ActorSelector::parse(a, i)?),
            ("Eff_BindOwner", [target, source, policy]) => {
                let replace = *policy == "Replace";
                let n = if replace { 1 } else { u16::parse(policy, i)? };
                if n == 0 {
                    return Err("owner capacity must be positive".into());
                }
                Self::BindOwner(
                    ActorSelector::parse(target, i)?.entity_subject()?,
                    ActorSelector::parse(source, i)?.entity_subject()?,
                    n,
                    replace,
                )
            }
            ("Eff_ReleaseOwners", [a]) => {
                Self::ReleaseOwners(ActorSelector::parse(a, i)?.entity_subject()?)
            }
            ("Eff_ClaimOwner", [a, b]) => Self::ClaimOwner(
                ActorSelector::parse(a, i)?.entity_subject()?,
                ActorSelector::parse(b, i)?,
            ),
            ("Eff_TransferOwner", [a, b]) => {
                let entity = ActorSelector::parse(a, i)?;
                if let Some(tag) = b.strip_prefix("HouseTag=") {
                    Self::TransferToTaggedHouse(entity.entity_subject()?, TagId::parse(tag, i)?)
                } else {
                    Self::TransferOwner(entity, ActorSelector::parse(b, i)?)
                }
            }
            ("Eff_RestoreOwner", [a]) => Self::RestoreOwner(ActorSelector::parse(a, i)?),
            ("Eff_TransformEntity", [actor, template, options @ ..]) => {
                let mut inherit = TransformInherit::NONE;
                let mut offset = (0, 0);
                let (mut seen_inherit, mut seen_offset) = (false, false);
                let mut options = options.iter();
                while let Some(option) = options.next() {
                    let (key, value) = option
                        .split_once('=')
                        .ok_or("expected TransformEntity option")?;
                    match key.trim() {
                        "Inherit" if !seen_inherit => {
                            for part in value.split('|') {
                                let flag = match part.trim() {
                                    "HealthRatio" => TransformInherit::LIFE_RATIO,
                                    "Contents" => TransformInherit::CONTENTS,
                                    "TargetCell" => TransformInherit::TARGET_CELL,
                                    "InPlace" => TransformInherit::IN_PLACE,
                                    _ => {
                                        return Err(
                                            "expected HealthRatio, Contents, TargetCell or InPlace"
                                                .into(),
                                        );
                                    }
                                };
                                if inherit.contains(flag) {
                                    return Err("duplicate TransformEntity inheritance".into());
                                }
                                inherit.0 |= flag.0;
                            }
                            seen_inherit = true;
                        }
                        "Counter" if inherit.1.is_none() => {
                            inherit.1 = Some(CounterId::parse(value.trim(), i)?)
                        }
                        "Offset" if !seen_offset => {
                            let y = options.next().ok_or("Offset requires two coordinates")?;
                            offset = (i32::parse(value, i)?, i32::parse(y, i)?);
                            if !valid_transform_offset(offset) {
                                return Err(format!(
                                    "Offset coordinates must be between -{MAX_TRANSFORM_OFFSET} and {MAX_TRANSFORM_OFFSET}"
                                ));
                            }
                            seen_offset = true;
                        }
                        _ => return Err("invalid or duplicate TransformEntity option".into()),
                    }
                }
                Self::TransformEntity(
                    ActorSelector::parse(actor, i)?,
                    TemplateId::parse(template, i)?,
                    inherit,
                    offset,
                )
            }
            ("Eff_VisitOwned", [a, t, e]) => Self::VisitOwned(
                ActorSelector::parse(a, i)?,
                TagId::parse(t, i)?,
                EffectId::parse(e, i)?,
            ),
            ("Eff_ExploreMap", [a, explored]) => {
                Self::ExploreMap(ActorSelector::parse(a, i)?, bool::parse(explored, i)?)
            }
            ("Eff_SetMapSight", [a, present]) => {
                Self::SetMapSight(ActorSelector::parse(a, i)?, bool::parse(present, i)?)
            }
            ("Eff_SetMapShroud", [a, radius, present]) => Self::SetMapShroud(
                ActorSelector::parse(a, i)?,
                u16::parse(radius, i)?,
                bool::parse(present, i)?,
            ),
            ("Eff_VisitContents", [actor, child]) => {
                Self::VisitContents(ActorSelector::parse(actor, i)?, EffectId::parse(child, i)?)
            }
            ("Eff_VisitAttachmentHost", [actor, child]) => Self::VisitAttachmentHost(
                ActorSelector::parse(actor, i)?,
                EffectId::parse(child, i)?,
            ),
            ("Eff_VisitAttachments", [actor, child]) => {
                Self::VisitAttachments(ActorSelector::parse(actor, i)?, EffectId::parse(child, i)?)
            }
            ("Eff_VisitLinks", [actor, link, child]) => Self::VisitLinks(
                ActorSelector::parse(actor, i)?,
                DataLinkId::parse(link, i)?,
                EffectId::parse(child, i)?,
            ),
            ("Eff_Distribute", [actor, area, contact, radius, child]) => {
                let origin = area_origin(actor, i)?;
                let radius = u8::parse(radius, i)?;

                Self::Distribute(
                    origin,
                    SearchAreaId::parse(area, i)?,
                    SearchAreaId::parse(contact, i)?,
                    radius,
                    EffectId::parse(child, i)?,
                )
            }
            ("Eff_SearchArea", [actor, area, child]) => Self::SearchArea(
                area_origin(actor, i)?,
                SearchAreaId::parse(area, i)?,
                EffectId::parse(child, i)?,
            ),
            ("Eff_AddCounter", [a, c, d]) => Self::AddCounter {
                actor: ActorSelector::parse(a, i)?,
                counter: CounterId::parse(c, i)?,
                delta: ValueInput::parse(d, i)?,
            },
            ("Eff_SetTag", [a, tag, present]) => Self::SetTag {
                actor: ActorSelector::parse(a, i)?,
                tag: TagId::parse(tag, i)?,
                present: bool::parse(present, i)?,
            },
            ("Eff_SetCounter", [a0, a1, a2]) => Self::SetCounter(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                ValueInput::parse(a2, i)?,
            ),
            ("Eff_ResetCounter", [a0, a1]) => {
                Self::ResetCounter(ActorSelector::parse(a0, i)?, CounterId::parse(a1, i)?)
            }
            ("Eff_TransferCounterScaled", [a0, a1, a2, a3, factor, options @ ..]) => {
                transfer::parse([a0, a1, a2, a3, factor], options, i)?
            }
            ("Eff_SetDamage", [v]) => Self::SetDamage(ValueInput::parse(v, i)?),
            ("Eff_EnqueueAbility", [a0, a1]) => {
                Self::EnqueueAbility(ActorSelector::parse(a0, i)?, AbilityId::parse(a1, i)?)
            }
            ("Eff_Heal", [actor, value]) => Self::Heal(
                ActorSelector::parse(actor, i)?,
                ValueInput::parse(value, i)?,
            ),
            ("Eff_DealDamage", [actor, amount, options @ ..]) => {
                let (warhead, source) = damage_options(options, i)?;
                Self::DealDamage(
                    ActorSelector::parse(actor, i)?,
                    ValueInput::parse(amount, i)?,
                    warhead,
                    source,
                )
            }
            ("Eff_AddField", [actor, id, level, ..]) if args.len() <= 4 => Self::AddField(
                if actor.trim() == "FootprintCenter" {
                    CellSelector::Actor(ActorSelector::FootprintCenter)
                } else {
                    CellSelector::parse(actor, i)?
                },
                CellFieldId::parse(id, i)?,
                ValueInput::parse(level, i)?,
                args.get(3)
                    .map(|r| u16::parse(r, i))
                    .transpose()?
                    .unwrap_or(0),
            ),
            ("Eff_ApplyTileEffect", [a, tile]) => {
                Self::ApplyTileEffect(CellSelector::parse(a, i)?, TileEffectId::parse(tile, i)?)
            }
            ("Eff_PreventDeath", []) => Self::PreventDeath,
            ("Eff_DestroyEntity", [actor]) => Self::DestroyEntity(ActorSelector::parse(actor, i)?),
            ("Eff_MoveTo", [a0, a1]) => Self::MoveTo(
                ActorSelector::parse(a0, i)?,
                DestinationSelector::parse(a1, i)?,
            ),
            ("Eff_Relocate", [actor, destination, options @ ..]) => Self::Relocate(
                ActorSelector::parse(actor, i)?,
                DestinationSelector::parse(destination, i)?,
                match options {
                    [] => RelocationMode::Atomic,
                    ["Available"] => RelocationMode::Available,
                    _ => return Err("expected optional Available relocation policy".into()),
                },
            ),
            ("Eff_SpawnEntity", [a0]) => Self::SpawnEntity(TemplateId::parse(a0, i)?),
            ("Eff_SignalAfter", [a0, a1, a2]) => Self::SignalAfter(
                ActorSelector::parse(a0, i)?,
                EventId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Eff_SignalAfterIf", [a0, a1, a2, a3]) => Self::SignalAfterIf(
                ActorSelector::parse(a0, i)?,
                EventId::parse(a1, i)?,
                i64::parse(a2, i)?,
                ConditionId::parse(a3, i)?,
            ),
            ("Eff_ResetTimer", [a, e, n]) => Self::ResetTimer(
                ActorSelector::parse(a, i)?,
                EventId::parse(e, i)?,
                i64::parse(n, i)?,
            ),
            ("Eff_SetTimerPaused", [a, e, p]) => Self::SetTimerPaused(
                ActorSelector::parse(a, i)?,
                EventId::parse(e, i)?,
                bool::parse(p, i)?,
            ),
            ("Eff_CancelTimer", [a, e]) => {
                Self::CancelTimer(ActorSelector::parse(a, i)?, EventId::parse(e, i)?)
            }
            ("Eff_AddTimerDuration", [a, e, n]) => Self::AddTimerDuration(
                ActorSelector::parse(a, i)?,
                EventId::parse(e, i)?,
                i64::parse(n, i)?,
            ),
            ("Eff_SetModifier", [a, source, kind, factor]) => Self::SetModifier(
                ActorSelector::parse(a, i)?,
                ActorSelector::parse(source, i)?,
                ModifierKind::parse(kind, i)?,
                match i.resolve(super::Kind::ValueExpr, factor) {
                    Some(id) => crate::ModifierFactor::Expr(crate::ValueExprId(id)),
                    None => crate::ModifierFactor::Fixed(super::parse::Fixed::parse(factor, i)?.0),
                },
            ),
            ("Eff_RemoveModifier", [a, source, kind]) => Self::RemoveModifier(
                ActorSelector::parse(a, i)?,
                ActorSelector::parse(source, i)?,
                ModifierKind::parse(kind, i)?,
            ),
            (_, []) if !s.contains('(') => Self::Ref(EffectId::parse(s, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        validate_effect(&result).map_err(str::to_owned)?;
        Ok(result)
    }
}

pub(super) fn validate_event(op: &EventOp) -> Result<(), &'static str> {
    if matches!(op, EventOp::PeriodicTick(n) if *n <= 0) {
        return Err("OnPeriodicTick interval must be positive");
    }
    Ok(())
}

pub(super) fn validate_condition(op: &ConditionOp) -> Result<(), &'static str> {
    if matches!(op, ConditionOp::FramePhase {period,offset} if offset>=period) {
        return Err("Cond_FramePhase expects 0 <= offset < period");
    }
    if matches!(op, ConditionOp::Chance { pct, .. } if !(0..=(100_i64 << 32)).contains(pct)) {
        return Err("Cond_Chance percentage must be between 0 and 100");
    }
    Ok(())
}

pub(super) fn validate_effect(op: &EffectOp) -> Result<(), &'static str> {
    if let EffectOp::Distribute(origin, _, _, radius, _) = op
        && (!matches!(
            origin,
            ActorSelector::Self_
                | ActorSelector::Target
                | ActorSelector::TargetCell
                | ActorSelector::Source
                | ActorSelector::FootprintCenter
        ) || *radius > 64)
    {
        return Err("invalid Eff_Distribute origin or radius (0..64)");
    }
    if matches!(op, EffectOp::SignalAfter(_, _, delay) | EffectOp::SignalAfterIf(_, _, delay, _) | EffectOp::ResetTimer(_, _, delay) | EffectOp::AddTimerDuration(_, _, delay) if *delay <= 0)
    {
        return Err("scheduled signal delay must be positive");
    }
    if matches!(op, EffectOp::SetModifier(_, _, _, crate::ModifierFactor::Fixed(factor)) if *factor < 0)
    {
        return Err("modifier factor must be nonnegative");
    }
    match op {
        EffectOp::RevealArea {
            beneficiary: Some(actor),
            ..
        } if !matches!(
            actor,
            ActorSelector::Self_
                | ActorSelector::Source
                | ActorSelector::Target
                | ActorSelector::Child
        ) =>
        {
            return Err("RevealArea beneficiary must select an entity");
        }
        EffectOp::RevealArea { radius, .. } if *radius > 64 => {
            return Err("RevealArea radius must be between 0 and 64");
        }
        EffectOp::ShroudArea { radius, .. } if *radius > 64 => {
            return Err("ShroudArea radius must be between 0 and 64");
        }
        EffectOp::SetMapShroud(_, radius, _) if *radius > 64 => {
            return Err("SetMapShroud radius must be between 0 and 64");
        }
        EffectOp::AddField(CellSelector::Actor(actor), ..)
            if *actor != ActorSelector::FootprintCenter && actor.entity_subject().is_err() =>
        {
            return Err("field origin must be an entity, FootprintCenter or TargetCell");
        }
        EffectOp::AddField(_, _, _, radius) if *radius > 64 => {
            return Err("field radius exceeds 64");
        }
        EffectOp::AddField(_, _, ValueInput::Integer(v), _) if !(1..=65535).contains(v) => {
            return Err("invalid field level");
        }
        EffectOp::AddTileResource(_, _, amount) if *amount <= 0 => {
            return Err("tile resource amount must be positive");
        }
        EffectOp::TransferTileCounter(_, _, _, factor, limit)
            if *factor <= 0 || limit.is_some_and(|n| n < 0) =>
        {
            return Err("tile transfer Factor must be positive and Limit nonnegative");
        }
        EffectOp::TransferCounterScaled(_, _, _, _, factor, _) if *factor <= 0 => {
            return Err("transfer factor must be positive");
        }
        EffectOp::TransferCounterScaled(
            _,
            _,
            _,
            _,
            _,
            TransferTerms {
                limit: Some(limit), ..
            },
        ) if *limit <= 0 => {
            return Err("transfer Limit must be positive");
        }
        _ => {}
    }
    Ok(())
}

fn damage_options(
    options: &[&str],
    index: &mut Index,
) -> Result<(Option<WarheadId>, Option<ActorSelector>), String> {
    let (mut warhead, mut source) = (None, None);
    for option in options {
        let (name, value) = option
            .split_once('=')
            .ok_or("expected named Warhead= or Source= argument")?;
        match name.trim() {
            "Warhead" if warhead.is_none() => warhead = Some(WarheadId::parse(value, index)?),
            "Source" if source.is_none() => source = Some(ActorSelector::parse(value, index)?),
            _ => return Err(format!("unknown or duplicate damage option {name}")),
        }
    }
    Ok((warhead, source))
}

impl Parse for SourceOp {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("PublicTimer", [signal, stock]) => {
                Self::PublicTimer(EventId::parse(signal, i)?, CounterId::parse(stock, i)?)
            }
            ("EntityCounter", [a0]) => Self::EntityCounter(CounterId::parse(a0, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        Ok(result)
    }
}
