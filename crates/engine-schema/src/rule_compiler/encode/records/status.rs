// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Encode for StatusPolicy {
    fn encode(&self, out: &mut Vec<u8>) {
        (u8::from(self.cancel_on_move)
            | match self.auto_targets {
                None => 0,
                Some(AutoTargets::Any) => 2,
                Some(AutoTargets::Ally) => 16,
            }
            | (u8::from(self.follow_transform) << 2)
            | (u8::from(self.block_orders) << 3)
            | (u8::from(self.visibility.is_some()) << 5)
            | (u8::from(self.clear_orders_on_activate) << 6))
            .encode(out);
        if let Some(policy) = self.visibility {
            policy.detector_tag.encode(out);
            policy.radius.encode(out);
            policy.reveal_to_caster.encode(out);
        }
    }
}
impl Decode for StatusPolicy {
    fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
        let bits = u8::decode(r)?;
        if bits & !127 != 0 || bits & 18 == 18 {
            return Err("unknown status policy");
        }
        Ok(Self {
            cancel_on_move: bits & 1 != 0,
            auto_targets: match bits & 18 {
                2 => Some(AutoTargets::Any),
                16 => Some(AutoTargets::Ally),
                _ => None,
            },
            follow_transform: bits & 4 != 0,
            block_orders: bits & 8 != 0,
            clear_orders_on_activate: bits & 64 != 0,
            visibility: if bits & 32 != 0 {
                Some(StatusVisibility {
                    detector_tag: Decode::decode(r)?,
                    radius: Decode::decode(r)?,
                    reveal_to_caster: Decode::decode(r)?,
                })
            } else {
                None
            },
        })
    }
}
