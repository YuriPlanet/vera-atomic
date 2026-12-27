// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A presentation clock for the frames observed while an authorized status is
//! active. Keep the accumulated offset after release, discard it on loss of sight.
use super::super::animation::Animated;
use engine_render_proto::Entity;

#[derive(Clone, Copy)]
pub(super) struct Clock {
    // The containing map is keyed by full handle. BlockOrders itself changes
    // controllability, so a change of command rights is not a change of owner.
    template: u32,
    owner: Option<u32>,
    last: u64,
    pub observation: u64,
    skipped: u64,
    pause: Option<Pause>,
}

#[derive(Clone, Copy)]
struct Pause {
    start: u64,
    opacity: f32,
    pose: Option<Pose>,
}

#[derive(Clone, Copy)]
struct Pose {
    facing: u16,
    turret: Option<u16>,
    firing: Option<u64>,
    moving: Option<u64>,
    rock: Option<([i16; 2], [i16; 2])>,
    reaction: Option<crate::visuals::VisualPose>,
}

impl Clock {
    pub fn new(entity: &Entity, now: u64) -> Self {
        Self {
            template: entity.template_id,
            owner: entity.identity.known_house(),
            last: now,
            observation: 0,
            skipped: 0,
            pause: None,
        }
    }

    pub fn advance(
        &mut self,
        entity: &Entity,
        observation: u64,
        now: u64,
        opacity: Option<f32>,
    ) -> u64 {
        if self.template != entity.template_id
            || self.owner != entity.identity.known_house()
            || !(self.last..=self.last.saturating_add(1)).contains(&now)
        {
            *self = Self::new(entity, now);
        }
        if self.pause.is_some() {
            self.skipped += now - self.last;
        }
        self.observation = observation;
        self.last = now;
        let Some(opacity) = opacity else {
            self.pause = None;
            return 0;
        };
        let pause = self.pause.get_or_insert(Pause {
            start: now,
            opacity,
            pose: None,
        });
        pause.opacity = opacity;
        now - pause.start
    }

    pub fn apply(&mut self, sprite: &mut Animated) -> Playback {
        let frame = self.last - self.skipped;
        let stamp = |start: u64| start.saturating_sub(self.skipped);
        sprite.firing_since = sprite.firing_since.map(stamp);
        sprite.moving_since = sprite.moving_since.map(stamp);
        let Some(pause) = &mut self.pause else {
            return Playback::running(frame);
        };
        let pose = pause.pose.get_or_insert_with(|| Pose {
            facing: sprite.entity.facing,
            turret: sprite.entity.turret_facing,
            firing: sprite.firing_since,
            moving: sprite.moving_since,
            rock: sprite.rock.map(|(_, r)| (r, r)),
            reaction: sprite.reaction,
        });
        sprite.entity.facing = pose.facing;
        sprite.entity.turret_facing = pose.turret;
        sprite.previous_body_facing = Some(pose.facing);
        sprite.previous_turret_facing = pose.turret;
        sprite.firing_since = pose.firing;
        sprite.moving_since = pose.moving;
        sprite.rock = pose.rock;
        sprite.reaction = pose.reaction;
        Playback {
            frame,
            opacity: Some(pause.opacity),
        }
    }
}

pub(in crate::window::visuals) struct Playback {
    pub frame: u64,
    opacity: Option<f32>,
}

impl Playback {
    pub fn running(frame: u64) -> Self {
        Self {
            frame,
            opacity: None,
        }
    }
    pub fn opacity(&self, definition: &crate::visuals::VisualDef) -> f32 {
        self.opacity
            .map_or(1., |default| definition.pause_opacity.unwrap_or(default))
    }
}
