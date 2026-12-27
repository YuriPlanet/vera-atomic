// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl ActorSelector {
    pub fn accepts_scaled_credit(self) -> bool {
        matches!(self, Self::OwnerHouse | Self::SourceHouse)
    }
}

/// Transactional transfer limit and optional dynamic multiplier with its
/// fractional carry in the receiving account.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TransferTerms {
    pub limit: Option<i64>,
    pub share: Option<i64>,
    pub scale: Option<(ValueExprId, CounterId)>,
}

impl TransferTerms {
    pub fn valid(self, src: CounterId, dst: CounterId, counters: &[crate::CounterDef]) -> bool {
        self.share.is_none_or(|v| (1..=1_i64 << 32).contains(&v))
            && self.limit.is_none_or(|n| n > 0)
            && self.scale.is_none_or(|(_, id)| {
                id != src
                    && id != dst
                    && counters.get(id.0 as usize).is_some_and(|c| {
                        c.scope == crate::Scope::House
                            && c.reserve.is_none()
                            && c.min == 0
                            && c.initial == 0
                            && c.max == i64::from(u32::MAX)
                    })
            })
    }
}
