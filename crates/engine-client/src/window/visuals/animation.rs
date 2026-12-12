// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-owned animation clocks keyed by the full observed entity handle.
use super::world;
use crate::{
    presentation::can_interpolate,
    sprite::{SpriteInstance, SpriteScene},
    visuals::{Remap, VisualAssets, VisualConfig, VisualError, VisualLayer, VisualPose},
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};
use std::collections::BTreeMap;

const AIM_TICKS: u64 = 12;
const TURN_PER_FRAME: u64 = 4_096;
const MAX_DEATH_CLIPS: usize = 512;

#[derive(Clone, Copy)]
struct Shot {
    template: u32,
    frame: u64,
    sequence: u32,
    expires: u64,
    target: Option<Handle>,
    aim: [i64; 2],
    facing: u16,
    origin: [i64; 2],
    offset_launch: Option<Point>,
    last_seen: Option<u64>,
}

#[derive(Clone, Copy)]
struct Observation {
    entity: Entity,
    frame: u64,
    move_heading: Option<u16>,
    hurt: Option<u64>,
    idle_since: u64,
    moving_since: Option<u64>,
}

#[derive(Clone, Copy)]
struct Death {
    entity: Entity,
    frame: u64,
    warhead: Option<u32>,
    action: Option<u8>,
    duration: u64,
}

#[derive(Default)]
pub(super) struct Animation {
    shots: BTreeMap<Handle, Shot>,
    observed: BTreeMap<Handle, Observation>,
    deaths: Vec<Death>,
    targets: Vec<(Handle, [i64; 2])>,
    aims: BTreeMap<Handle, [i64; 2]>,
    vehicle_motion: super::vehicle_motion::VehicleMotion,
}

pub(super) struct Animated {
    pub entity: Entity,
    pub previous_body_facing: Option<u16>,
    pub previous_turret_facing: Option<u16>,
    pub firing_since: Option<u64>,
    pub moving_since: Option<u64>,
    pub reaction: Option<crate::visuals::VisualPose>,
    pub rock: Option<([i16; 2], [i16; 2])>,
}

impl Animated {
    pub fn layer_anchor(&self, layer: &VisualLayer, now: u64, mut position: [f32; 3]) -> [f32; 3] {
        if let Some(recoil) = layer.recoil
            && let Some(elapsed) = self.firing_since.and_then(|start| now.checked_sub(start))
            && elapsed < u64::from(recoil.ticks)
        {
            let facing = if layer.turret_facing {
                self.entity.turret_facing.unwrap_or(self.entity.facing)
            } else {
                self.entity.facing
            };
            let angle = f32::from(facing) * std::f32::consts::TAU / 65_536.0;
            let (sin, cos) = angle.sin_cos();
            let fraction = 1.0 - elapsed as f32 / f32::from(recoil.ticks);
            let offset = f32::from(recoil.distance_leptons) * fraction / 256.0;
            position[0] -= cos * offset;
            position[1] -= sin * offset;
        }
        position
    }
}

/// The shortest signed arc, including a stable half-turn tie.
fn turn(previous: u16, desired: u16, frames: u64) -> u16 {
    turn_by(previous, desired, frames, TURN_PER_FRAME)
}

fn turn_by(previous: u16, desired: u16, frames: u64, per_frame: u64) -> u16 {
    let delta = i32::from(desired.wrapping_sub(previous) as i16);
    let limit = frames.saturating_mul(per_frame).min(32_768) as i32;
    previous.wrapping_add(delta.clamp(-limit, limit) as u16)
}

pub(super) fn heading(from: [i64; 2], to: [i64; 2]) -> Option<u16> {
    let [dx, dy] = std::array::from_fn(|axis| i128::from(to[axis]) - i128::from(from[axis]));
    if dx == 0 && dy == 0 {
        return None;
    }
    let angle = (dy as f64).atan2(dx as f64);
    Some((angle * (65_536.0 / std::f64::consts::TAU)).round() as i32 as u16)
}

