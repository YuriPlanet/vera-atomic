// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn parse(
    [a0, a1, a2, a3, factor]: [&str; 5],
    options: &[&str],
    i: &mut Index,
) -> Result<EffectOp, String> {
    let factor = i64::parse(factor, i)?;
    let mut share = None;
    let (mut limit, mut scale, mut carry) = (None, None, None);
    for option in options {
        let (name, value) = option
            .split_once('=')
            .ok_or("expected named transfer option")?;
        match name.trim() {
            "Share" if share.is_none() => {
                let value = Fixed::parse(value.trim(), i)?.0;
                if !(1..=1_i64 << 32).contains(&value) {
                    return Err("Share requires a positive fraction at most one".into());
                }
                share = Some(value);
            }
            "Limit" if limit.is_none() => limit = Some(i64::parse(value, i)?),
            "Scale" if scale.is_none() => {
                scale = Some(ValueExprId(
                    i.resolve(super::super::Kind::ValueExpr, value.trim())
                        .ok_or("unknown transfer scale")?,
                ))
            }
            "Remainder" if carry.is_none() => carry = Some(CounterId::parse(value, i)?),
            _ => return Err(format!("unknown or duplicate transfer option {name}")),
        }
    }
    if scale.is_some() != carry.is_some() {
        return Err("Scale and Remainder must be declared together".into());
    }
    Ok(EffectOp::TransferCounterScaled(
        ActorSelector::parse(a0, i)?,
        CounterId::parse(a1, i)?,
        ActorSelector::parse(a2, i)?,
        CounterId::parse(a3, i)?,
        factor,
        TransferTerms {
            share,
            limit,
            scale: scale.zip(carry),
        },
    ))
}
