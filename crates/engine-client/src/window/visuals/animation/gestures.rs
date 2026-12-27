// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A broadcast carries no entity list. Admission is sampled once per
//! visible actor, and a new owner or a sight gap cannot restart the clip.
use super::{Entity, Observation, RenderFramePacket};
use crate::{
    session::SessionHost,
    visuals::{InfantrySequence, VisualPose},
    window::visuals::SceneVisuals,
};
use engine_sim::{Command, EntityId, HouseId, HouseOutcome, MAX_PLAYERS, Sim};

#[derive(Default, Clone, Copy)]
pub(super) struct Broadcasts {
    last: [Option<(u64, Option<u16>)>; MAX_PLAYERS as usize],
    sound: bool,
}

impl Broadcasts {
    fn ready(&self, house: HouseId, now: u64, interval: u64) -> bool {
        self.last.get(house.0 as usize).is_some_and(|entry| {
            entry.is_none_or(|(start, _)| now.saturating_sub(start) >= interval)
        })
    }

    pub(super) fn pose(
        &self,
        seq: &InfantrySequence,
        entity: &Entity,
        previous: Option<Observation>,
        now: u64,
        host: Option<&SessionHost>,
    ) -> Option<VisualPose> {
        let (start, ticks) = (*self.last.get(entity.identity.known_house()? as usize)?)?;
        let age = now.checked_sub(start)?;
        if age != 0
            && !previous.is_some_and(|old| {
                old.cheering && old.entity.observed_key() == entity.observed_key()
            })
        {
            return None;
        }
        let layout = seq.layout(32)?;
        let stage = age / ticks.map_or(u64::from(layout.ticks_per_frame), u64::from);
        if stage >= u64::from(layout.frames)
            || !host?
                .sim()
                .presentation_idle(EntityId::from_wire(entity.handle.0)?)
        {
            return None;
        }
        seq.action_pose(32, stage * u64::from(layout.ticks_per_frame))
    }
}

impl SceneVisuals {
    pub(in crate::window) fn cheer_command(&self, sim: &Sim, house: HouseId) -> Option<Command> {
        let style = self.config()?.tactical.as_ref()?.cheer?;
        (sim.house_outcome(house) == Some(HouseOutcome::Active)
            && self
                .animation
                .gestures
                .ready(house, sim.frame().checked_add(1)?, style.interval))
        .then_some(Command::SignalUi {
            house,
            slot: style.slot,
        })
    }

    pub(in crate::window::visuals) fn observe_gestures(
        &mut self,
        host: Option<&SessionHost>,
        frame: &RenderFramePacket,
    ) {
        let Some(host) = host.filter(|host| host.sim().frame() == frame.frame) else {
            return;
        };
        let Some(style) = self.config().and_then(|cfg| cfg.tactical.as_ref()?.cheer) else {
            return;
        };
        let broadcasts = &mut self.animation.gestures;
        for index in 0..host.houses().len() {
            let house = HouseId(index as u32);
            if host.sim().ui_signal(house) == Some(style.slot)
                && broadcasts.ready(house, frame.frame, style.interval)
            {
                // Keep the rate sampled at admission even if the user changes speed.
                let ticks = style
                    .ticks_by_rate
                    .map(|table| table[self.building.rate.unwrap_or(2)]);
                broadcasts.last[index] = Some((frame.frame, ticks));
                // Centered, once per broadcast even when no actor can respond.
                broadcasts.sound |= frame.observer.is_none_or(|id| id == house.0);
            }
        }
    }

    pub(in crate::window) fn take_cheer_sound(&mut self) -> bool {
        std::mem::take(&mut self.animation.gestures.sound)
    }
}

#[cfg(test)]
mod tests;
