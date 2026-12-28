// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored client-side action clips and their 32-direction frame mapping.
use super::{FrameLayout, VisualPose};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FiringAction {
    pub ability: engine_schema::AbilityId,
    pub lead: u64,
    pub conditional: bool,
    pub secondary: bool,
}

pub const ACTION_NAMES: [&str; 42] = [
    "Ready",
    "Guard",
    "Prone",
    "Walk",
    "FireUp",
    "Down",
    "Crawl",
    "Up",
    "FireProne",
    "Idle1",
    "Idle2",
    "Die1",
    "Die2",
    "Die3",
    "Die4",
    "Die5",
    "Tread",
    "Swim",
    "WetIdle1",
    "WetIdle2",
    "WetDie1",
    "WetDie2",
    "WetAttack",
    "Hover",
    "Fly",
    "Tumble",
    "FireFly",
    "Deploy",
    "Deployed",
    "DeployedFire",
    "DeployedIdle",
    "Undeploy",
    "Cheer",
    "Paradrop",
    "AirDeathStart",
    "AirDeathFalling",
    "AirDeathFinish",
    "Panic",
    "Shovel",
    "Carry",
    "SecondaryFire",
    "SecondaryProne",
];

#[derive(Clone, Debug, PartialEq)]
pub struct InfantrySequence {
    pub(crate) idle_interval: u32,
    /// Vertical descent in leptons per simulation tick, for observed air deaths only.
    pub(crate) air_death_speed: Option<std::num::NonZeroU16>,
    pub(crate) actions: [Option<FrameLayout>; 42],
    pub(crate) facing_map: [u8; 32],
}

impl InfantrySequence {
    pub(crate) const AIR_DEATH_START: u8 = 34;
    pub(crate) const AIR_DEATH_FALLING: u8 = 35;
    pub(crate) const AIR_DEATH_FINISH: u8 = 36;

    #[cfg(feature = "window")]
    pub(crate) fn uses_water(&self) -> bool {
        self.actions[16..=22].iter().any(Option::is_some)
    }

    pub(crate) fn firing_action(
        &self,
        airborne: bool,
        prone: bool,
        secondary: bool,
        wet: bool,
    ) -> u8 {
        if airborne && self.layout(26).is_some() {
            26
        } else if self.layout(29).is_some() {
            29
        } else if secondary && prone && self.layout(41).is_some() {
            41
        } else if secondary && self.layout(40).is_some() {
            40
        } else if wet && self.layout(22).is_some() {
            22
        } else if prone && self.layout(8).is_some() {
            8
        } else {
            4
        }
    }

    pub fn action(&self, name: &str) -> Option<u8> {
        ACTION_NAMES
            .iter()
            .position(|&item| item == name)
            .map(|id| id as u8)
    }

    pub(crate) fn layout(&self, action: u8) -> Option<FrameLayout> {
        self.actions.get(usize::from(action)).copied().flatten()
    }

    pub(crate) fn frame(&self, layout: FrameLayout, facing: u16, elapsed: u64) -> Option<u32> {
        let adjusted = facing
            .wrapping_add(layout.facing_offset)
            .wrapping_add(16384);
        let step = (((u32::from(adjusted) + 1024) / 2048) & 31) as usize;
        let slot = u32::from(self.facing_map[step]);
        let frame = (elapsed / u64::from(layout.ticks_per_frame)) % u64::from(layout.frames);
        layout
            .start
            .checked_add(slot.checked_mul(layout.facing_stride)?)?
            .checked_add(frame as u32)
    }

    pub(crate) fn action_pose(&self, action: usize, elapsed_frames: u64) -> Option<VisualPose> {
        self.actions.get(action).copied().flatten()?;
        Some(VisualPose::Action {
            action: action as u8,
            elapsed_frames,
        })
    }
}
