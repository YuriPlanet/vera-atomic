// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit per-house terminal outcomes. Rules decide when to apply them.
use super::{HouseId, Sim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HouseOutcome {
    Active = 0,
    Defeated = 1,
    Victorious = 2,
}

impl Sim {
    pub fn house_outcome(&self, house: HouseId) -> Option<HouseOutcome> {
        self.house_outcomes.get(house.0 as usize).copied()
    }
}