impl Animation {
    pub fn copy_transients(&mut self, previous: &Self) {
        self.shots.clone_from(&previous.shots);
        self.observed.clone_from(&previous.observed);
        self.vehicle_motion.clone_from(&previous.vehicle_motion);
        self.deaths.clone_from(&previous.deaths);
    }

    pub fn begin(&mut self, now: u64, config: Option<&VisualConfig>) {
        if let Some(config) = config {
            self.shots.retain(|_, shot| {
                shot.frame <= now
                    && now < shot.expires
                    && config.definition(shot.template).is_some()
            });
            self.deaths.retain(|death| {
                now.checked_sub(death.frame)
                    .is_some_and(|elapsed| elapsed < death.duration)
                    && config
                        .definition(death.entity.template_id)
                        .is_some_and(|def| {
                            death.action.map_or_else(
                                || def.death_layout(death.warhead).is_some(),
                                |action| {
                                    def.infantry
                                        .as_ref()
                                        .and_then(|sequence| sequence.layout(action))
                                        .is_some()
                                },
                            )
                        })
            });
        } else {
            self.shots.clear();
            self.observed.clear();
            self.deaths.clear();
        }
    }

    pub fn capture(
        &mut self,
        config: &VisualConfig,
        cue: &Cue,
        now: u64,
        on_map: bool,
        host: Option<&crate::session::SessionHost>,
        water: Option<&super::infantry::WaterIndex>,
    ) -> usize {
        let Some(elapsed) = now.checked_sub(cue.frame) else {
            return 0;
        };
        match cue.kind {
            CueKind::WeaponFired {
                source,
                source_template,
                source_pose,
                target,
                aim,
                facing,
                ..
            } => {
                let layers = config.layers(source_template);
                let recoil = layers
                    .iter()
                    .filter_map(|layer| layer.recoil.map(|kick| u64::from(kick.ticks)))
                    .max()
                    .unwrap_or(0);
                let aiming = if layers.iter().any(|layer| layer.turret_facing) {
                    AIM_TICKS
                } else {
                    0
                };
                let duration = config
                    .fire_duration(source_template)
                    .unwrap_or(0)
                    .max(recoil)
                    .max(aiming)
                    .max(u64::from(config.definition(source_template).is_some_and(
                        |def| {
                            def.vehicle_motion
                                .is_some_and(|motion| motion.rock_scale != 0.0)
                        },
                    )));
                if elapsed < duration {
                    if self.shots.len() >= engine_sim::MAX_ENTITIES
                        && !self.shots.contains_key(&source)
                    {
                        return 1;
                    }
                    let Point { x, y, .. } = aim.position;
                    self.shots.insert(
                        source,
                        Shot {
                            template: source_template,
                            frame: cue.frame,
                            sequence: cue.sequence,
                            expires: cue.frame.saturating_add(duration),
                            target: target.filter(|_| aiming != 0),
                            aim: [x, y],
                            facing,
                            origin: [source_pose.position.x, source_pose.position.y],
                            offset_launch: None,
                            last_seen: None,
                        },
                    );
                }
            }
            CueKind::EntityDestroyed {
                entity: handle,
                template,
                pose,
                warhead,
            } => {
                self.shots.remove(&handle);
                let previous = self.observed.remove(&handle);
                let Some((def, pose)) = config.definition(template).zip(pose) else {
                    return 0;
                };
                if !on_map {
                    return 0;
                }
                let previous = previous.filter(|sample| sample.entity.template_id == template);
                if previous.is_none() && def.remap == Remap::House {
                    // A cue for a unit created and removed between observations
                    // does not identify its faction. Its optional flare still plays.
                    return 0;
                }
                let entity = Entity {
                    handle,
                    x: pose.position.x,
                    y: pose.position.y,
                    z: pose.position.z,
                    layer: pose.layer,
                    surface_id: pose.surface_id,
                    facing: previous.map_or(0, |sample| sample.entity.facing),
                    house: previous.map_or(0, |sample| sample.entity.house),
                    template_id: template,
                    blueprint_pending: false,
                    health: None,
                    turret_facing: None,
                    teleport_seq: None,
                };
                let Some((action, duration)) =
                    super::infantry::death_selection(host, water, def, &entity, warhead)
                else {
                    return 0;
                };
                if elapsed >= duration {
                    return 0;
                }
                if self.deaths.len() == MAX_DEATH_CLIPS {
                    return 1;
                }
                self.deaths.push(Death {
                    entity,
                    frame: cue.frame,
                    warhead,
                    action,
                    duration,
                });
            }
            _ => {}
        }
        0
    }

