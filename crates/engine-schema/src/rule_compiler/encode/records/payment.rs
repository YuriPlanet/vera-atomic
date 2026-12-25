// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Encode for PaymentPlan {
    fn encode(&self, out: &mut Vec<u8>) {
        if let PaymentPlan::Paid { mode, costs, scale } = self {
            // Bits 0..4 count bill lines. Bit 7 carries one shared quotation.
            (costs.len() as u8 | if scale.is_some() { 0x80 } else { 0 }).encode(out);
            mode.encode(out);
            if let Some(expr) = scale {
                expr.encode(out);
            }
            for cost in costs {
                cost.encode(out);
            }
        } else {
            0u8.encode(out);
        }
    }
}
impl Decode for PaymentPlan {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let header = u8::decode(r)?;
        if header == 0 {
            return Ok(Self::Free);
        }
        let n = usize::from(header & 0x7f);
        if !(1..=MAX_COSTS).contains(&n) {
            return Err("too many ability costs");
        }
        let mode = CostMode::decode(r)?;
        let scale = (header & 0x80 != 0)
            .then(|| ValueExprId::decode(r))
            .transpose()?;
        let costs = (0..n)
            .map(|_| AbilityCost::decode(r))
            .collect::<Result<_, _>>()?;
        Ok(Self::Paid { mode, costs, scale })
    }
}
record!(AbilityCost { counter, amount });
