// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::parse::{Fixed, Index, Parse, call};
use super::typed::{ActorSelector, ValueExprDef, ValueOp};
use crate::CounterId;

const MAX_DEPTH: usize = 16;
const MAX_OPS: usize = 64;

impl Parse for ValueExprDef {
    fn parse(s: &str, index: &Index) -> Result<Self, String> {
        let mut ops = Vec::new();
        expression(s, index, 1, &mut ops)?;
        Ok(Self { ops })
    }
}

fn expression(s: &str, index: &Index, depth: usize, out: &mut Vec<ValueOp>) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("value expression exceeds depth 16".into());
    }
    if out.len() >= MAX_OPS {
        return Err("value expression exceeds 64 operations".into());
    }
    let (name, args) = call(s)?;
    let op = match (name, args.as_slice()) {
        ("HP", [a]) => ValueOp::Hp(ActorSelector::parse(a, index)?),
        ("MaxHP", [a]) => ValueOp::MaxHp(ActorSelector::parse(a, index)?),
        ("Counter", [a, c]) => {
            ValueOp::Counter(ActorSelector::parse(a, index)?, CounterId::parse(c, index)?)
        }
        ("Distance", [a, b]) => ValueOp::Distance(
            ActorSelector::parse(a, index)?,
            ActorSelector::parse(b, index)?,
        ),
        ("Raw" | "DamageContext.Raw", []) => ValueOp::Raw,
        ("Absorbed" | "DamageContext.Absorbed", []) => ValueOp::Absorbed,
        ("Final" | "DamageContext.Final", []) => ValueOp::Final,
        (name @ ("Add" | "Sub" | "Mul" | "Div" | "Min" | "Max"), [a, b]) => {
            expression(a, index, depth + 1, out)?;
            expression(b, index, depth + 1, out)?;
            match name {
                "Add" => ValueOp::Add,
                "Sub" => ValueOp::Sub,
                "Mul" => ValueOp::Mul,
                "Div" => ValueOp::Div,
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
        (_, []) if !s.contains('(') => ValueOp::Constant(Fixed::parse(s.trim(), index)?.0),
        _ => return Err(format!("unknown value operation or invalid arguments: {s}")),
    };
    if out.len() >= MAX_OPS {
        return Err("value expression exceeds 64 operations".into());
    }
    out.push(op);
    Ok(())
}
