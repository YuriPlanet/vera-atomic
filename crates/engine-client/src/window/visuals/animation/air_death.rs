// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One detached, non-pickable sprite. The current visible support decides when
//! landing interrupts the start animation, independent of the corpse's owner.
use crate::{
    session::SessionHost,
    visuals::{InfantrySequence, VisualPose},
};
use engine_math::SimFixed;
use engine_render_proto::{Entity, Layer, RenderFramePacket, fog::FogCell};

pub(super) fn visible(frame: &RenderFramePacket, x: i64, y: i64) -> bool {
    frame.fog.as_ref().is_none_or(|fog| {
        Some(fog.observer) == frame.observer
            && fog.get((x >> 32) as i32, (y >> 32) as i32) == FogCell::Visible
    })
}

#[derive(Clone, Copy)]
pub(super) struct Fall {
    speed: u64,
    start_ticks: u64,
    touchdown: u64,
    floor: i64,
    surface: u16,
}

impl Fall {
    fn speed(sequence: &InfantrySequence) -> Option<u64> {
        // 256 leptons per world cell, stored as Q32.32.
        Some(u64::from(sequence.air_death_speed?.get()) << 24)
    }

    pub(super) fn observe(
        host: &SessionHost,
        entity: &Entity,
        sequence: &InfantrySequence,
    ) -> Option<(Self, u64)> {
        let position = engine_sim::Position {
            x: SimFixed::from_bits(entity.x),
            y: SimFixed::from_bits(entity.y),
        };
        let (node, support) = host
            .sim()
            .surface_below(position, SimFixed::from_bits(entity.z))?;
        let floor = support.to_bits();
        if entity.z <= floor {
            // Already grounded. An independent destruction effect still plays.
            return None;
        }
        let speed = Self::speed(sequence)?;
        let touchdown = entity.z.abs_diff(floor).div_ceil(speed);
        let start_ticks = sequence
            .layout(InfantrySequence::AIR_DEATH_START)?
            .duration();
        let duration = touchdown.checked_add(
            sequence
                .layout(InfantrySequence::AIR_DEATH_FINISH)?
                .duration(),
        )?;
        Some((
            Self {
                speed,
                start_ticks,
                touchdown,
                floor,
                surface: node.surface.0,
            },
            duration,
        ))
    }

    pub(super) fn compatible(self, sequence: &InfantrySequence, duration: u64) -> bool {
        Self::speed(sequence) == Some(self.speed)
            && sequence
                .layout(InfantrySequence::AIR_DEATH_START)
                .is_some_and(|l| l.duration() == self.start_ticks)
            && sequence
                .layout(InfantrySequence::AIR_DEATH_FINISH)
                .is_some_and(|l| self.touchdown.checked_add(l.duration()) == Some(duration))
    }

    pub(super) fn receiver(self) -> f32 {
        (self.floor as f64 / crate::Q32) as f32
    }

    pub(super) fn sample(self, entity: &mut Entity, age: u64) -> VisualPose {
        // Test for contact first. A low start can skip Falling entirely.
        let (action, elapsed_frames) = if age >= self.touchdown {
            entity.z = self.floor;
            entity.layer = Layer::Ground;
            entity.surface_id = self.surface;
            (InfantrySequence::AIR_DEATH_FINISH, age - self.touchdown)
        } else {
            // age * speed < distance to support and cannot overflow.
            entity.z = entity.z.saturating_sub_unsigned(age * self.speed);
            if age < self.start_ticks {
                (InfantrySequence::AIR_DEATH_START, age)
            } else {
                (InfantrySequence::AIR_DEATH_FALLING, age - self.start_ticks)
            }
        };
        VisualPose::Action {
            action,
            elapsed_frames,
        }
    }
}

#[cfg(test)]
mod tests;
