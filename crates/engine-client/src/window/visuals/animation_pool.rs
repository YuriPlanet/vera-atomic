// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, observation-only independent and attached SHP animation instances.
mod attachments;
#[cfg(test)]
mod tests;
use super::*;
use crate::visuals::{AnimationMode, AnimationTrigger};
use engine_render_proto::ObservedKey;
use std::collections::{BTreeMap, BTreeSet};

const MAX_ANIMATIONS: usize = 2048;
const CELL: f64 = 4_294_967_296.0;

#[derive(Clone)]
struct Instance {
    #[cfg(test)]
    observed_binding: Option<(usize, u32)>,
    #[cfg(test)]
    drawn: Option<(u64, bool)>,
    phase: super::phase::Phase,
    clip: usize,
    start: u64,
    position: [f32; 3],
    owner: Option<ObservedKey>,
    until_healed: u8,
    offset: [f32; 3],
    attached: Option<Attachment>,
    started: bool,
    marked: bool,
    sequence: u32,
}

#[derive(Clone, Copy)]
pub(super) struct ClipStamp {
    pub clip: usize,
    pub sequence: u32,
    pub position: [f32; 3],
}

impl Instance {
    fn stamp(&mut self, clip: &crate::visuals::AnimationClip, age: u64, out: &mut Vec<ClipStamp>) {
        if !self.marked
            && clip
                .smudge
                .as_ref()
                .is_some_and(|m| age >= clip.first_visit(m.frame))
        {
            self.marked = true;
            out.push(ClipStamp {
                clip: self.clip,
                sequence: self.sequence,
                position: self.position,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct Attachment {
    binding: usize,
    facing: u16,
    seat: Option<(usize, engine_sim::EntityId)>,
}

#[derive(Clone)]
pub(super) struct SoundEvent {
    pub name: String,
    pub start: bool,
    pub frame: u64,
    pub sequence: u32,
    pub position: Point,
}

pub(super) struct Input<'a> {
    pub frame: &'a RenderFramePacket,
    pub sim: Option<&'a engine_sim::Sim>,
    pub cues: &'a [Cue],
    pub muzzles: &'a BTreeMap<(u64, u32), Point>,
    pub bounds: Option<CellBounds>,
}

#[derive(Clone, Copy)]
struct TrailSample {
    key: ObservedKey,
    position: [i64; 3],
    age: Option<u32>,
}

#[derive(Default)]
pub(super) struct Pool {
    #[cfg(test)]
    pub audit_enabled: bool,
    instances: Vec<Instance>,
    pub(super) stamps: Vec<ClipStamp>,
    sounds: Vec<SoundEvent>,
    previous: BTreeMap<Handle, TrailSample>,
    last_frame: Option<(Option<u32>, u64)>,
    replaced: BTreeSet<(u64, u32)>,
}

impl Pool {
    pub(super) fn emit(
        &mut self,
        clip: usize,
        start: u64,
        position: [f32; 3],
        sequence: u32,
    ) -> usize {
        if self.instances.len() >= MAX_ANIMATIONS {
            return 1;
        }
        self.instances.push(Instance {
            #[cfg(test)]
            observed_binding: None,
            #[cfg(test)]
            drawn: None,
            phase: Default::default(),
            clip,
            start,
            position,
            owner: None,
            offset: [0.; 3],
            attached: None,
            until_healed: 0,
            started: false,
            marked: false,
            sequence,
        });
        0
    }
    pub(super) fn enter_tags(
        &mut self,
        config: &VisualConfig,
        mut entered: u64,
        now: u64,
        entity: &engine_render_proto::Entity,
        position: [f32; 3],
    ) -> (usize, u16) {
        let mut dropped = 0;
        let mut flash = 0;
        let defs = &config.animations;
        while entered != 0 {
            let tag = defs.watched_tags[entered.trailing_zeros() as usize];
            entered &= entered - 1;
            for &i in &defs.by_key[&(AnimationTrigger::TagEntered, tag)] {
                let b = &defs.bindings[i];
                flash = flash.max(b.flash_ticks);
                let seq = entity
                    .handle
                    .0
                    .wrapping_add(now)
                    .wrapping_add(u64::from(tag));
                let clip = b.clips[(seq % b.clips.len() as u64) as usize];
                let lost = self.emit(clip, now, position, seq as u32);
                #[cfg(test)]
                if lost == 0 {
                    self.instances.last_mut().unwrap().observed_binding = Some((i, tag));
                }
                if lost == 0 && b.follow {
                    self.instances.last_mut().unwrap().owner = Some(entity.observed_key());
                }
                dropped += lost;
            }
        }
        (dropped, flash)
    }
    pub fn retime(&mut self, cfg: &VisualConfig, now: u64, rate: Option<usize>) {
        for item in &mut self.instances {
            if let Some(age) = now.checked_sub(item.start) {
                item.phase
                    .retime_clip(age, &cfg.animations.clips[item.clip], rate);
            }
        }
    }

    pub fn copy_from(&mut self, old: &Self) {
        self.instances.clone_from(&old.instances);
        self.previous.clone_from(&old.previous);
        self.last_frame = old.last_frame;
    }

    pub(super) fn start_clip(&mut self, name: &str, now: u64, sequence: u32, position: [f32; 3]) {
        queue_start(&mut self.sounds, name, now, sequence, position);
    }

    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.sounds)
    }

    pub fn replaces(&self, cue: &Cue) -> bool {
        self.replaced.contains(&(cue.frame, cue.sequence))
    }

    pub fn update(
        &mut self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        scene: &mut SpriteScene,
        input: Input<'_>,
    ) -> Result<usize, VisualError> {
        let Input {
            frame,
            sim,
            cues,
            muzzles,
            bounds,
        } = input;
        let defs = &config.animations;
        self.replaced.clear();
        self.stamps.clear();
        if defs.clips.is_empty() {
            self.instances.clear();
            return Ok(0);
        }
        let now = frame.frame;
        if self
            .last_frame
            .is_some_and(|(who, t)| who != frame.observer || now < t)
        {
            self.instances.clear();
            self.sounds.clear();
            self.previous.clear();
        }
        let needs_entities = self.instances.iter().any(|item| item.owner.is_some())
            || defs
                .bindings
                .iter()
                .any(|binding| binding.follow || binding.trigger == AnimationTrigger::Attached);
        let entities: BTreeMap<_, _> = if needs_entities {
            frame
                .entities
                .iter()
                .map(|entity| (entity.handle, entity))
                .collect()
        } else {
            BTreeMap::new()
        };
        let active = |binding: usize, entity: &engine_render_proto::Entity| {
            defs.bindings[binding].status.is_none_or(|status| {
                entity.identity.identified()
                    && !entity.blueprint_pending
                    && sim
                        .zip(engine_sim::EntityId::from_wire(entity.handle.0))
                        .is_some_and(|(s, id)| {
                            s.status_visible_to(frame.observer.map(engine_sim::HouseId), id, status)
                        })
            })
        };
        let sounds = &mut self.sounds;
        self.instances.retain_mut(|item| {
            let Some(clip) = defs.clips.get(item.clip) else {
                return false;
            };
            if let Some(owner) = item.owner {
                let Some(entity) = entities.get(&owner.handle).filter(|e| {
                    e.observed_key() == owner
                        && below(e.health, item.until_healed)
                        && item.attached.is_none_or(|a| {
                            active(a.binding, e)
                                && a.seat.is_none_or(|(seat, member)| {
                                    attachments::member(frame, sim, e, seat) == Some(member)
                                })
                        })
                }) else {
                    if item.started && sounds.len() < MAX_ANIMATIONS * 2 {
                        sounds.push(sound(
                            clip.name.clone(),
                            false,
                            now,
                            item.sequence,
                            item.position,
                        ));
                    }
                    return false;
                };
                if let Some(a) = &mut item.attached {
                    a.facing = entity.facing;
                }
                let pos = [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32);
                item.position = std::array::from_fn(|axis| pos[axis] + item.offset[axis]);
            }
            let duration = clip.duration();
            if item
                .attached
                .is_none_or(|a| defs.bindings[a.binding].pulse.is_some())
                && now >= item.start
                && item.phase.elapsed(now - item.start) >= duration
            {
                // A skipped draw must still consume a crossed mark at most once.
                item.stamp(clip, duration, &mut self.stamps);
                if item.started && sounds.len() < MAX_ANIMATIONS * 2 {
                    sounds.push(sound(
                        clip.name.clone(),
                        false,
                        now,
                        item.sequence,
                        item.position,
                    ));
                }
                return false;
            }
            true
        });
        let mut dropped = 0;
        let advance = self.last_frame != Some((frame.observer, now));
        if advance
            && defs
                .by_key
                .range(
                    (AnimationTrigger::FlightTrail, 0)..=(AnimationTrigger::FlightTrail, u32::MAX),
                )
                .next()
                .is_some()
        {
            if !self
                .last_frame
                .is_some_and(|(_, t)| t.checked_add(1) == Some(now))
            {
                self.previous.clear();
            }
            let mut next = BTreeMap::new();
            for e in &frame.entities {
                let Some(ids) = defs
                    .by_key
                    .get(&(AnimationTrigger::FlightTrail, e.template_id))
                else {
                    continue;
                };
                let current = [e.x, e.y, e.z];
                let key = e.observed_key();
                let previous = self
                    .previous
                    .get(&e.handle)
                    .filter(|s| s.key == key)
                    .map(|s| (s.position, s.age));
                let clock = sim.filter(|_| e.identity.identified()).and_then(|sim| {
                    let id = engine_sim::EntityId::from_wire(e.handle.0)?;
                    (sim.template(id)?.0 == e.template_id).then(|| sim.staged_launch_clock(id))?
                });
                next.insert(
                    e.handle,
                    TrailSample {
                        key,
                        position: current,
                        age: clock.map(|(a, _)| a),
                    },
                );
                for &i in ids {
                    let b = &defs.bindings[i];
                    let Some(trail) = b.trail else {
                        continue;
                    };
                    let Some((slot, point)) = trail.sample(now, previous, current, clock) else {
                        continue;
                    };
                    if !in_bounds(
                        bounds,
                        Point {
                            x: point[0],
                            y: point[1],
                            z: point[2],
                        },
                    ) {
                        continue;
                    }
                    let position = std::array::from_fn(|j| {
                        (point[j] as f64 / CELL) as f32 + f32::from(trail.offset[j]) / 256.
                    });
                    let clip =
                        b.clips[(e.handle.0.wrapping_add(slot) % b.clips.len() as u64) as usize];
                    let lost = self.emit(clip, now, position, e.handle.0 as u32);
                    #[cfg(test)]
                    if lost == 0 {
                        self.instances.last_mut().unwrap().observed_binding =
                            Some((i, e.template_id));
                    }
                    dropped += lost;
                }
            }
            self.previous = next;
        }
        dropped += self.attach(frame, sim, config, advance, active);
        self.last_frame = Some((frame.observer, now));
        for cue in cues {
            let key = match cue.kind {
                CueKind::WeaponFired { ability, .. } => (AnimationTrigger::WeaponFired, ability),
                CueKind::ProjectileLaunched { template, .. } => {
                    (AnimationTrigger::ProjectileLaunched, template)
                }
                CueKind::ProjectileArrived { template, .. } => {
                    (AnimationTrigger::ProjectileArrived, template)
                }
                CueKind::DamageApplied { template, .. } => {
                    (AnimationTrigger::DamageApplied, template)
                }
                CueKind::EntityDestroyed { template, .. } => {
                    (AnimationTrigger::EntityDestroyed, template)
                }
                _ => continue,
            };
            let replacement = match cue.kind {
                CueKind::EntityDestroyed {
                    template, warhead, ..
                } => defs.death_replacement(template, warhead),
                _ => None,
            };
            if replacement.is_some() {
                // Even at capacity, do not turn the replacement into a generic explosion.
                self.replaced.insert((cue.frame, cue.sequence));
            }
            let by_warhead = match cue.kind {
                CueKind::DamageApplied { hit, .. } => {
                    hit.warhead.and_then(|id| defs.by_damage_warhead.get(&id))
                }
                _ => None,
            };
            for &binding_id in defs
                .by_key
                .get(&key)
                .into_iter()
                .chain(by_warhead)
                .flatten()
            {
                if replacement.is_some_and(|id| id != binding_id) {
                    continue;
                }
                let binding = &defs.bindings[binding_id];
                let mut threshold = 0;
                let (point, owner) = match cue.kind {
                    CueKind::WeaponFired {
                        source,
                        aim,
                        source_pose,
                        ..
                    } if binding.trigger == AnimationTrigger::WeaponFired
                        && in_bounds(bounds, source_pose.position) =>
                    {
                        if binding.at_aim {
                            (aim.position, None)
                        } else {
                            (
                                *muzzles
                                    .get(&(cue.frame, cue.sequence))
                                    .unwrap_or(&source_pose.position),
                                Some(source),
                            )
                        }
                    }
                    CueKind::ProjectileLaunched { pose, .. }
                        if binding.trigger == AnimationTrigger::ProjectileLaunched =>
                    {
                        (pose.position, None)
                    }
                    CueKind::ProjectileArrived {
                        pose, contact_land, ..
                    } if binding.trigger == AnimationTrigger::ProjectileArrived => {
                        if let Some(lands) = binding.contact_land
                            && !contact_land.is_some_and(|code| lands.contains_code(code))
                        {
                            continue;
                        }
                        (pose.position, None)
                    }
                    CueKind::DamageApplied {
                        entity,
                        pose: Some(pose),
                        hit,
                        ..
                    } if binding.trigger == AnimationTrigger::DamageApplied
                        && binding.warhead.is_none_or(|id| Some(id) == hit.warhead) =>
                    {
                        let Some(crossed) = binding.hit.crossing(hit) else {
                            continue;
                        };
                        threshold = crossed;
                        (pose.position, Some(entity))
                    }

                    CueKind::EntityDestroyed {
                        pose: Some(pose),
                        warhead,
                        ..
                    } if binding.trigger == AnimationTrigger::EntityDestroyed
                        && binding.warhead.is_none_or(|id| Some(id) == warhead) =>
                    {
                        (pose.position, None)
                    }
                    _ => continue,
                };
                if cue.frame > now
                    || !in_bounds(bounds, point)
                    || (binding.follow
                        && owner.is_some_and(|id| {
                            entities
                                .get(&id)
                                .is_none_or(|e| !below(e.health, threshold))
                        }))
                {
                    continue;
                }
                let choice = if binding.by_facing {
                    let CueKind::WeaponFired {
                        source_pose,
                        aim,
                        facing,
                        ..
                    } = cue.kind
                    else {
                        continue;
                    };
                    let from = source_pose.position;
                    let to = aim.position;
                    let yaw =
                        super::animation::heading([from.x, from.y], [to.x, to.y]).unwrap_or(facing);
                    // Map +X is screen SE. The configured ring starts at screen north.
                    ((usize::from(yaw) + 4096) / 8192 + 3) & 7
                } else {
                    cue.sequence as usize % binding.clips.len()
                };

                let points: &[(i32, i32)] = if binding.footprint.is_empty() {
                    &[(0, 0)]
                } else {
                    &binding.footprint
                };
                for (index, &(x, y)) in points.iter().enumerate() {
                    let mut choice = choice;
                    let mut jitter = [0.; 2];
                    if binding.trigger == AnimationTrigger::DamageApplied
                        && (!binding.footprint.is_empty()
                            || binding.hit.chance < 100
                            || binding.hit.scatter != 0)
                    {
                        let entropy = engine_math::mix_u64(
                            cue.frame ^ (u64::from(cue.sequence) << 32) ^ index as u64,
                        );
                        if entropy % 100 >= u64::from(binding.hit.chance) {
                            continue;
                        }
                        choice = (entropy >> 8) as usize % binding.clips.len();
                        let angle = ((entropy >> 48) as f32) * std::f32::consts::TAU / 65536.;
                        let r = f32::from(binding.hit.scatter) / 256.;
                        jitter = [angle.cos() * r, angle.sin() * r];
                    }
                    let clip = binding.clips[choice];
                    let Some(cell_x) = ((point.x >> 32) as i32).checked_add(x) else {
                        continue;
                    };
                    let Some(cell_y) = ((point.y >> 32) as i32).checked_add(y) else {
                        continue;
                    };
                    if !bounds.is_some_and(|bounds| {
                        bounds
                            .index(CellCoord {
                                x: cell_x,
                                y: cell_y,
                            })
                            .is_some()
                    }) {
                        continue;
                    }
                    if self.instances.len() >= MAX_ANIMATIONS {
                        dropped += 1;
                        continue;
                    }
                    let mut position = [
                        point.x as f64 / CELL + f64::from(x),
                        point.y as f64 / CELL + f64::from(y),
                        point.z as f64 / CELL,
                    ]
                    .map(|v| v as f32);
                    position[0] += jitter[0];
                    position[1] += jitter[1];
                    let owner = owner
                        .filter(|_| binding.follow)
                        .and_then(|id| entities.get(&id));
                    let offset = owner.map_or([0.0; 3], |entity| {
                        let p = [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32);
                        std::array::from_fn(|axis| position[axis] - p[axis])
                    });
                    let start = cue
                        .frame
                        .saturating_add(index as u64 * u64::from(binding.delay));
                    let duration = defs.clips[clip].duration();
                    if now >= start && now - start >= duration {
                        continue;
                    }
                    self.instances.push(Instance {
                        #[cfg(test)]
                        observed_binding: Some((binding_id, key.1)),
                        #[cfg(test)]
                        drawn: None,
                        phase: Default::default(),
                        clip,
                        start,
                        position,
                        owner: owner.map(|e| e.observed_key()),
                        offset,
                        attached: None,
                        until_healed: threshold,
                        started: false,
                        marked: false,
                        sequence: cue.sequence,
                    });
                    self.replaced.insert((cue.frame, cue.sequence));
                }
            }
        }
        self.draw_from(0, now, config, assets, scene)?;
        Ok(dropped)
    }

    pub(super) fn len(&self) -> usize {
        self.instances.len()
    }

    // Fragment trails are emitted after cue processing. Draw only the new suffix
    // so that frame zero is visible even when one render equals one logic tick.
    #[cfg(test)]
    pub(super) fn audit(
        &self,
        audit: &mut crate::visuals::audit::Recorder,
        config: &VisualConfig,
        now: u64,
    ) {
        for item in &self.instances {
            if let Some((tick, visible)) = item.drawn
                && tick == now
            {
                let id = item.owner.map_or(u64::from(item.sequence), |e| e.handle.0);
                audit.clip(config, item.clip, item.observed_binding, id, visible);
            }
        }
    }

    pub(super) fn draw_from(
        &mut self,
        first: usize,
        now: u64,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        scene: &mut SpriteScene,
    ) -> Result<(), VisualError> {
        for item in &mut self.instances[first..] {
            let Some(clip) = config.animations.clips.get(item.clip) else {
                continue;
            };
            let elapsed = item.phase.elapsed(now.saturating_sub(item.start));
            if now < item.start {
                continue;
            }
            item.stamp(clip, elapsed, &mut self.stamps);
            if !item.started {
                queue_start(
                    &mut self.sounds,
                    &clip.name,
                    now,
                    item.sequence,
                    item.position,
                );
                item.started = true;
            }
            let (stage, point) = if let Some(a) = item.attached
                && let Some(rows) = &config.animations.bindings[a.binding].rows
            {
                let seed = item.owner.map_or(0, |e| e.handle.0) ^ item.start.rotate_left(7);
                (rows.stage(elapsed, a.facing, seed), item.position)
            } else {
                clip.sample(elapsed, item.sequence, item.position)
            };
            let visual = assets.animation_frame(config, item.clip, stage)?;
            let opacity = visual.opacity;
            #[cfg(test)]
            if self.audit_enabled {
                item.drawn = Some((
                    now,
                    opacity > 0.
                        && visual
                            .frame
                            .rgba()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p[3] > 0),
                ));
            }
            if let Some(shadow) = &visual.shadow {
                scene.instances.push(SpriteInstance {
                    entity: item.owner.map_or(Handle(u64::MAX), |o| o.handle),
                    frame: shadow.clone(),
                    position: point,
                    opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                });
            }
            let height = if clip.mode == AnimationMode::Tiled {
                let first = assets.resolve_animation(config, item.clip, 0)?;
                if first.opacity > 0.0 {
                    first.frame.height
                } else {
                    0
                }
            } else {
                0
            };
            let count = if clip.mode == AnimationMode::Tiled && height != 0 {
                clip.tiles
            } else {
                1
            };
            for row in 0..count {
                let mut position = point;
                let rise = f32::from(row) * height as f32;
                position[0] -= rise / 30.0;
                position[1] -= rise / 30.0;
                scene.instances.push(SpriteInstance {
                    entity: item.owner.map_or(Handle(u64::MAX), |o| o.handle),
                    frame: visual.frame.clone(),
                    position,
                    opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: clip.visual.display_layer.unwrap_or(
                        if item.owner.is_some() || clip.mode == AnimationMode::Flat {
                            crate::sprite::DisplayBand::Ground
                        } else {
                            crate::sprite::DisplayBand::Air
                        },
                    ),
                    depth_offset: item
                        .attached
                        .filter(|a| a.seat.is_some())
                        .and_then(|a| config.animations.bindings[a.binding].pulse)
                        .map_or(0., |pulse| f32::from(pulse.port_lift)),
                    color_mask: [0; 3],
                    ignore_fog: false,
                });
            }
        }
        Ok(())
    }
}

fn queue_start(
    sounds: &mut Vec<SoundEvent>,
    name: &str,
    now: u64,
    sequence: u32,
    position: [f32; 3],
) {
    if sounds.len() < MAX_ANIMATIONS * 2 {
        sounds.push(sound(name.to_owned(), true, now, sequence, position));
    }
}

fn sound(name: String, start: bool, frame: u64, sequence: u32, position: [f32; 3]) -> SoundEvent {
    SoundEvent {
        name,
        start,
        frame,
        sequence,
        position: Point {
            x: (f64::from(position[0]) * CELL) as i64,
            y: (f64::from(position[1]) * CELL) as i64,
            z: (f64::from(position[2]) * CELL) as i64,
        },
    }
}

fn below(health: Option<engine_render_proto::Gauge>, threshold: u8) -> bool {
    threshold == 0
        || health.is_some_and(|hp| {
            hp.current > 0
                && i128::from(hp.current) * 100 < i128::from(threshold) * i128::from(hp.maximum)
        })
}

fn in_bounds(bounds: Option<CellBounds>, point: Point) -> bool {
    bounds.is_some_and(|bounds| {
        bounds
            .index(CellCoord {
                x: (point.x >> 32) as i32,
                y: (point.y >> 32) as i32,
            })
            .is_some()
    })
}
