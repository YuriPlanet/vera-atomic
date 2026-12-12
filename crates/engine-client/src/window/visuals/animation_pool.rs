// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, observation-only independent and attached SHP animation instances.
#[cfg(test)]
mod tests;
use super::*;
use crate::visuals::{AnimationMode, AnimationTrigger};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ANIMATIONS: usize = 2048;
const CELL: f64 = 4_294_967_296.0;

fn opacity(base: u8, steps: bool, stage: u64, frames: u64) -> f32 {
    let fade = if steps {
        let progress = stage * 5;
        if progress > frames * 3 {
            0.25
        } else if progress > frames * 2 {
            0.5
        } else if progress > frames {
            0.75
        } else {
            1.0
        }
    } else {
        1.0
    };
    f32::from(base) / 100.0 * fade
}

#[derive(Clone)]
struct Instance {
    clip: usize,
    start: u64,
    position: [f32; 3],
    owner: Option<Handle>,
    offset: [f32; 3],
    attached: Option<usize>,
    started: bool,
    sequence: u32,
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
    pub cues: &'a [Cue],
    pub muzzles: &'a BTreeMap<(u64, u32), Point>,
    pub bounds: Option<CellBounds>,
}

#[derive(Default)]
pub(super) struct Pool {
    instances: Vec<Instance>,
    sounds: Vec<SoundEvent>,
    replaced: BTreeSet<(u64, u32)>,
}

