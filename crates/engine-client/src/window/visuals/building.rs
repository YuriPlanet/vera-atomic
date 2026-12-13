// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic presentation-only selection and clocks for named visual slots.
use super::observe;
#[path = "delivery.rs"]
mod delivery;
#[path = "factory_exit.rs"]
mod factory_exit;
#[path = "building_replacements.rs"]
mod replacements;
use crate::{
    session::SessionHost,
    visuals::{Playback, VisualConfig, VisualLayer, VisualPose},
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Clock {
    elapsed: u64,
    last: u64,
    paused: bool,
    epoch: u64,
}

#[derive(Clone, Default)]
pub(super) struct Slots {
    clocks: BTreeMap<(Handle, u32, usize), Clock>,
    epoch: u64,
    replacements: replacements::Observations,
    event_frame: Option<(u64, Option<u32>)>,
    event_starts: BTreeSet<(Handle, u32)>,
    deliveries: delivery::Services,
    exits: factory_exit::Exits,
    pub rate: Option<usize>,
}

pub(super) struct Selection {
    pub poses: Vec<Option<VisualPose>>,
    pub replacement: Option<usize>,
}

fn matches(layer: &VisualLayer, entity: &Entity, host: Option<&SessionHost>) -> bool {
    let state = &layer.state;
    if (state.tag.is_some() || state.not_tag.is_some()) && host.is_none() {
        return false;
    }
    if state
        .tag
        .is_some_and(|tag| !observe::has_tag(host, entity, tag))
        || state
            .not_tag
            .is_some_and(|tag| observe::has_tag(host, entity, tag))
    {
        return false;
    }
    if state.health_at_most.is_some() || state.health_above.is_some() {
        let Some(health) = entity
            .health
            .filter(|health| health.maximum > 0 && health.current > 0)
        else {
            return false;
        };
        let value = i128::from(health.current) * 100;
        let maximum = i128::from(health.maximum);
        if state
            .health_at_most
            .is_some_and(|limit| value > maximum * i128::from(limit))
            || state
                .health_above
                .is_some_and(|limit| value <= maximum * i128::from(limit))
        {
            return false;
        }
    }
    if let Some((left, right, below)) = state.owner_compare {
        let Some(a) = observe::owner_counter(host, entity, left) else {
            return false;
        };
        let Some(b) = observe::owner_counter(host, entity, right) else {
            return false;
        };
        if (a < b) != below {
            return false;
        }
    }
    true
}

fn paused(layer: &VisualLayer, entity: &Entity, host: Option<&SessionHost>) -> bool {
    let state = &layer.state;
    let tag = state
        .pause_tag
        .is_some_and(|tag| observe::has_tag(host, entity, tag));
    let comparison = state.pause_compare.is_some_and(|(left, right, below)| {
        observe::owner_counter(host, entity, left)
            .zip(observe::owner_counter(host, entity, right))
            .is_some_and(|(a, b)| (a < b) == below)
    });
    tag || comparison
}

impl Slots {
    pub fn compatible(
        previous: &Self,
        old: Option<&VisualConfig>,
        new: Option<&VisualConfig>,
    ) -> Self {
        let mut result = Self {
            epoch: previous.epoch,
            replacements: previous.replacements.clone(),
            event_frame: previous.event_frame,
            ..Self::default()
        };
        if let (Some(old), Some(new)) = (old, new) {
            for (&(handle, template, index), &clock) in &previous.clocks {
                let Some(layer) = old.layers(template).get(index) else {
                    continue;
                };
                if let Some(next) = new
                    .layers(template)
                    .iter()
                    .position(|candidate| candidate.name == layer.name && candidate == layer)
                {
                    result.clocks.insert((handle, template, next), clock);
                }
            }
        }
        result
    }
    pub fn index_deliveries(
        &mut self,
        host: Option<&SessionHost>,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
    ) {
        self.deliveries.observe(host, frame, config);
        self.exits.opening(host, frame, config);
    }
    pub fn exit_depth(&self, handle: Handle, now: u64) -> f32 {
        self.exits.exit_depth(handle, now)
    }

    pub fn exit_pose(&self, entity: &Entity, now: u64) -> Option<Entity> {
        self.deliveries
            .pose(entity)
            .or_else(|| self.exits.pose(entity, now))
    }
    fn delay(&self, layer: &VisualLayer) -> u64 {
        self.rate.zip(layer.state.ticks_by_rate).map_or(
            u64::from(layer.visual.idle.ticks_per_frame),
            |(index, delays)| u64::from(delays[index]),
        )
    }
    pub fn begin(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    pub fn observe(&mut self, config: Option<&VisualConfig>, frame: &RenderFramePacket) {
        if self.replacements.observe(config, frame)
            && let Some(config) = config
        {
            self.clocks.retain(|&(_, template, index), _| {
                config
                    .layers(template)
                    .get(index)
                    .is_none_or(|layer| layer.state.playback != Playback::OnceThenHide)
            });
        }
    }
    pub fn finish(&mut self) {
        self.clocks.retain(|_, clock| clock.epoch == self.epoch);
    }

    pub fn observe_cues(
        &mut self,
        config: Option<&VisualConfig>,
        frame: &RenderFramePacket,
        cues: &[Cue],
    ) {
        self.event_starts.clear();
        let current = (frame.frame, frame.observer);
        let valid = frame
            .fog
            .as_ref()
            .is_none_or(|fog| frame.observer == Some(fog.observer));
        let fresh = self
            .event_frame
            .is_none_or(|(last, observer)| observer == frame.observer && frame.frame > last);
        let reset = !valid
            || self
                .event_frame
                .is_some_and(|(last, observer)| observer != frame.observer || frame.frame < last);
        if reset || config.is_none() {
            self.exits = Default::default();
        }
        if valid && let Some(config) = config {
            self.exits
                .observe(config, frame, if fresh { cues } else { &[] });
        }
        if reset && let Some(config) = config {
            self.clocks.retain(|&(_, template, index), _| {
                config
                    .layers(template)
                    .get(index)
                    .is_none_or(|layer| !layer.state.on_blueprint_placed)
            });
        }
        // Remember rejected snapshots too, so correcting fog on the same frame
        // cannot replay a cue that was already observed with invalid visibility.
        self.event_frame = Some(current);
        if !valid || !fresh {
            return;
        }
        let targets: BTreeSet<_> = if cues
            .iter()
            .any(|cue| matches!(cue.kind, CueKind::EntityTransformed { .. }))
        {
            frame
                .entities
                .iter()
                .filter(|entity| !entity.blueprint_pending)
                .map(|entity| (entity.handle, entity.template_id))
                .collect()
        } else {
            BTreeSet::new()
        };
        for cue in cues {
            if cue.frame == frame.frame {
                match cue.kind {
                    CueKind::BlueprintPlaced {
                        entity, template, ..
                    } => {
                        self.event_starts.insert((entity, template));
                    }
                    CueKind::EntityTransformed {
                        old_template,
                        new_entity,
                        new_template,
                        ..
                    } if targets.contains(&(new_entity, new_template)) => {
                        self.replacements
                            .record(old_template, new_entity, new_template);
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn select(
        &mut self,
        layers: &[VisualLayer],
        entity: &Entity,
        host: Option<&SessionHost>,
        now: u64,
        firing: Option<u64>,
        moving: Option<u64>,
    ) -> Selection {
        let mut active = vec![false; layers.len()];
        let mut groups = BTreeMap::<&str, (i32, usize)>::new();
        let mut replacement: Option<(i32, usize)> = None;
        let mut producing = None;
        for (index, layer) in layers.iter().enumerate() {
            if entity.blueprint_pending && !layer.show_blueprint {
                continue;
            }
            if layer
                .state
                .unloading
                .is_some_and(|expected| expected != self.exits.unloading(entity.handle))
            {
                continue;
            }
            if let Some(expected) = layer.state.producing {
                let busy = *producing.get_or_insert_with(|| {
                    host.zip(engine_sim::EntityId::from_wire(entity.handle.0))
                        .is_some_and(|(host, id)| host.sim().production_active(id))
                });
                if busy != expected {
                    continue;
                }
            }
            if layer.state.delivery.is_some()
                && layer.state.delivery != self.deliveries.depots.get(&entity.handle).copied()
            {
                continue;
            }
            if layer
                .state
                .servicing
                .is_some_and(|v| v != self.deliveries.servicing(entity.handle))
            {
                continue;
            }
            if !matches(layer, entity, host) {
                continue;
            }
            if layer.state.playback == Playback::OnceThenHide {
                let key = (entity.handle, entity.template_id, index);
                if !self.clocks.contains_key(&key)
                    && !layer
                        .state
                        .replaces
                        .is_some_and(|source| self.replacements.starts(source.0, entity))
                    && !(layer.state.on_blueprint_placed
                        && self
                            .event_starts
                            .contains(&(entity.handle, entity.template_id)))
                {
                    continue;
                }
                let duration = u64::from(layer.visual.idle.frames) * self.delay(layer);
                let pause = paused(layer, entity, host);
                let clock = self.clocks.entry(key).or_insert(Clock {
                    elapsed: 0,
                    last: now,
                    paused: pause,
                    epoch: self.epoch,
                });
                if !clock.paused {
                    clock.elapsed = clock.elapsed.saturating_add(now.saturating_sub(clock.last));
                }
                clock.last = now;
                clock.paused = pause;
                if clock.elapsed >= duration {
                    continue;
                }
                clock.epoch = self.epoch;
            }
            if layer.state.replace_body {
                if replacement.is_none_or(|(priority, _)| layer.state.priority > priority) {
                    replacement = Some((layer.state.priority, index));
                }
            } else if let Some(slot) = layer.state.slot.as_deref() {
                let entry = groups.entry(slot).or_insert((layer.state.priority, index));
                if layer.state.priority > entry.0 {
                    *entry = (layer.state.priority, index);
                }
            } else {
                active[index] = true;
            }
        }
        for (_, index) in groups.values() {
            active[*index] = true;
        }
        let replacement = replacement.map(|(_, index)| index);
        if let Some(index) = replacement {
            if layers[index].state.playback == Playback::OnceThenHide {
                active.fill(false);
            }
            active[index] = true;
        }
        let poses = layers
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                if !active[index] {
                    return None;
                }
                let delay = self.delay(layer);
                let layout = layer.visual.idle;
                let scaled = |elapsed: u64| {
                    (elapsed / delay).saturating_mul(u64::from(layout.ticks_per_frame))
                };
                let has_pause =
                    layer.state.pause_tag.is_some() || layer.state.pause_compare.is_some();
                if layer.state.playback == Playback::Loop && !has_pause {
                    let time = if layer.state.ticks_by_rate.is_some() {
                        scaled(now)
                    } else {
                        now
                    };
                    return Some(layer.pose_with_motion(time, firing, moving));
                }
                let pause = paused(layer, entity, host);
                let clock = self
                    .clocks
                    .entry((entity.handle, entity.template_id, index))
                    .or_insert(Clock {
                        elapsed: 0,
                        last: now,
                        paused: pause,
                        epoch: self.epoch,
                    });
                if !clock.paused {
                    clock.elapsed = clock.elapsed.saturating_add(now.saturating_sub(clock.last));
                }
                clock.last = now;
                clock.paused = pause;
                clock.epoch = self.epoch;
                let elapsed = if layer.state.ticks_by_rate.is_some() {
                    scaled(clock.elapsed)
                } else {
                    clock.elapsed
                };
                let end =
                    u64::from(layout.frames.saturating_sub(1)) * u64::from(layout.ticks_per_frame);
                let elapsed = if layer.state.playback == Playback::Loop {
                    elapsed
                } else {
                    elapsed.min(end)
                };
                if layer.state.playback == Playback::OnceThenHide
                    && let Some(seq) = &layer.visual.infantry
                {
                    return seq.action_pose(0, elapsed);
                }
                Some(VisualPose::Idle {
                    elapsed_frames: if layer.state.playback == Playback::Reverse {
                        end - elapsed
                    } else {
                        elapsed
                    },
                })
            })
            .collect();
        Selection { poses, replacement }
    }
}