    pub fn index_targets(&mut self, frame: &RenderFramePacket) {
        self.targets.clear();
        self.aims.clear();
        if self
            .shots
            .values()
            .any(|shot| shot.target.is_some() && frame.frame.saturating_sub(shot.frame) < AIM_TICKS)
            || !frame.aim_intents.is_empty()
        {
            self.targets.extend(
                frame
                    .entities
                    .iter()
                    .map(|entity| (entity.handle, [entity.x, entity.y])),
            );
            self.targets.sort_unstable_by_key(|&(handle, _)| handle);
        }
        for intent in frame.aim_intents.iter() {
            let point = match intent.target {
                engine_render_proto::AimTarget::Entity(handle) => self.target(Some(handle)),
                engine_render_proto::AimTarget::Cell { x, y } => Some([
                    (i64::from(x) << 32) + (1_i64 << 31),
                    (i64::from(y) << 32) + (1_i64 << 31),
                ]),
            };
            if let Some(point) = point {
                self.aims.insert(intent.source, point);
            }
        }
    }

    /// Projectile birth may be observed before WeaponFired in the same frame.
    /// Match after both cues are available so the barrel uses the committed aim.
    pub fn observe_offset_launches(&mut self, cues: &[Cue], now: u64) {
        for cue in cues.iter().filter(|cue| cue.frame == now) {
            if let CueKind::ProjectileLaunched {
                source,
                source_pose,
                pose,
                target,
                aim,
                ..
            } = cue.kind
                && pose.position != source_pose.position
                && let Some(shot) = self.shots.get_mut(&source)
                && shot.frame == now
                && shot.target == target
                && shot.origin == [source_pose.position.x, source_pose.position.y]
                && (target.is_some() || shot.aim == [aim.x, aim.y])
            {
                shot.offset_launch = Some(pose.position);
                shot.aim = [aim.x, aim.y];
            }
        }
    }

