// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic presentation-only selection and clocks for named visual slots.
use super::observe;
mod activity;
#[path = "delivery.rs"]
mod delivery;
#[path = "factory_exit.rs"]
mod factory_exit;
mod notice;
mod rearm;
#[path = "building_replacements.rs"]
mod replacements;
use crate::{
    session::SessionHost,
    visuals::{ActivitySource, Placement, Playback, VisualConfig, VisualLayer, VisualPose},
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Clock {
    phase: super::phase::Phase,
    elapsed: u64,
    last: u64,
    paused: bool,
    epoch: u64,
}

impl Clock {
    fn new(now: u64) -> Self {
        Self {
            phase: Default::default(),
            elapsed: 0,
            last: now,
            paused: false,
            epoch: 0,
        }
    }

    fn advance(&mut self, now: u64, pause: bool, epoch: u64) -> u64 {
        if !self.paused {
            self.elapsed = self.elapsed.saturating_add(now.saturating_sub(self.last));
        }
        self.last = now;
        self.paused = pause;
        self.epoch = epoch;
        self.phase.elapsed(self.elapsed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Cadence {
    Cycle([u16; 6]),
    Delay([u16; 6], u32),
}
impl Cadence {
    fn of(layer: &VisualLayer) -> Option<Self> {
        layer.state.cycles.map(Self::Cycle).or_else(|| {
            layer
                .state
                .ticks_by_rate
                .map(|t| Self::Delay(t, layer.visual.idle.ticks_per_frame))
        })
    }
    fn at(self, rate: Option<usize>) -> u64 {
        match self {
            Self::Cycle(t) => u64::from(t[rate.unwrap_or(2)]),
            Self::Delay(t, default) => rate.map_or(u64::from(default), |i| u64::from(t[i])),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Slots {
    // Global loops share a phase across all entities with the same timing.
    loops: BTreeMap<(Cadence, u64), super::phase::Phase>,
    clocks: BTreeMap<(Handle, u32, usize), Clock>,
    epoch: u64,
    replacements: replacements::Observations,
    rearm: BTreeMap<Handle, rearm::Release>,
    event_frame: Option<(u64, Option<u32>)>,
    event_starts: BTreeSet<(Handle, Placement, Option<u32>)>,
    notices: BTreeMap<Handle, notice::Action>,
    deliveries: delivery::Services,
    activities: BTreeMap<(Handle, ActivitySource), activity::Work>,
    reports: activity::ReportsByBinding,
    exits: factory_exit::Exits,
    pub rate: Option<usize>,
}

pub(super) struct Selection {
    pub poses: Vec<Option<VisualPose>>,
    pub replacement: Option<usize>,
}

impl Selection {
    /// Check the final admitted layers. A hidden marker cannot displace a visible one.
    pub(super) fn origin(
        &self,
        layers: &[VisualLayer],
        index: usize,
        mut position: [f32; 3],
    ) -> [f32; 3] {
        let Some(pair) = &layers[index].state.pair_offset else {
            return position;
        };
        if self.poses.iter().enumerate().any(|(other, pose)| {
            other != index
                && pose.is_some()
                && layers[other]
                    .state
                    .pair_offset
                    .as_ref()
                    .is_some_and(|p| p.group == pair.group)
        }) {
            let [x, y] = pair.pixels;
            let dx = f32::from(x) / (2. * crate::HALF_WIDTH);
            let dy = f32::from(y) / (2. * crate::HALF_HEIGHT);
            position[0] += dy + dx;
            position[1] += dy - dx;
        }
        position
    }
}

fn delivery_time(
    entity: &Entity,
    host: Option<&SessionHost>,
    ages: &std::ops::Range<u32>,
) -> Option<u64> {
    let age = host?
        .sim()
        .delivery_age(engine_sim::EntityId::from_wire(entity.handle.0)?)?;
    ages.contains(&age).then(|| u64::from(age - ages.start))
}
fn matches(layer: &VisualLayer, entity: &Entity, host: Option<&SessionHost>) -> bool {
    let state = &layer.state;
    if (state.tag.is_some() || state.not_tag.is_some()) && host.is_none() {
        return false;
    }
    if state
        .delivery_age
        .as_ref()
        .is_some_and(|range| delivery_time(entity, host, range).is_none())
    {
        return false;
    }
    if let Some(water) = state.water_type {
        let Some(host) = host else {
            return false;
        };
        let cell = engine_map::CellCoord {
            x: (entity.x >> 32) as i32,
            y: (entity.y >> 32) as i32,
        };
        let node = engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(entity.surface_id),
            cell,
        };
        if host.map().surface_cell(node).is_none_or(|terrain| {
            if water < 0 {
                terrain.land_type == engine_schema::LandType::Water as u8
            } else {
                terrain.land_type != water as u8
            }
        }) {
            return false;
        }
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
            rate: previous.rate,
            replacements: previous.replacements.clone(),
            event_frame: previous.event_frame,
            ..Self::default()
        };
        if let (Some(old), Some(new)) = (old, new) {
            result.copy_releases(previous, old, new);
            result
                .activities
                .extend(previous.activities.iter().filter_map(|(&key, &work)| {
                    (old.layers(work.template) == new.layers(work.template)).then_some((key, work))
                }));
            result
                .notices
                .extend(previous.notices.iter().filter_map(|(&handle, &action)| {
                    let id = action.template;
                    (old.definition(id) == new.definition(id)).then_some((handle, action))
                }));
            let active: BTreeSet<_> = new
                .layers
                .iter()
                .flatten()
                .filter_map(Cadence::of)
                .collect();
            result.loops.extend(
                previous
                    .loops
                    .iter()
                    .filter_map(|(&key, &phase)| active.contains(&key.0).then_some((key, phase))),
            );
            for (&(handle, template, index), &clock) in &previous.clocks {
                let Some(layer) = old.layers(template).get(index) else {
                    continue;
                };
                if layer.state.activity.is_some() && old.layers(template) != new.layers(template) {
                    continue;
                }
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
    pub fn staged_product(&self, handle: Handle) -> bool {
        matches!(self.exits.occupants.get(&handle), Some(None))
    }
    pub fn exit_band(&self, handle: Handle) -> Option<crate::sprite::DisplayBand> {
        self.exits.occupants.get(&handle).copied().flatten()
    }
    pub fn exit_depth(&self, handle: Handle, now: u64) -> f32 {
        self.exits.exit_depth(handle, now)
    }

    pub fn exit_pose(&self, entity: &Entity, now: u64) -> Option<Entity> {
        self.deliveries
            .pose(entity)
            .or_else(|| self.exits.pose(entity, now))
    }
    pub fn retime(&mut self, cfg: &VisualConfig, now: u64, rate: Option<usize>) {
        for (&(_, template, index), clock) in &mut self.clocks {
            let layer = &cfg.layers(template)[index];
            if let Some(cadence) = Cadence::of(layer) {
                clock
                    .phase
                    .retime(clock.elapsed, cadence.at(self.rate), cadence.at(rate));
            }
        }
        for (&(cadence, offset), phase) in &mut self.loops {
            let now = now.saturating_add(offset);
            let (old, new) = (cadence.at(self.rate), cadence.at(rate));
            match cadence {
                Cadence::Cycle(_) => phase.retime_cycle(now, old, new),
                Cadence::Delay(..) => phase.retime(now, old, new),
            }
        }
    }
    fn delay(&self, layer: &VisualLayer) -> u64 {
        layer
            .state
            .ticks_by_rate
            .map_or(u64::from(layer.visual.idle.ticks_per_frame), |t| {
                Cadence::Delay(t, layer.visual.idle.ticks_per_frame).at(self.rate)
            })
    }
    pub fn begin(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.reports.clear();
    }
    pub fn observe(&mut self, config: Option<&VisualConfig>, frame: &RenderFramePacket) {
        if self.replacements.observe(config, frame)
            && let Some(config) = config
        {
            self.clocks.retain(|&(_, template, index), _| {
                config
                    .layers(template)
                    .get(index)
                    .is_none_or(|layer| !layer.state.playback.hides_on_end())
            });
        }
    }
    pub fn finish(&mut self) {
        self.clocks.retain(|_, clock| clock.epoch == self.epoch);
        self.rearm.retain(|_, release| release.epoch == self.epoch);
        self.notices.retain(|_, action| action.epoch == self.epoch);
        self.activities.retain(|_, work| work.epoch == self.epoch);
    }

    pub fn observe_cues(
        &mut self,
        config: Option<&VisualConfig>,
        frame: &RenderFramePacket,
        cues: &[Cue],
    ) -> bool {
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
            self.loops.clear();
            self.rearm.clear();
            self.notices.clear();
            self.activities.clear();
            self.exits = Default::default();
        }
        if valid && let Some(config) = config {
            self.exits
                .observe(config, frame, if fresh { cues } else { &[] });
        }
        if reset && let Some(config) = config {
            self.clocks.retain(|&(_, template, index), _| {
                config.layers(template).get(index).is_none_or(|layer| {
                    layer.state.event.is_none() && layer.state.activity.is_none()
                })
            });
        }
        // Remember rejected snapshots too, so correcting fog on the same frame
        // cannot replay a cue that was already observed with invalid visibility.
        self.event_frame = Some(current);
        if !valid || !fresh {
            return false;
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
                    CueKind::WeaponFired {
                        source,
                        source_template,
                        ability,
                        port: None,
                        ..
                    } => {
                        self.record_release(config, source, source_template, ability, cue.frame);
                    }
                    CueKind::BlueprintPlaced {
                        entity,
                        factory,
                        template,
                        ..
                    } => {
                        self.event_starts
                            .insert((entity, Placement::Blueprint, Some(template)));
                        if let Some(id) = factory {
                            self.event_starts.insert((id, Placement::Producer, None));
                        }
                    }
                    CueKind::UnitProduced { factory, .. } => {
                        self.event_starts
                            .insert((factory, Placement::Delivery, None));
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
        true
    }

    // Called once per accepted frame. A notice carries the observed template
    // and generation, so a later replacement cannot reuse this trigger.
    pub fn observe_notices(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&SessionHost>,
        mut accepted: impl FnMut(engine_sim::Notice),
    ) {
        let (Some(observer), Some(host)) = (frame.observer, host) else {
            return;
        };
        if frame.frame != host.sim().frame() {
            return;
        }
        for notice in host.sim().notices(engine_sim::HouseId(observer)) {
            if self.event_starts.insert((
                Handle(notice.anchor.to_wire()),
                Placement::Notice(notice.tag),
                Some(notice.template.0),
            )) {
                accepted(notice);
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
        let mut release = None;
        let progress = |ability| {
            host?
                .sim()
                .charge_elapsed(engine_sim::EntityId::from_wire(entity.handle.0)?, ability)
        };
        for (index, layer) in layers.iter().enumerate() {
            if let Some((_, Some(observer))) = self.event_frame
                && !entity.identity.controlled_by(observer)
            {
                use crate::visuals::Audience;
                match layer.state.audience {
                    Audience::All => {}
                    Audience::Owner => continue,
                    Audience::Allies
                        if !host.zip(entity.identity.known_house()).is_some_and(
                            |(h, owner)| {
                                h.sim().houses_are_allied(
                                    engine_sim::HouseId(observer),
                                    engine_sim::HouseId(owner),
                                ) == Some(true)
                            },
                        ) =>
                    {
                        continue;
                    }
                    Audience::Allies => {}
                }
            }
            if let Some(stage) = &layer.state.rearm
                && !release
                    .get_or_insert_with(|| self.release_progress(entity, host))
                    .is_some_and(|(weapon, left, total)| stage.matches(weapon, left, total))
            {
                continue;
            }
            if let Some(ability) = layer.state.sustain
                && host.and_then(|host| {
                    let (frame, observer) = self.event_frame?;
                    host.observed_sustain(frame, observer, entity.handle.0)
                }) != Some(ability)
            {
                continue;
            }
            if let Some(round) = layer.state.exhausted
                && !host
                    .zip(engine_sim::EntityId::from_wire(entity.handle.0))
                    .is_some_and(|(host, id)| host.sim().launch_exhausted(id, round) == Some(true))
            {
                continue;
            }
            if let Some(condition) = layer.state.condition {
                // A private predicate may read cargo. A spectator or enemy only sees the public fallback.
                let Some((_, Some(observer))) = self.event_frame else {
                    continue;
                };
                if !entity.identity.controlled_by(observer)
                    || !host
                        .zip(engine_sim::EntityId::from_wire(entity.handle.0))
                        .is_some_and(|(h, id)| {
                            h.sim()
                                .observe_entity_condition(
                                    engine_sim::HouseId(observer),
                                    id,
                                    condition,
                                    &mut 256,
                                )
                                .unwrap_or(false)
                        })
                {
                    continue;
                }
            }
            if let Some([i, count, phase]) = layer.state.variant
                && entity.handle.0.wrapping_add(u64::from(phase)) % u64::from(count) != u64::from(i)
            {
                continue;
            }
            if entity.blueprint_pending && !layer.show_blueprint {
                continue;
            }
            if layer.state.unloading.is_some_and(|filter| {
                !filter.matches(self.exits.unloading(entity.handle), host.map(|h| h.rules()))
            }) {
                continue;
            }
            if layer.state.charging.is_some_and(|a| progress(a).is_none()) {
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
            let activity_edge = if let Some(trigger) = layer.state.activity {
                let Some(start) = self.activity_trigger(entity, host, trigger.source, trigger.edge)
                else {
                    continue;
                };
                start
            } else {
                false
            };
            if layer.state.playback.hides_on_end() {
                let key = (entity.handle, entity.template_id, index);
                let triggered = activity_edge
                    || layer.state.event.is_some_and(|event| {
                        self.event_starts.contains(&(
                            entity.handle,
                            event,
                            matches!(event, Placement::Blueprint | Placement::Notice(_))
                                .then_some(entity.template_id),
                        ))
                    });
                if triggered {
                    self.clocks.remove(&key);
                }
                if !self.clocks.contains_key(&key)
                    && !layer
                        .state
                        .replaces
                        .is_some_and(|source| self.replacements.starts(source.0, entity))
                    && !triggered
                {
                    continue;
                }
                let duration = u64::from(layer.visual.idle.frames) * self.delay(layer);
                let pause = paused(layer, entity, host);
                let clock = self.clocks.entry(key).or_insert_with(|| Clock::new(now));
                if clock.advance(now, pause, self.epoch) >= duration {
                    self.clocks.remove(&key);
                    continue;
                }
            }
            // The trigger owns the start time. Switching a visible variant does not
            // create a second start or rewind an already running strip.
            if !matches(layer, entity, host) {
                continue;
            }
            if layer.state.replace_body {
                if replacement.is_none_or(|(priority, _)| layer.state.priority > priority) {
                    replacement = Some((layer.state.priority, index));
                }
            } else if !layer.claim_slot(index, &mut groups) {
                active[index] = true;
            }
        }
        for (_, index) in groups.values() {
            active[*index] = true;
        }
        let replacement = replacement.map(|(_, index)| index);
        if let Some(index) = replacement {
            // Construction and transformation hide the finished structure.
            // Transitions during normal operation retain independent attachments.
            let body = &layers[index].state;
            if body.playback.hides_on_end() && body.activity.is_none() {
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
                if let Some(range) = &layer.state.delivery_age {
                    return Some(VisualPose::Idle {
                        elapsed_frames: delivery_time(entity, host, range)?,
                    });
                }
                if let Some(ability) = layer.state.charging {
                    let end = u64::from(layout.frames.saturating_sub(1))
                        * u64::from(layout.ticks_per_frame);
                    return Some(VisualPose::Idle {
                        elapsed_frames: progress(ability)?.min(end),
                    });
                }
                let scaled = |elapsed: u64| {
                    (elapsed / delay).saturating_mul(u64::from(layout.ticks_per_frame))
                };
                let has_pause =
                    layer.state.pause_tag.is_some() || layer.state.pause_compare.is_some();
                if layer.state.playback == Playback::Loop
                    && !has_pause
                    && layer.state.activity.is_none()
                {
                    // Include the seeded stagger in the clock so a change in rate
                    // preserves each variant's progress, even while paused.
                    let offset = layer.state.variant.map_or(0, |[_, _, offset]| {
                        let seed = entity
                            .handle
                            .0
                            .wrapping_mul(0x9e3779b97f4a7c15)
                            .rotate_left(21);
                        seed.wrapping_add(u64::from(offset) * 17) % u64::from(layout.frames.max(1))
                    });
                    let now = now.saturating_add(offset);
                    let time = if let Some(cadence) = Cadence::of(layer) {
                        let phase = self.loops.entry((cadence, offset)).or_default();
                        match cadence {
                            Cadence::Cycle(_) => {
                                phase.cycle_frame(
                                    now,
                                    cadence.at(self.rate),
                                    u64::from(layout.frames),
                                ) * u64::from(layout.ticks_per_frame)
                            }
                            Cadence::Delay(..) => scaled(phase.elapsed(now)),
                        }
                    } else {
                        now
                    };
                    return Some(layer.pose_with_motion(time, firing, moving));
                }
                let pause = paused(layer, entity, host);
                let elapsed = self
                    .clocks
                    .entry((entity.handle, entity.template_id, index))
                    .or_insert_with(|| Clock::new(now))
                    .advance(now, pause, self.epoch);
                let elapsed = if layer.state.ticks_by_rate.is_some() {
                    scaled(elapsed)
                } else {
                    elapsed
                };
                let end =
                    u64::from(layout.frames.saturating_sub(1)) * u64::from(layout.ticks_per_frame);
                let elapsed = if layer.state.playback == Playback::Loop {
                    elapsed
                } else {
                    elapsed.min(end)
                };
                let elapsed = if layer.state.playback.reversed() {
                    end - elapsed
                } else {
                    elapsed
                };
                if layer.state.playback.hides_on_end()
                    && let Some(seq) = &layer.visual.infantry
                {
                    return seq.action_pose(0, elapsed);
                }
                Some(VisualPose::Idle {
                    elapsed_frames: elapsed,
                })
            })
            .collect();
        Selection { poses, replacement }
    }
}
