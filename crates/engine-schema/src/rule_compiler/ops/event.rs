// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{ReceiptStage, WatchDef, parse::Reader};
use super::*;

impl Parse for EventOp {
    fn parse(s: &str, i: &mut Index) -> Result<Self, String> {
        let (name, args) = call(s)?;
        let result = match (name, args.as_slice()) {
            ("OnSpawn", []) => Self::Spawn,
            ("OnReceipt", [id, stage]) => {
                Self::Receipt(EventId::parse(id, i)?, ReceiptStage::parse(stage, i)?)
            }
            ("OnCounterChanged", [a0]) => Self::CounterChanged(CounterId::parse(a0, i)?),
            ("OnHouseDefeated", []) => Self::HouseDefeated,
            ("OnHouseTagChanged", [tag, edge]) => {
                Self::HouseTagChanged(TagId::parse(tag, i)?, crate::HouseTagEdge::parse(edge, i)?)
            }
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
            ("OnSustain", [a]) => Self::Sustain(AbilityId::parse(a, i)?),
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

#[derive(PartialEq)]
enum Subscription {
    Watch,
    Other(EventOp),
}

impl Parse for Subscription {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "OnWatch" => Ok(Self::Watch),
            _ => EventOp::parse(s, index).map(Self::Other),
        }
    }
}

fn read_event(reader: &mut Reader<'_>) -> EventOp {
    match reader.required("Event") {
        Some(Subscription::Watch) => EventOp::Watch(WatchDef::read(reader)),
        Some(Subscription::Other(event)) => event,
        None => EventOp::Spawn,
    }
}

impl EventDef {
    pub(in super::super) fn read(r: &mut Reader<'_>) -> Self {
        let event = read_event(r);
        let conditions = r.optional("Condition").unwrap_or_default();
        let effects = r.optional("Effect").unwrap_or_default();
        let global = r.optional("Global").unwrap_or(false);
        let order = r.optional("Order");
        if order.is_some()
            && !matches!(
                event,
                EventOp::PreArmorDamage | EventOp::PreTakeDamage | EventOp::PreFatalDamage
            )
        {
            r.report(
                &r.section.fields["Order"],
                "Order requires a synchronous damage hook",
            );
        }
        Self {
            event,
            order,
            conditions,
            effects,
            templates: Vec::new(),
            global,
        }
    }
}
