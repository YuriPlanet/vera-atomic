use super::parse::{Index, Parse, call};
use super::typed::*;
use crate::{CounterId, Scope, TagId, TemplateId};

impl Parse for ActorSelector {
    fn parse(s: &str, i: &Index) -> Result<Self, String> {
        Ok(match s.trim() {
            "Self" => Self::Self_,
            "Target" => Self::Target,
            "Actor" => Self::Actor,
            "OwnerHouse" => Self::OwnerHouse,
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
            ("Spawn", []) => Self::Spawn,
            ("OnSpawn", []) => Self::Spawn,
            ("CounterChanged", [a0]) => Self::CounterChanged(CounterId::parse(a0, i)?),
            ("OnCounterChanged", [a0]) => Self::CounterChanged(CounterId::parse(a0, i)?),
            ("OnProducedFromFactory", []) => Self::ProducedFromFactory,
            ("OnReachTarget", []) => Self::ReachTarget,
            ("OnEntityEnterArea", []) => Self::EntityEnterArea,
            ("OnPreTakeDamage", []) => Self::PreTakeDamage,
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
            ("Cond_HasTag", [a0, a1]) => {
                Self::HasActorTag(ActorSelector::parse(a0, i)?, TagId::parse(a1, i)?)
            }
            ("Cond_ActorCounterGT", [a0, a1]) => {
                Self::ActorCounterGt(CounterId::parse(a0, i)?, i64::parse(a1, i)?)
            }
            ("Cond_CounterGT", [a0, a1, a2]) => Self::CounterGt(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Cond_CounterLT", [a0, a1, a2]) => Self::CounterLt(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Cond_CounterGTE", [a0, a1, a2]) => Self::CounterGte(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Cond_OwnerHasEntityWithTag", [a0]) => {
                Self::OwnerHasEntityWithTag(TagId::parse(a0, i)?)
            }
            ("HasTag", [a, b, c]) => Self::HasTag {
                scope: Scope::parse(a, i)?,
                tag: TagId::parse(b, i)?,
                present: bool::parse(c, i)?,
            },
            ("CounterAtLeast", [a, b]) => Self::CounterAtLeast {
                counter: CounterId::parse(a, i)?,
                value: i64::parse(b, i)?,
            },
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
            ("Eff_AddCounter", [a0, a1, a2]) => Self::AddActorCounter(
                ActorSelector::parse(a0, i)?,
                CounterId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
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
            ("Eff_ApplyTagDuration", [a0, a1, a2]) => Self::ApplyTagDuration(
                ActorSelector::parse(a0, i)?,
                TagId::parse(a1, i)?,
                i64::parse(a2, i)?,
            ),
            ("Eff_EnqueueAbility", [a0, a1]) => {
                Self::EnqueueAbility(ActorSelector::parse(a0, i)?, AbilityId::parse(a1, i)?)
            }
            ("Eff_AddTag", [a0, a1]) => {
                Self::AddTag(ActorSelector::parse(a0, i)?, TagId::parse(a1, i)?)
            }
            ("Eff_ModifyWeaponDamage", [a0, a1]) => Self::ModifyWeaponDamage(
                ActorSelector::parse(a0, i)?,
                super::parse::Fixed::parse(a1, i)?.0,
            ),
            ("Eff_NotifyHouseEntitiesWithTag", [a0, a1, a2]) => Self::NotifyHouseEntitiesWithTag(
                ActorSelector::parse(a0, i)?,
                TagId::parse(a1, i)?,
                EventId::parse(a2, i)?,
            ),
            ("Eff_EnqueueFreeProduction", [a0, a1]) => {
                Self::EnqueueFreeProduction(ActorSelector::parse(a0, i)?, AbilityId::parse(a1, i)?)
            }
            ("Eff_DealDamage", [a0, a1]) => {
                Self::DealDamage(ActorSelector::parse(a0, i)?, i64::parse(a1, i)?)
            }
            ("Eff_DestroySelf", []) => Self::DestroySelf,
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
            ("SetTag", [a, b, c]) => Self::SetTag {
                scope: Scope::parse(a, i)?,
                tag: TagId::parse(b, i)?,
                present: bool::parse(c, i)?,
            },
            ("AddCounter", [a, b]) => Self::AddCounter {
                counter: CounterId::parse(a, i)?,
                delta: i64::parse(b, i)?,
            },
            (_, []) if !s.contains('(') => Self::Ref(EffectId::parse(s, i)?),
            _ => return Err(format!("unknown operation or invalid arguments: {s}")),
        };
        Ok(result)
    }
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
