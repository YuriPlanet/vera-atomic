// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local, one-shot movement episodes from consecutive snapshots.
use super::{AudioConfig, AudioEvent};
use crate::presentation::can_interpolate;
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{AudioTrigger, Point},
};
use std::collections::HashMap;

const MOVE_SEQUENCE_BASE: u32 = u32::MAX / 4;

#[derive(Default)]
pub(crate) struct MovementAudio {
    observer: Option<u32>,
    frame: Option<u64>,
    moving: HashMap<Handle, (u64, Option<u64>)>,
}

#[cfg(test)]
mod tests;

impl MovementAudio {
    /// Prime only the trusted, newly assembled initial scene.
    pub(crate) fn prime(&mut self, config: &AudioConfig, frame: &RenderFramePacket) {
        self.moving.clear();
        self.observer = frame.observer;
        self.frame = Some(frame.frame);
        if !config.has_move_start()
            || frame.observer.is_none()
            || frame
                .fog
                .as_ref()
                .is_some_and(|fog| Some(fog.observer) != frame.observer)
        {
            return;
        }
        for entity in &frame.entities {
            if entity.teleport_seq.is_some() && config.has_move_start_for(entity.template_id) {
                self.moving.insert(entity.handle, (frame.frame, None));
            }
        }
    }

    pub(crate) fn observe(
        &mut self,
        config: &AudioConfig,
        previous: &RenderFramePacket,
        current: &RenderFramePacket,
    ) -> Vec<AudioTrigger> {
        if !config.has_move_start() {
            self.moving.clear();
            self.observer = None;
            self.frame = None;
            return Vec::new();
        }
        let valid_observer = current.observer.is_some()
            && current.observer == previous.observer
            && current
                .fog
                .as_ref()
                .is_none_or(|fog| Some(fog.observer) == current.observer)
            && previous
                .fog
                .as_ref()
                .is_none_or(|fog| Some(fog.observer) == previous.observer);
        if valid_observer && self.observer == current.observer && self.frame == Some(current.frame)
        {
            return Vec::new();
        }
        let consecutive = valid_observer && previous.frame.checked_add(1) == Some(current.frame);
        if !consecutive || self.observer != current.observer || self.frame != Some(previous.frame) {
            self.moving.clear();
        }
        self.observer = current.observer;
        self.frame = Some(current.frame);
        if !consecutive {
            return Vec::new();
        }
        let old: HashMap<Handle, &Entity> = previous
            .entities
            .iter()
            .filter(|entity| config.has_move_start_for(entity.template_id))
            .map(|entity| (entity.handle, entity))
            .collect();
        let mut output = Vec::new();
        for entity in &current.entities {
            if !config.has_move_start_for(entity.template_id) {
                continue;
            }
            let Some(prior) = old.get(&entity.handle).filter(|prior| {
                prior.template_id == entity.template_id && can_interpolate(prior, entity)
            }) else {
                continue;
            };
            let moved = (prior.x, prior.y) != (entity.x, entity.y);
            let last = self
                .moving
                .get(&entity.handle)
                .filter(|(frame, _)| *frame == previous.frame);
            let was_stopped =
                last.is_some_and(|&(_, until)| until.is_none_or(|n| n < previous.frame));
            if moved && was_stopped {
                let point = Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                };
                if let Some(trigger) = config.trigger_ui(
                    AudioEvent::MoveStart,
                    Some(entity.template_id),
                    current.frame,
                    MOVE_SEQUENCE_BASE + output.len() as u32,
                    point,
                ) {
                    output.push(trigger);
                }
            }
            let until = if moved {
                Some(config.movement_until(current.frame))
            } else {
                last.and_then(|&(_, until)| until)
            };
            self.moving.insert(entity.handle, (current.frame, until));
        }
        self.moving.retain(|_, (frame, _)| *frame == current.frame);
        output
    }
}