    pub fn sample(&mut self, config: &VisualConfig, mut entity: Entity, now: u64) -> Animated {
        let def = config
            .definition(entity.template_id)
            .expect("observed visual definition");
        let layers = config.layers(entity.template_id);
        let logical_facing = entity.facing;
        let turret = layers.iter().any(|layer| layer.turret_facing);
        let body_turn = def.body_turn_per_tick != 0;
        let sample_body = body_turn
            || def.voxel_pose.is_some_and(|settings| settings.slerp)
            || layers.iter().any(|layer| {
                layer.turret_facing
                    && layer
                        .visual
                        .voxel_pose
                        .is_some_and(|settings| settings.turret_offset != [0; 3])
            });
        let track = body_turn
            || sample_body
            || turret
            || def.infantry.is_some()
            || def.has_move()
            || def.death_duration().is_some()
            || layers.iter().any(VisualLayer::has_move);
        let handle = entity.handle;
        let xy = [entity.x, entity.y];
        let previous = track.then(|| self.observed.get(&handle).copied()).flatten();
        let continuous = previous.filter(|sample| {
            sample.frame <= now
                && sample.entity.template_id == entity.template_id
                && (can_interpolate(&sample.entity, &entity)
                    || (def.infantry.is_some()
                        && sample.entity.teleport_seq == entity.teleport_seq
                        && [sample.entity.x, sample.entity.y] == xy))
        });
        if body_turn && let Some(old) = continuous {
            entity.facing = turn_by(
                old.entity.facing,
                entity.facing,
                now - old.frame,
                u64::from(def.body_turn_per_tick),
            );
        }
        let shot = self
            .shots
            .get_mut(&handle)
            .filter(|shot| {
                shot.template == entity.template_id
                    && (previous.is_none()
                        || continuous.is_some()
                        || (shot.frame == now && shot.origin == xy))
            })
            .map(|shot| {
                shot.last_seen = Some(now);
                *shot
            });
        let mut moving_since = None;
        let fire = shot.filter(|shot| shot.frame == now);
        let fired = fire.map(|shot| (shot.frame, shot.sequence));
        let offset_fire_aim = fire
            .filter(|shot| turret && shot.offset_launch.is_some())
            .map(|shot| heading(shot.origin, shot.aim).unwrap_or(shot.facing));
        let aim = offset_fire_aim
            .or_else(|| self.aims.get(&handle).and_then(|&point| heading(xy, point)))
            .or_else(|| {
                fire.map(|shot| {
                    heading(xy, self.target(shot.target).unwrap_or(shot.aim)).unwrap_or(shot.facing)
                })
            });
        let motion = self
            .vehicle_motion
            .sample(&entity, now, def.vehicle_motion, aim, fired);
        let mut reaction = None;
        if track {
            let move_heading = continuous.and_then(|old| {
                if old.frame == now {
                    old.move_heading
                } else {
                    heading([old.entity.x, old.entity.y], xy)
                }
            });
            moving_since =
                move_heading.map(|_| continuous.and_then(|old| old.moving_since).unwrap_or(now));
            if def.infantry.is_some() && moving_since.is_none() {
                // A stationary body's grid facing need not follow its attack.
                // Keep the committed bearing through idle, never across a sight gap.
                entity.facing = shot
                    .and_then(|s| heading(s.origin, s.aim))
                    .or_else(|| continuous.map(|last| last.entity.facing))
                    .unwrap_or(logical_facing);
            }
            if turret && let Some(turret) = offset_fire_aim.or(motion.turret) {
                entity.turret_facing = Some(turret);
            } else if turret && entity.turret_facing.is_none() {
                let desired = self
                    .aims
                    .get(&handle)
                    .and_then(|&point| heading(xy, point))
                    .or_else(|| {
                        shot.filter(|shot| now.saturating_sub(shot.frame) < AIM_TICKS)
                            .and_then(|shot| {
                                heading(xy, self.target(shot.target).unwrap_or(shot.aim))
                            })
                    })
                    .or(move_heading)
                    .unwrap_or(logical_facing);
                let yaw = continuous
                    .and_then(|old| old.entity.turret_facing)
                    .unwrap_or(logical_facing);
                entity.turret_facing = Some(turn(
                    yaw,
                    desired,
                    continuous.map_or(1, |old| now - old.frame),
                ));
            }
            let hurt = continuous.and_then(|old| {
                if old
                    .entity
                    .health
                    .zip(entity.health)
                    .is_some_and(|(before, after)| after.current < before.current)
                {
                    Some(now)
                } else {
                    old.hurt
                }
            });
            let idle_since = continuous
                .filter(|_| moving_since.is_none() && fired.is_none())
                .map_or(now, |old| old.idle_since);
            if let Some(seq) = &def.infantry
                && def.action_tags.is_empty()
            {
                reaction = super::infantry::reaction(
                    seq,
                    now,
                    hurt,
                    idle_since,
                    moving_since,
                    shot.map(|s| s.frame),
                );
            }
            self.observed.insert(
                handle,
                Observation {
                    entity,
                    frame: now,
                    move_heading,
                    hurt,
                    idle_since,
                    moving_since,
                },
            );
        }
        // Animation state can advance across a gap, but subframe sampling may
        // interpolate only the immediately preceding observation.
        let adjacent = continuous.filter(|old| old.frame.checked_add(1) == Some(now));
        Animated {
            reaction,
            entity,
            previous_body_facing: sample_body
                .then(|| adjacent.map(|old| old.entity.facing))
                .flatten(),
            previous_turret_facing: adjacent
                .filter(|_| offset_fire_aim.is_none())
                .and_then(|old| old.entity.turret_facing),
            firing_since: shot.map(|shot| shot.frame),
            moving_since,
            rock: motion.rock,
        }
    }

