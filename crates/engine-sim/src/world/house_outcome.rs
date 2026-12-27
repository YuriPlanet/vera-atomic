// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit per-house terminal outcomes. Rules decide when to apply them.
use super::{HouseId, Sim};
use engine_schema::HouseGroup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HouseOutcome {
    Active = 0,
    Defeated = 1,
    Victorious = 2,
}

impl Sim {
    /// Count distinct groups in the current roster. Group identifiers are sparse.
    pub fn active_count(&self, group: HouseGroup) -> u32 {
        self.active_after(group, None)
    }

    fn active_after(&self, group: HouseGroup, change: Option<(HouseId, u32)>) -> u32 {
        let mut ids = [0; crate::MAX_PLAYERS as usize];
        let mut n = 0;
        for (index, (setup, outcome)) in self
            .house_setup
            .iter()
            .zip(&self.house_outcomes)
            .enumerate()
        {
            if *outcome != HouseOutcome::Active {
                continue;
            }
            let key = match group {
                HouseGroup::House => index as u32,
                HouseGroup::Alliance => change
                    .filter(|(house, _)| house.0 as usize == index)
                    .map_or(setup.alliance, |(_, group)| group),
                HouseGroup::Side => setup.side,
            };
            ids[n] = key;
            n += 1;
        }
        if group == HouseGroup::House {
            return n as u32;
        }
        ids[..n].sort_unstable();
        u32::from(n != 0)
            + ids[..n]
                .windows(2)
                .filter(|pair| pair[0] != pair[1])
                .count() as u32
    }

    /// Shared by command preflight and the read-only diplomacy projection.
    pub fn can_change_alliance(&self, house: HouseId, alliance: u32) -> bool {
        let Some(setup) = self.house_setup.get(house.0 as usize) else {
            return false;
        };
        if setup.alliance == alliance {
            return false;
        }
        let Some(policy) = self.rules.diplomacy else {
            return true;
        };
        if self.house_outcome(house) != Some(HouseOutcome::Active) {
            return false;
        }
        if let Some(condition) = policy.change_condition {
            let mut work = crate::world::ui_view::MAX_UI_BUTTON_CONDITION_WORK;
            if !self
                .observe_house_condition(house, condition, &mut work)
                .unwrap_or(false)
            {
                return false;
            }
        }
        // A fresh group is a split or rename. Joining a live group must
        // preserve opposition. A passive/defeated group cannot accept members.
        let mut occupied = false;
        let mut active = false;
        for (other, outcome) in self.house_setup.iter().zip(&self.house_outcomes) {
            if other.alliance == alliance {
                occupied = true;
                active |= *outcome == HouseOutcome::Active;
            }
        }
        !occupied
            || (active
                && self.active_after(HouseGroup::Alliance, Some((house, alliance)))
                    >= u32::from(policy.minimum_alliances))
    }

    pub fn house_outcome(&self, house: HouseId) -> Option<HouseOutcome> {
        self.house_outcomes.get(house.0 as usize).copied()
    }
}
