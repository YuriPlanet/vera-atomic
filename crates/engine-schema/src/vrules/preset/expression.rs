// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Recognize unambiguous ID positions within the existing call syntax.
use super::{Part, normalize::tokenize};
use crate::rule_compiler::parse::{call, list};

#[derive(Clone, Copy)]
enum Role {
    Literal,
    Reference,
    ValueInput,
    DamageOption,
    Expression,
}

fn role(name: &str, position: usize) -> Role {
    use Role::{DamageOption as D, Expression as E, Literal as L, Reference as R, ValueInput as V};
    match (name, position) {
        ("Cond_HitBy" | "Cond_OwnerHasEntityWithTag" | "OwnedCount", 0)
        | ("PublicTimer", 0 | 2 | 3) => R,
        ("PublicTimer", 1) => L,
        ("Cond_ValueLT" | "Cond_ValueGT" | "Cond_ValueGTE", 0 | 1)
        | ("Eff_AddCounter" | "Eff_SetCounter", 2) => V,
        ("Cond_OnLand", _) => L,
        ("Cond_ContentTag", 0 | 1) => L,
        ("Cond_ContentTag", 2) => R,
        (
            "OnCustomSignal" | "OnCounterChanged" | "OnHouseTagChanged" | "OnStatusExpired"
            | "OnReceipt" | "OnSustain" | "EntityCounter",
            0,
        ) => R,
        ("OnReceipt" | "OnHouseTagChanged", 1) => L,
        ("Eff_VisitOwned", 1 | 2) => R,
        ("Eff_EnqueueAbility" | "Cond_TriggeredTimesGTE", 1) => R,
        ("Eff_VisitOwned" | "Eff_EnqueueAbility" | "Cond_TriggeredTimesGTE", 0) => L,
        (
            "Counter"
            | "Eff_AddCounter"
            | "Eff_SetCounter"
            | "Eff_ResetCounter"
            | "Eff_SignalAfter"
            | "Eff_SignalAfterIf"
            | "Eff_ResetTimer"
            | "Eff_SetTimerPaused"
            | "Eff_CancelTimer"
            | "Eff_AddTimerDuration"
            | "Cond_HasTag",
            0,
        ) => L,
        (
            "Counter"
            | "Eff_AddCounter"
            | "Eff_SetCounter"
            | "Eff_ResetCounter"
            | "Eff_SignalAfter"
            | "Eff_SignalAfterIf"
            | "Eff_ResetTimer"
            | "Eff_SetTimerPaused"
            | "Eff_CancelTimer"
            | "Eff_AddTimerDuration"
            | "Cond_HasTag",
            1,
        ) => R,
        ("Eff_Distribute", 0 | 3) | ("Eff_SearchArea" | "Eff_DealDamage", 0) => L,
        ("Eff_Distribute", 1 | 2 | 4) => R,
        ("Eff_SearchArea", 1 | 2) => R,
        ("Eff_SignalAfterIf", 3) => R,
        ("Eff_DealDamage", 1) => V,
        ("Eff_DealDamage", 2..) => D,
        _ => E,
    }
}

pub(super) fn expression(
    key: &str,
    value: &str,
    names: &[(String, u32, Vec<String>)],
) -> Result<Vec<Part>, &'static str> {
    let items = list(value).map_err(|_| "invalid expression list")?;
    let mut output = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if index != 0 {
            output.push(Part::Text(",".into()));
        }
        // A bare Condition/Effect item names a definition. An Event item
        // names an operation, whose arguments may in turn carry private IDs.
        let role = match key {
            "Event" => Role::Literal,
            "Condition" | "Effect" | "Effects" | "Op"
                if !matches!(*item, "Cond_Always" | "Eff_PreventDeath") =>
            {
                Role::Reference
            }
            _ => Role::Expression,
        };
        output.extend(item_parts(item, names, role, 0)?);
    }
    Ok(output)
}

fn item_parts(
    value: &str,
    names: &[(String, u32, Vec<String>)],
    context: Role,
    depth: usize,
) -> Result<Vec<Part>, &'static str> {
    if depth > 256 {
        return Err("preset expression exceeds depth 256");
    }
    if matches!(context, Role::DamageOption) {
        if let Some((option, name)) = value.split_once('=')
            && option.trim() == "Warhead"
        {
            let mut result = vec![Part::Text("Warhead=".into())];
            result.extend(tokenize(name.trim(), names, true)?);
            return Ok(result);
        }
        return Ok(vec![Part::Text(value.into())]);
    }
    if value.starts_with("@Private(") || !value.contains('(') {
        return match context {
            Role::Literal => Ok(vec![Part::Text(value.into())]),
            Role::Reference => tokenize(value, names, true),
            Role::ValueInput if value.parse::<i64>().is_ok() => Ok(vec![Part::Text(value.into())]),
            Role::ValueInput => tokenize(value, names, true),
            Role::DamageOption => unreachable!(),
            Role::Expression => tokenize(value, names, false),
        };
    }
    let (name, args) = call(value).map_err(|_| "invalid expression call")?;
    if name.contains("@Private") {
        return tokenize(value, names, false);
    }
    let mut parts = vec![Part::Text(format!("{name}("))];
    for (index, arg) in args.iter().enumerate() {
        if index != 0 {
            parts.push(Part::Text(",".into()));
        }
        parts.extend(item_parts(arg, names, role(name, index), depth + 1)?);
    }
    parts.push(Part::Text(")".into()));
    Ok(parts)
}