impl Pool {
    pub fn copy_from(&mut self, old: &Self) {
        self.instances.clone_from(&old.instances);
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
            cues,
            muzzles,
            bounds,
        } = input;
        let defs = &config.animations;
        self.replaced.clear();
        if defs.clips.is_empty() {
            self.instances.clear();
            return Ok(0);
        }
        let now = frame.frame;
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
        let sounds = &mut self.sounds;
        self.instances.retain_mut(|item| {
            let Some(clip) = defs.clips.get(item.clip) else {
                return false;
            };
            if let Some(owner) = item.owner {
                let Some(entity) = entities.get(&owner) else {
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
                let pos = [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32);
                item.position = std::array::from_fn(|axis| pos[axis] + item.offset[axis]);
            }
            let duration = u64::from(clip.visual.idle.frames) * u64::from(clip.ticks);
            if item.attached.is_none() && now >= item.start && now - item.start >= duration {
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
        let mut attached: BTreeSet<_> = self
            .instances
            .iter()
            .filter_map(|item| Some((item.attached?, item.owner?)))
            .collect();
        if defs
            .by_key
            .range((AnimationTrigger::Attached, 0)..=(AnimationTrigger::Attached, u32::MAX))
            .next()
            .is_some()
        {
            for entity in &frame.entities {
                for &binding_id in defs
                    .by_key
                    .get(&(AnimationTrigger::Attached, entity.template_id))
                    .into_iter()
                    .flatten()
                {
                    let binding = &defs.bindings[binding_id];
                    if !attached.insert((binding_id, entity.handle)) {
                        continue;
                    }
                    if self.instances.len() >= MAX_ANIMATIONS {
                        dropped += 1;
                        continue;
                    }
                    let clip = binding.clips[entity.handle.0 as usize % binding.clips.len()];
                    self.instances.push(Instance {
                        clip,
                        start: now,
                        position: [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32),
                        owner: Some(entity.handle),
                        offset: [0.0; 3],
                        attached: Some(binding_id),
                        started: false,
                        sequence: 0,
                    });
                }
            }
        }
        for cue in cues {
            let key = match cue.kind {
                CueKind::WeaponFired { ability, .. } => (AnimationTrigger::WeaponFired, ability),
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
            for &binding_id in defs.by_key.get(&key).into_iter().flatten() {
                let binding = &defs.bindings[binding_id];
                let (point, owner) = match cue.kind {
                    CueKind::WeaponFired {
                        source,
                        ability,
                        source_pose,
                        ..
                    } if binding.trigger == AnimationTrigger::WeaponFired
                        && ability == binding.subject
                        && in_bounds(bounds, source_pose.position) =>
                    {
                        (
                            *muzzles
                                .get(&(cue.frame, cue.sequence))
                                .unwrap_or(&source_pose.position),
                            Some(source),
                        )
                    }
                    CueKind::ProjectileArrived { template, pose, .. }
                        if binding.trigger == AnimationTrigger::ProjectileArrived
                            && template == binding.subject =>
                    {
                        (pose.position, None)
                    }
                    CueKind::DamageApplied {
                        template,
                        pose: Some(pose),
                        ..
                    } if binding.trigger == AnimationTrigger::DamageApplied
                        && template == binding.subject =>
                    {
                        (pose.position, None)
                    }
                    CueKind::EntityDestroyed {
                        template,
                        pose: Some(pose),
                        warhead,
                        ..
                    } if binding.trigger == AnimationTrigger::EntityDestroyed
                        && template == binding.subject
                        && binding.warhead.is_none_or(|id| Some(id) == warhead) =>
                    {
                        (pose.position, None)
                    }
                    _ => continue,
                };
                if cue.frame > now
                    || !in_bounds(bounds, point)
                    || (binding.follow && owner.is_some_and(|id| !entities.contains_key(&id)))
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
                let clip = binding.clips[choice];
                let points: &[(i32, i32)] = if binding.footprint.is_empty() {
                    &[(0, 0)]
                } else {
                    &binding.footprint
                };
                for (index, &(x, y)) in points.iter().enumerate() {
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
                    let position = [
                        point.x as f64 / CELL + f64::from(x),
                        point.y as f64 / CELL + f64::from(y),
                        point.z as f64 / CELL,
                    ]
                    .map(|v| v as f32);
                    let owner = if binding.follow { owner } else { None };
                    let offset =
                        owner
                            .and_then(|id| entities.get(&id))
                            .map_or([0.0; 3], |entity| {
                                let p = [entity.x, entity.y, entity.z]
                                    .map(|v| (v as f64 / CELL) as f32);
                                std::array::from_fn(|axis| position[axis] - p[axis])
                            });
                    let start = cue
                        .frame
                        .saturating_add(index as u64 * u64::from(binding.delay));
                    let duration = u64::from(defs.clips[clip].visual.idle.frames)
                        * u64::from(defs.clips[clip].ticks);
                    if now >= start && now - start >= duration {
                        continue;
                    }
                    self.instances.push(Instance {
                        clip,
                        start,
                        position,
                        owner,
                        offset,
                        attached: None,
                        started: false,
                        sequence: cue.sequence,
                    });
                    self.replaced.insert((cue.frame, cue.sequence));
                }
            }
        }
        for item in &mut self.instances {
            let Some(clip) = defs.clips.get(item.clip) else {
                continue;
            };
            let elapsed = now.saturating_sub(item.start);
            if now < item.start {
                continue;
            }
            if !item.started {
                if self.sounds.len() < MAX_ANIMATIONS * 2 {
                    self.sounds.push(sound(
                        clip.name.clone(),
                        true,
                        now,
                        item.sequence,
                        item.position,
                    ));
                }
                item.started = true;
            }
            let visual = assets.resolve_animation(config, item.clip, elapsed)?;
            let stage = (elapsed / u64::from(clip.ticks)) % u64::from(clip.visual.idle.frames);
            let opacity = opacity(
                clip.opacity,
                clip.opacity_steps,
                stage,
                u64::from(clip.visual.idle.frames),
            );
            if let Some(shadow) = &visual.shadow {
                scene.instances.push(SpriteInstance {
                    entity: item.owner.unwrap_or(Handle(u64::MAX)),
                    frame: shadow.clone(),
                    position: item.position,
                    opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    depth_offset: 0.0,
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
                let mut position = item.position;
                let rise = f32::from(row) * height as f32;
                position[0] -= rise / 30.0;
                position[1] -= rise / 30.0;
                scene.instances.push(SpriteInstance {
                    entity: item.owner.unwrap_or(Handle(u64::MAX)),
                    frame: visual.frame.clone(),
                    position,
                    opacity,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    depth_offset: 0.0,
                    ignore_fog: false,
                });
            }
        }
        Ok(dropped)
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
