// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::parse::{Index, Parse, call};
use super::typed::*;
use crate::{CounterId, TagId, TemplateId};

impl Parse for ModifierKind {
    fn parse(s: &str, _: &Index) -> Result<Self, String> {
        match s.trim() {
            "WeaponDamage" => Ok(Self::WeaponDamage),
            "DamageTaken" => Ok(Self::DamageTaken),
            "MoveSpeed" => Ok(Self::MoveSpeed),
            "AttackSpeed" => Ok(Self::AttackSpeed),
            "Range" => Ok(Self::Range),
            _ => Err(format!("invalid modifier kind {s}")),
        }
    }
}

impl Parse for ActorSelector {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        Ok(match s.trim() {
            "Self" => Self::Self_,
            "Target" => Self::Target,
            "Actor" => Self::Actor,
            "OwnerHouse" => Self::OwnerHouse,
            "CasterHouse" => Self::CasterHouse,
            "OwnerAlliance" => Self::OwnerAlliance,
            "OwnerSide" => Self::OwnerSide,
            "Global" => Self::Global,
            "TargetGroup" => Self::TargetGroup,
            "Child" => Self::Child,
            "Source" => Self::Source,
            _ => {
                let (name, args) = call(s)?;
                match (name, args.as_slice()) {
                    ("OwnerFactory", [tag]) => Self::OwnerFactory(TagId::parse(tag, i)?),
                    _ => return Err(format!("invalid actor {s}")),
                }
            }
        })
    }
}
impl Parse for EventOp {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("OnSpawn", []) => Self::Spawn,
            ("OnCounterChanged", [a0]) => Self::CounterChanged(CounterId::parse(a0, i)?),
            ("OnProducedFromFactory", []) => Self::ProducedFromFactory,
            ("OnReachTarget", []) => Self::ReachTarget,
            ("OnEntityEnterArea", []) => Self::EntityEnterArea,
            ("OnPreTakeDamage", []) => Self::PreTakeDamage,
            ("OnPreArmorDamage", []) => Self::PreArmorDamage,
            ("OnPreFatalDamage", []) => Self::PreFatalDamage,
            ("OnPostTakeDamage", []) => Self::PostTakeDamage,
            ("OnPostDealDamage", []) => Self::PostDealDamage,
            ("OnDeath", []) => Self::Death,
            ("OnPeriodicTick", [a0]) => Self::PeriodicTick(i64::parse(a0, i)?),
            ("OnCustomSignal", [a0]) => Self::CustomSignal(EventId::parse(a0, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        if matches!(result, Self::PeriodicTick(n) if n <= 0) {
            return Err("OnPeriodicTick interval must be positive".into());
        }
        Ok(result)
    }
}
impl Parse for ConditionOp {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("Cond_Always", []) => Self::Always,
            ("Cond_EntityAlive", [a0]) => Self::EntityAlive(ActorSelector::parse(a0, i)?),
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
            (name @ ("Cond_CounterGT" | "Cond_CounterGTE" | "Cond_CounterLT"), [a, c, v]) => {
                Self::CompareCounter {
                    actor: ActorSelector::parse(a, i)?,
                    counter: CounterId::parse(c, i)?,
                    comparison: match name {
                        "Cond_CounterGT" => CounterComparison::Greater,
                        "Cond_CounterGTE" => CounterComparison::GreaterOrEqual,
                        _ => CounterComparison::Less,
                    },
                    value: i64::parse(v, i)?,
                }
            }
            (name @ ("Cond_ValueGT" | "Cond_ValueGTE" | "Cond_ValueLT"), [left, right]) => {
                Self::CompareValue {
                    left: ValueExprId::parse(left, i)?,
                    right: ValueExprId::parse(right, i)?,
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
        Ok(result)
    }
}
impl Parse for EffectOp {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("Eff_ApplyStatus", [actor, status]) => {
                Self::ApplyStatus(ActorSelector::parse(actor, i)?, StatusId::parse(status, i)?)
            }
            ("Eff_RemoveStatus", [actor, status]) => {
                Self::RemoveStatus(ActorSelector::parse(actor, i)?, StatusId::parse(status, i)?)
            }
            ("Eff_SearchArea", [actor, area, child]) => Self::SearchArea(
                ActorSelector::parse(actor, i)?,
                SearchAreaId::parse(area, i)?,
                EffectId::parse(child, i)?,
            ),
            ("Eff_AddCounter", [a, c, d]) => Self::AddCounter {
                actor: ActorSelector::parse(a, i)?,
                counter: CounterId::parse(c, i)?,
                delta: i64::parse(d, i)?,
            },
            ("Eff_SetTag", [a, tag, present]) => Self::SetTag {
                actor: ActorSelector::parse(a, i)?,
                tag: TagId::parse(tag, i)?,
                present: bool::parse(present, i)?,
            },
            ("Eff_SetCounter", [a0, a1, a2]) => Self::SetCounter(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Eff_ResetCounter", [a0, a1]) => {
                Self::ResetCounter(ActorSelector::parse(a0, i)?, CounterId::parse(a1, i)?)
            }
            ("Eff_TransferCounterScaled", [a0, a1, a2, a3, a4]) => Self::TransferCounterScaled(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                ActorSelector::parse(a2, i)?,
                CounterId::parse(a3, i)?,
                i64::parse(a4, i)?,
            ),
            ("Eff_InterceptDamageToCounter", [a0, a1]) => Self::InterceptDamageToCounter(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
            ),
            ("Eff_RedirectDamageToCounter", [a, counter, armor, cap, penetration, overflow]) => {
                let cap = i64::parse(cap, i)?;
                let penetration_fixed = super::parse::Fixed::parse(penetration, i)?.0;
                if cap < 0
                    || !(0..=(1_i64 << 32)).contains(&penetration_fixed)
                    || !unit_interval(penetration)
                {
                    return Err(
                        "damage redirect cap must be nonnegative and penetration between 0 and 1"
                            .into(),
                    );
                }
                let overflow = match *overflow {
                    "Spill" => DamageOverflow::Spill,
                    "Discard" => DamageOverflow::Discard,
                    _ => return Err(format!("invalid damage overflow {overflow}")),
                };
                Self::RedirectDamageToCounter(
                    ActorSelector::parse(a, i)?,
                    CounterId::parse(counter, i)?,
                    ArmorId::parse(armor, i)?,
                    cap,
                    penetration_fixed,
                    overflow,
                )
            }
            ("Eff_AddCounterValue", [a, c, v]) => Self::AddCounterValue(
                ActorSelector::parse(a, i)?,
                CounterId::parse(c, i)?,
                ValueExprId::parse(v, i)?,
            ),
            ("Eff_SetDamage", [v]) => Self::SetDamage(ValueExprId::parse(v, i)?),
            ("Eff_ApplyTagDuration", [a0, a1, a2]) => Self::ApplyTagDuration(
                ActorSelector::parse(a0, i)?,
                TagId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Eff_EnqueueAbility", [a0, a1]) => {
                Self::EnqueueAbility(ActorSelector::parse(a0, i)?, AbilityId::parse(a1, i)?)
            }
            ("Eff_ModifyWeaponDamage", [actor, delta]) => Self::SetModifier(
                ActorSelector::parse(actor, i)?,
                ActorSelector::Source,
                ModifierKind::WeaponDamage,
                super::parse::Fixed::parse(delta, i)?
                    .0
                    .checked_add(1_i64 << 32)
                    .ok_or("modifier factor overflow")?,
            ),
            ("Eff_NotifyHouseEntitiesWithTag", [a0, a1, a2]) => Self::NotifyHouseEntitiesWithTag(
                ActorSelector::parse(a0, i)?,
                TagId::parse(a1, i)?,
                EventId::parse(a2, i)?,
            ),
            ("Eff_EnqueueFreeProduction", [a0, a1]) => {
                Self::EnqueueFreeProduction(ActorSelector::parse(a0, i)?, AbilityId::parse(a1, i)?)
            }
            ("Eff_Heal", [actor, value]) => Self::Heal(
                ActorSelector::parse(actor, i)?,
                ValueExprId::parse(value, i)?,
            ),
            ("Eff_DealDamage", [a0, a1]) => {
                Self::DealDamage(ActorSelector::parse(a0, i)?, i64::parse(a1, i)?, None)
            }
            ("Eff_DealDamage", [a0, a1, warhead]) => Self::DealDamage(
                ActorSelector::parse(a0, i)?,
                i64::parse(a1, i)?,
                Some(WarheadId::parse(warhead, i)?),
            ),
            ("Eff_DealDamageValue", [a, v]) => Self::DealDamageValue(
                ActorSelector::parse(a, i)?,
                ValueExprId::parse(v, i)?,
                None,
                None,
            ),
            ("Eff_DealDamageValue", [a, v, w]) => Self::DealDamageValue(
                ActorSelector::parse(a, i)?,
                ValueExprId::parse(v, i)?,
                Some(WarheadId::parse(w, i)?),
                None,
            ),
            ("Eff_DealDamageValue", [a, v, w, source]) => Self::DealDamageValue(
                ActorSelector::parse(a, i)?,
                ValueExprId::parse(v, i)?,
                if *w == "None" {
                    None
                } else {
                    Some(WarheadId::parse(w, i)?)
                },
                Some(ActorSelector::parse(source, i)?),
            ),
            ("Eff_ApplyTileEffect", [a, tile]) => {
                Self::ApplyTileEffect(ActorSelector::parse(a, i)?, TileEffectId::parse(tile, i)?)
            }
            ("Eff_PreventDeath", []) => Self::PreventDeath,
            ("Eff_DestroySelf", []) => Self::DestroySelf,
            ("Eff_DestroyEntity", [actor]) => Self::DestroyEntity(ActorSelector::parse(actor, i)?),
            ("Eff_RefundCostIfAny", []) => Self::RefundCostIfAny,
            ("Eff_RelocateGroup", [a0, a1]) => {
                Self::RelocateGroup(ActorSelector::parse(a0, i)?, ActorSelector::parse(a1, i)?)
            }
            ("Eff_MoveTo", [a0, a1]) => Self::MoveTo(
                ActorSelector::parse(a0, i)?,
                DestinationSelector::parse(a1, i)?,
            ),
            ("Eff_PlayAnimation", [a0, a1]) => {
                Self::PlayAnimation(ActorSelector::parse(a0, i)?, TagId::parse(a1, i)?)
            }
            ("Eff_GrantUiButton", [a0, a1]) => {
                Self::GrantUiButton(ActorSelector::parse(a0, i)?, UiButtonId::parse(a1, i)?)
            }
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
                super::parse::Fixed::parse(factor, i)?.0,
            ),
            ("Eff_RemoveModifier", [a, source, kind]) => Self::RemoveModifier(
                ActorSelector::parse(a, i)?,
                ActorSelector::parse(source, i)?,
                ModifierKind::parse(kind, i)?,
            ),
            (_, []) if !s.contains('(') => Self::Ref(EffectId::parse(s, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        if matches!(result, Self::SignalAfter(_, _, delay) | Self::SignalAfterIf(_, _, delay, _) | Self::ResetTimer(_, _, delay) | Self::AddTimerDuration(_, _, delay) if delay <= 0)
        {
            return Err("scheduled signal delay must be positive".into());
        }
        if matches!(result, Self::SetModifier(_, _, _, factor) if factor < 0) {
            return Err("modifier factor must be nonnegative".into());
        }
        Ok(result)
    }
}

// Check the authored decimal as well as the quantized value: an out-of-range
// fraction must not become valid merely because Q32.32 truncates it to 0 or 1.
fn unit_interval(s: &str) -> bool {
    let s = s.trim();
    let (number, percent) = s.strip_suffix('%').map_or((s, false), |v| (v, true));
    let (negative, number) = number
        .strip_prefix('-')
        .map_or((false, number.strip_prefix('+').unwrap_or(number)), |v| {
            (true, v)
        });
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0');
    let nonzero_fraction = fraction.bytes().any(|c| c != b'0');
    if negative && (!whole.is_empty() || nonzero_fraction) {
        return false;
    }
    let limit = if percent { "100" } else { "1" };
    whole.len() < limit.len()
        || (whole.len() == limit.len() && (whole < limit || (whole == limit && !nonzero_fraction)))
}

impl Parse for FilterOp {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("Filter_HasTag", [a0]) => Self::HasTag(TagId::parse(a0, i)?),
            (_, []) if !s.contains('(') => Self::Ref(FilterId::parse(s, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        Ok(result)
    }
}
impl Parse for SourceOp {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("EntityCounter", [a0]) => Self::EntityCounter(CounterId::parse(a0, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        Ok(result)
    }
}
