// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::Kind;
use super::parse::{Fixed, Index, Parse, call};
use super::typed::{ActorSelector, ArmorId, ValueExprDef, ValueExprId, ValueInput, ValueOp};
use crate::{CellFieldId, CounterId};

const MAX_DEPTH: usize = 16;
const MAX_OPS: usize = 64;

impl Parse for ValueInput {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        if let Ok(value) = s.trim().parse::<i64>() {
            return Ok(Self::Integer(value));
        }
        if let Some(id) = index.resolve(Kind::ValueExpr, s) {
            return Ok(Self::Expr(ValueExprId(id)));
        }
        let expression = ValueExprDef::parse(s, index)?;
        if let [ValueOp::Counter(actor, counter)] = expression.ops.as_slice() {
            return Ok(Self::Counter(*actor, *counter));
        }
        let offset =
            u32::try_from(index.inline_values.len()).map_err(|_| "too many value expressions")?;
        let id = index
            .named_values
            .checked_add(offset)
            .ok_or("too many value expressions")?;
        index.inline_values.push(expression);
        Ok(Self::Expr(ValueExprId(id)))
    }
}

impl Parse for ValueExprDef {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let mut ops = Vec::new();
        expression(s, index, 1, &mut ops)?;
        Ok(Self { ops })
    }
}

fn expression(
    s: &str,
    index: &mut Index,
    depth: usize,
    out: &mut Vec<ValueOp>,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("value expression exceeds depth 16".into());
    }
    if out.len() >= MAX_OPS {
        return Err("value expression exceeds 64 operations".into());
    }
    let (name, args) = call(s)?;
    let op = match (name, args.as_slice()) {
        ("FieldLevel", [a, f]) => ValueOp::FieldLevel(
            ActorSelector::parse(a, index)?.entity_subject()?,
            CellFieldId::parse(f, index)?,
        ),
        ("SiteLevel", [a, f]) => ValueOp::SiteLevel(
            ActorSelector::parse(a, index)?.entity_subject()?,
            CellFieldId::parse(f, index)?,
        ),
        ("HeightAboveSupport", [a]) => {
            ValueOp::HeightAboveSupport(ActorSelector::parse(a, index)?.entity_subject()?)
        }
        ("Draw", [max, salt]) => ValueOp::Draw(u32::parse(max, index)?, u64::parse(salt, index)?),
        ("ActiveCount", [group]) => ValueOp::ActiveCount(match *group {
            "House" => crate::HouseGroup::House,
            "Alliance" => crate::HouseGroup::Alliance,
            "Side" => crate::HouseGroup::Side,
            _ => return Err("ActiveCount requires House, Alliance or Side".to_owned()),
        }),
        ("OwnedCount", [tag]) => {
            ValueOp::OwnedCount(ActorSelector::OwnerHouse, crate::TagId::parse(tag, index)?)
        }
        ("OwnedCount", [tag, "Alliance"]) => {
            ValueOp::AllianceCount(crate::TagId::parse(tag, index)?)
        }
        ("OwnedCount", [tag, actor]) => ValueOp::OwnedCount(
            ActorSelector::parse(actor, index)?.entity_subject()?,
            crate::TagId::parse(tag, index)?,
        ),
        ("HealAmount", []) => ValueOp::HealAmount,
        ("TagDelta", []) => ValueOp::TagDelta,
        ("Side", [a]) => ValueOp::Side(ActorSelector::parse(a, index)?),
        ("Contributors", [a]) => {
            ValueOp::Contributors(ActorSelector::parse(a, index)?.entity_subject()?)
        }
        ("ContentsCount", [a]) => {
            ValueOp::ContentsCount(ActorSelector::parse(a, index)?.entity_subject()?)
        }
        ("HP", [a]) => ValueOp::Hp(ActorSelector::parse(a, index)?),
        ("MaxHP", [a]) => ValueOp::MaxHp(ActorSelector::parse(a, index)?),
        ("Counter", [a, c]) => {
            ValueOp::Counter(ActorSelector::parse(a, index)?, CounterId::parse(c, index)?)
        }
        ("Distance", ["AreaCenter", "Target"] | ["Target", "AreaCenter"]) => ValueOp::AreaDistance,
        ("Distance", [a, b]) => ValueOp::Distance(
            ActorSelector::parse(a, index)?,
            ActorSelector::parse(b, index)?,
        ),
        ("Distance3D", [a, b]) => ValueOp::Distance3D(
            ActorSelector::parse(a, index)?.entity_subject()?,
            ActorSelector::parse(b, index)?.entity_subject()?,
        ),
        ("ArmorFactor", [armor]) => ValueOp::ArmorFactor(ArmorId::parse(armor, index)?),
        ("Floor", [value]) => {
            expression(value, index, depth + 1, out)?;
            ValueOp::Floor
        }
        ("IfGTE", [left, right, yes, no]) => {
            for input in [left, right, yes, no] {
                expression(input, index, depth + 1, out)?;
            }
            ValueOp::IfGte
        }
        ("Raw" | "DamageContext.Raw", []) => ValueOp::Raw,
        ("Absorbed" | "DamageContext.Absorbed", []) => ValueOp::Absorbed,
        ("Final" | "DamageContext.Final", []) => ValueOp::Final,
        (name @ ("Add" | "Sub" | "Mul" | "Div" | "PowInt" | "Min" | "Max"), [a, b]) => {
            expression(a, index, depth + 1, out)?;
            expression(b, index, depth + 1, out)?;
            match name {
                "Add" => ValueOp::Add,
                "Sub" => ValueOp::Sub,
                "Mul" => ValueOp::Mul,
                "Div" => ValueOp::Div,
                "PowInt" => ValueOp::PowInt,
                "Min" => ValueOp::Min,
                _ => ValueOp::Max,
            }
        }
        ("Clamp", [v, min, max]) => {
            expression(v, index, depth + 1, out)?;
            expression(min, index, depth + 1, out)?;
            expression(max, index, depth + 1, out)?;
            ValueOp::Clamp
        }
        (_, []) if !s.contains('(') => match s.trim().parse::<i64>() {
            Ok(value) => ValueOp::Integer(value),
            Err(_) => ValueOp::Constant(Fixed::parse(s.trim(), index)?.0),
        },
        _ => return Err(format!("unknown value operation or invalid arguments: {s}")),
    };
    if out.len() >= MAX_OPS {
        return Err("value expression exceeds 64 operations".into());
    }
    out.push(op);
    Ok(())
}
