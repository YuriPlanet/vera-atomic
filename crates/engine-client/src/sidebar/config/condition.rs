// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{ConditionOp, RuleKind, Symbols};

pub(super) fn describe(symbols: &Symbols, condition: &ConditionOp) -> String {
    match condition {
        ConditionOp::OwnerBound(_) => "BOUND OWNER".to_owned(),
        ConditionOp::OwnerLinksGte(_, n) => format!("LINKS >= {n}"),
        ConditionOp::HitBy(_) => "DAMAGE EVENT".to_owned(),
        ConditionOp::Ref(id) => symbols
            .iter()
            .find(|entry| entry.kind == RuleKind::Condition && entry.id == id.0)
            .map_or_else(|| "CONDITION".to_owned(), |entry| entry.name.clone()),
        ConditionOp::OwnerHasEntityWithTag(id) => {
            let name = symbols
                .iter()
                .find(|entry| entry.kind == RuleKind::Tag && entry.id == id.0)
                .map_or("UNIT", |entry| entry.name.as_str());
            format!("REQUIRES {name}")
        }
        ConditionOp::LinkedSurface(_, state) => {
            format!("SURFACE ENABLED {state}")
        }
        ConditionOp::Always => "ALWAYS".to_owned(),
        ConditionOp::HasStatus(_, status) => {
            let name = symbols
                .iter()
                .find(|entry| entry.kind == RuleKind::Status && entry.id == status.0)
                .map_or("STATUS", |entry| entry.name.as_str());
            format!("REQUIRES {name}")
        }
        ConditionOp::HasTag { tag, present, .. } => {
            let name = symbols
                .iter()
                .find(|entry| entry.kind == RuleKind::Tag && entry.id == tag.0)
                .map_or("TAG", |entry| entry.name.as_str());
            format!("{} {name}", if *present { "REQUIRES" } else { "FORBIDS" })
        }
        ConditionOp::CompareValue {
            left,
            right,
            comparison,
        } => {
            let value = |input: &engine_schema::ValueInput| match input {
                engine_schema::ValueInput::Integer(number) => number.to_string(),
                engine_schema::ValueInput::Counter(_, id) => symbols
                    .iter()
                    .find(|entry| entry.kind == RuleKind::Counter && entry.id == id.0)
                    .map_or_else(|| "VALUE".to_owned(), |entry| entry.name.clone()),
                engine_schema::ValueInput::Expr(_) => "EXPRESSION".to_owned(),
            };
            let operator = match comparison {
                engine_schema::CounterComparison::Greater => ">",
                engine_schema::CounterComparison::GreaterOrEqual => ">=",
                engine_schema::CounterComparison::Less => "<",
            };
            format!("{} {operator} {}", value(left), value(right))
        }
        ConditionOp::OnLand(..) => "REQUIRES SUITABLE GROUND".to_owned(),
        ConditionOp::OnLayer(_, layer) => {
            format!("REQUIRES {layer:?}")
        }
        ConditionOp::ContentTag(..) | ConditionOp::HasContents(_) => {
            "OCCUPIED HOLD REQUIRED".to_owned()
        }
        ConditionOp::HasAttachments(_) => "REQUIRES ATTACHMENTS".to_owned(),
        ConditionOp::CanEnterContainer(..) | ConditionOp::Contains(..) => {
            "BOARDING MUST BE POSSIBLE".to_owned()
        }
        ConditionOp::TransformFits(..) => "REQUIRES FREE SPACE".to_owned(),
        ConditionOp::NavigationIdle(_) => "WAIT FOR ARRIVAL".to_owned(),
        ConditionOp::EntityAlive(_) => "ENTITY MUST BE ALIVE".to_owned(),
        ConditionOp::WeaponEngaged(_) => "WEAPON ENGAGED".to_owned(),
        ConditionOp::SameAlliance(_, _) => "ALLIANCE REQUIRED".to_owned(),
        ConditionOp::SameOwner(_, _) => "SAME OWNER REQUIRED".to_owned(),
        ConditionOp::TriggeredTimesGte(_, _, count) => {
            format!("EVENT COUNT AT LEAST {count}")
        }
        ConditionOp::InPassRange(_, r) => format!("WITHIN {r} OF PASS TARGET"),
        ConditionOp::Chance { .. } => "CHANCE REQUIREMENT".to_owned(),
        ConditionOp::FramePhase { period, offset } => format!("MATCH TICK {offset} MOD {period}"),
    }
}