    fn target(&self, target: Option<Handle>) -> Option<[i64; 2]> {
        let handle = target?;
        let index = self
            .targets
            .binary_search_by_key(&handle, |&(target, _)| target)
            .ok()?;
        Some(self.targets[index].1)
    }

    /// Use the rendered muzzle direction for the newest shot. Queued earlier
    /// cues keep their committed origin and use their own captured aim.
    /// The committed projectile origin includes the chassis pivot and the burst side.
    pub fn muzzle(&self, config: &VisualConfig, cue: &Cue, now: u64) -> Option<Point> {
        let CueKind::WeaponFired { source, .. } = cue.kind else {
            return None;
        };
        if let Some(shot) = self.shots.get(&source)
            && shot.frame == cue.frame
            && shot.sequence == cue.sequence
            && let Some(point) = shot.offset_launch
        {
            return Some(point);
        }
        config.muzzle_facing(&cue.kind, self.muzzle_facing(config, cue, now))
    }

    pub fn muzzle_facing(&self, config: &VisualConfig, cue: &Cue, now: u64) -> Option<u16> {
        let CueKind::WeaponFired {
            source,
            source_template,
            source_pose,
            aim,
            ..
        } = cue.kind
        else {
            return None;
        };
        if config.definition(source_template)?.infantry.is_some() {
            return heading(
                [source_pose.position.x, source_pose.position.y],
                [aim.position.x, aim.position.y],
            );
        }
        if !config
            .layers(source_template)
            .iter()
            .any(|layer| layer.turret_facing)
        {
            return None;
        }
        if cue.frame == now
            && self
                .shots
                .get(&source)
                .is_some_and(|shot| shot.frame == now && shot.sequence == cue.sequence)
            && let Some(sample) = self.observed.get(&source)
            && let Some(yaw) = sample.entity.turret_facing
        {
            return Some(yaw);
        }
        heading(
            [source_pose.position.x, source_pose.position.y],
            [aim.position.x, aim.position.y],
        )
    }

    pub fn finish(&mut self, now: u64) {
        self.vehicle_motion.finish(now);
        self.observed.retain(|_, previous| previous.frame == now);
        self.shots.retain(|_, shot| shot.last_seen == Some(now));
    }

    pub fn append_deaths(
        &self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        scene: &mut SpriteScene,
        now: u64,
    ) -> Result<(), VisualError> {
        for death in &self.deaths {
            let entity = &death.entity;
            if !assets.has_template(entity.template_id) {
                continue;
            }
            let resolved = assets.resolve_frame(
                config,
                entity,
                death.action.map_or(
                    VisualPose::DeathByWarhead {
                        elapsed_frames: now - death.frame,
                        warhead: death.warhead,
                    },
                    |action| VisualPose::Action {
                        action,
                        elapsed_frames: now - death.frame,
                    },
                ),
            )?;
            let _ = super::shadow::append(
                scene,
                entity,
                world(Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                }),
                &resolved,
                None,
                None,
            );
            scene.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: resolved.frame,
                position: world(Point {
                    x: entity.x,
                    y: entity.y,
                    z: entity.z,
                }),
                opacity: resolved.opacity,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: false,
                depth_offset: 0.0,
                ignore_fog: false,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{turn, turn_by};

    #[test]
    fn turning_across_zero_takes_the_short_arc_without_skipping_a_frame_limit() {
        assert_eq!(turn(65_000, 500, 1), 500);
        assert_eq!(turn(500, 65_000, 1), 65_000);
        assert_eq!(turn(65_000, 8_000, 1), 3_560);
        assert_eq!(turn(65_000, 8_000, 0), 65_000);
        assert_eq!(turn(65_000, 8_000, u64::MAX), 8_000);
        assert_eq!(turn_by(65_000, 8_000, 1, 1_024), 488);
    }
}
