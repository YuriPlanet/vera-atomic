// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-owned animation clocks keyed by the full observed entity handle.
use super::world;
use crate::{
    presentation::can_interpolate,
    visuals::{Remap, VisualConfig, VisualLayer, VisualPose},
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};
use std::collections::{BTreeMap, HashMap};

mod deaths;
mod gestures;
mod links;

const MAX_DEATH_CLIPS: usize = 512;

#[derive(Clone, Copy)]
struct Shot {
    template: u32,
    frame: u64,
    sequence: u32,
    expires: u64,
    action_start: u64,
    target: Option<Handle>,
    aim: [i64; 2],
    facing: u16,
    origin: [i64; 2],
    offset_launch: Option<Point>,
    last_seen: Option<u64>,
}

#[derive(Clone, Copy)]
struct Observation {
    tags: Option<u64>,
    entity: Entity,
    frame: u64,
    move_heading: Option<u16>,
    stance: (bool, Option<u64>),
    cheering: bool,
    idle_since: u64,
    moving_since: Option<u64>,
}

#[derive(Clone, Copy)]
struct Death {
    exit: Option<usize>,
    entity: Entity,
    frame: u64,
    warhead: Option<u32>,
    action: Option<u8>,
    duration: u64,
}

#[derive(Default)]
pub(super) struct Animation {
    gestures: gestures::Broadcasts,
    shots: BTreeMap<Handle, Shot>,
    observed: BTreeMap<Handle, Observation>,
    deaths: Vec<Death>,
    targets: HashMap<Handle, Option<usize>>,
    channels: Vec<links::Channel>,
    linked_poses: BTreeMap<Handle, [Option<u8>; 2]>,
    aims: BTreeMap<Handle, [i64; 2]>,
    vehicle_motion: super::vehicle_motion::VehicleMotion,
}

pub(super) struct Animated {
    pub entered_tags: u64,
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
            // Fast compression, then ease into the rest position.
            let rest = 1.0 - elapsed as f32 / f32::from(recoil.ticks);
            let fraction = rest * rest;
            let offset = f32::from(recoil.distance_leptons) * fraction / 256.0;
            position[0] -= cos * offset;
            position[1] -= sin * offset;
        }
        position
    }
}

/// The shortest signed arc, including a stable half-turn tie.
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
    pub fn accept_reactions(&mut self, feedback: &super::reaction::Feedback) -> usize {
        self.vehicle_motion.grid.index(feedback, |cue| {
            let CueKind::ProjectileArrived {
                projectile,
                template,
                ..
            } = cue.kind
            else {
                return None;
            };
            self.observed
                .get(&projectile)
                .filter(|o| {
                    o.entity.template_id == template && o.frame.checked_add(1) == Some(cue.frame)
                })
                .map(|o| o.entity)
        })
    }
    pub fn copy_transients(&mut self, previous: &Self) {
        self.shots.clone_from(&previous.shots);
        self.observed.clone_from(&previous.observed);
        self.gestures = previous.gestures;
        self.vehicle_motion.clone_from(&previous.vehicle_motion);
        self.deaths = previous
            .deaths
            .iter()
            .copied()
            .filter(|d| d.exit.is_none())
            .collect();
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
                            if let Some(i) = death.exit {
                                return config
                                    .layers(death.entity.template_id)
                                    .get(i)
                                    .is_some_and(|l| l.state.exit_ability.is_some());
                            }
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
        let action = match cue.kind {
            CueKind::WeaponFired {
                source,
                source_template,
                source_pose,
                target,
                aim,
                facing,
                ..
            } => Some((source, source_template, source_pose, target, aim, facing)),
            CueKind::Assisted {
                source,
                source_template,
                source_pose,
                ability,
                receiver,
                destination,
                facing,
            } if config
                .definition(source_template)
                .is_some_and(|d| d.assist_fire.contains(&ability)) =>
            {
                Some((
                    source,
                    source_template,
                    source_pose,
                    Some(receiver),
                    destination,
                    facing,
                ))
            }
            _ => None,
        };
        if let Some((source, source_template, source_pose, target, aim, facing)) = action {
            let layers = config.layers(source_template);
            let recoil = layers
                .iter()
                .filter_map(|layer| layer.recoil.map(|kick| u64::from(kick.ticks)))
                .max()
                .unwrap_or(0);
            let mount = layers.iter().any(|layer| layer.turret_facing);
            let lead = match cue.kind {
                CueKind::WeaponFired { ability, .. } => config
                    .definition(source_template)
                    .and_then(|d| {
                        d.charge_actions
                            .iter()
                            .copied()
                            .find(|(id, _)| id.0 == ability)
                    })
                    .map_or(0, |(_, lead)| lead),
                _ => 0,
            };
            let duration = config
                .fire_duration(source_template)
                .unwrap_or(0)
                .saturating_sub(lead)
                .max(recoil)
                .max(u64::from(mount))
                .max(u64::from(config.definition(source_template).is_some_and(
                    |def| {
                        def.vehicle_motion
                            .is_some_and(|motion| motion.fire_kick != 0)
                    },
                )));
            if elapsed < duration {
                if self.shots.len() >= engine_sim::MAX_ENTITIES && !self.shots.contains_key(&source)
                {
                    return 1;
                }
                let Point { x, y, .. } = aim.position;
                self.shots.insert(
                    source,
                    Shot {
                        template: source_template,
                        action_start: cue.frame.saturating_sub(lead),
                        frame: cue.frame,
                        sequence: cue.sequence,
                        expires: cue.frame.saturating_add(duration),
                        target,
                        aim: [x, y],
                        facing,
                        origin: [source_pose.position.x, source_pose.position.y],
                        offset_launch: None,
                        last_seen: None,
                    },
                );
            }
            return 0;
        }
        if let CueKind::EntityDestroyed {
            entity: handle,
            template,
            pose,
            warhead,
            ..
        } = cue.kind
        {
            self.shots.remove(&handle);
            let previous = self.observed.remove(&handle);
            let Some((def, pose)) = config.definition(template).zip(pose) else {
                return 0;
            };
            let exit = config.exit_layer(&cue.kind);
            if !on_map
                || (exit.is_none() && !config.death_effects.accepts(&cue.kind))
                || (exit.is_none()
                    && config
                        .animations
                        .death_replacement(template, warhead)
                        .is_some())
            {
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
                identity: previous.map_or(engine_render_proto::Identity::trusted(0), |sample| {
                    sample.entity.identity
                }),
                template_id: template,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            };
            let Some((action, duration)) = (if let Some(i) = exit {
                let strip = config.layers(template)[i].visual.idle;
                Some((
                    None,
                    u64::from(strip.frames) * u64::from(strip.ticks_per_frame),
                ))
            } else {
                super::infantry::death_selection(host, water, def, &entity, warhead)
            }) else {
                return 0;
            };
            if elapsed >= duration {
                return 0;
            }
            if self.deaths.len() == MAX_DEATH_CLIPS {
                return 1;
            }
            self.deaths.push(Death {
                exit,
                entity,
                frame: cue.frame,
                warhead,
                action,
                duration,
            });
        }
        0
    }

    pub fn index_targets(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&crate::session::SessionHost>,
        config: Option<&VisualConfig>,
    ) -> usize {
        if self.deaths.iter().any(|d| d.exit.is_some()) {
            // Bound the index by the number of active exits, not the scene size.
            let mut vacant: std::collections::BTreeSet<_> = self
                .deaths
                .iter()
                .filter(|d| d.exit.is_some())
                .map(|d| (d.entity.x, d.entity.y, d.entity.surface_id))
                .collect();
            for e in frame.entities.iter().filter(|e| !e.blueprint_pending) {
                vacant.remove(&(e.x, e.y, e.surface_id));
                if vacant.is_empty() {
                    break;
                }
            }
            self.deaths.retain(|d| {
                d.exit.is_none() || vacant.contains(&(d.entity.x, d.entity.y, d.entity.surface_id))
            });
        }
        self.index_aims(frame, host, config)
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

    /// Last observed pose for a still-known entity generation, used by sinking art.
    pub fn observed_entity(&self, handle: Handle) -> Option<Entity> {
        self.observed.get(&handle).map(|entry| entry.entity)
    }

    pub fn sample(
        &mut self,
        config: &VisualConfig,
        mut entity: Entity,
        now: u64,
        host: Option<&crate::session::SessionHost>,
    ) -> Animated {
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
        let observe_tags = !config.animations.watched_tags.is_empty()
            && !entity.blueprint_pending
            && entity.identity.identified()
            && host.is_some_and(|h| h.sim().frame() == now);
        let track = body_turn
            || observe_tags
            || def.idle_ticks_max.is_some()
            || config
                .beam_bindings
                .get(entity.template_id as usize)
                .is_some_and(|v| !v.is_empty())
            || def.impact.is_some_and(|v| v.rock.is_some())
            || sample_body
            || turret
            || def.infantry.is_some()
            || def.has_move()
            || def.death_duration().is_some()
            || layers
                .iter()
                .any(|layer| layer.has_move() || layer.state.exit_ability.is_some());
        let handle = entity.handle;
        let xy = [entity.x, entity.y];
        let previous = track.then(|| self.observed.get(&handle).copied()).flatten();
        let continuous = previous.filter(|sample| {
            sample.frame <= now
                && sample.entity.observed_key() == entity.observed_key()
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
        // A charged strip includes the wind-up. The cue keeps the true
        // discharge time for the flash, motion impulse and impact consumers.
        let charging = def.charge_actions.iter().find_map(|&(id, lead)| {
            let (elapsed, bearing) = host?
                .sim()
                .charge_action(engine_sim::EntityId::from_wire(handle.0)?, id)?;
            Some((now.checked_sub(elapsed.min(lead - 1))?, bearing))
        });
        let firing_since = charging
            .map(|c| c.0)
            .or_else(|| shot.map(|s| s.action_start));
        let snapshot_axis = entity.turret_facing.is_some();
        // Sample the physical axis first. A purely visual mount uses the
        // committed shot on its firing frame, even if the order has moved on.
        let aim = entity
            .turret_facing
            .or_else(|| fire.map(|shot| heading(shot.origin, shot.aim).unwrap_or(shot.facing)))
            .or_else(|| self.aims.get(&handle).and_then(|&point| heading(xy, point)));
        let motion = self
            .vehicle_motion
            .sample(&entity, now, def.vehicle_motion, aim, fired);
        let mut reaction = None;
        let mut entered_tags = 0;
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
                entity.facing = self
                    .linked_poses
                    .get(&handle)
                    .and_then(|_| self.aims.get(&handle).and_then(|&pt| heading(xy, pt)))
                    .or_else(|| charging.and_then(|(_, dir)| dir.or(aim)))
                    .or_else(|| shot.and_then(|s| heading(s.origin, s.aim)))
                    .or_else(|| continuous.map(|last| last.entity.facing))
                    .unwrap_or(logical_facing);
            }
            if def.turret_spin_per_tick != 0 {
                // This is a display-only axis. Body heading and committed aim are untouched.
                entity.turret_facing =
                    Some((def.turret_spin_per_tick as u16).wrapping_mul(now as u16));
            } else if turret && entity.turret_facing.is_none() {
                // An unpowered visual attachment has no independent simulation axis.
                entity.turret_facing = aim.or(move_heading).or(Some(logical_facing));
            }
            // Only transitions seen in consecutive authorized observations have
            // a start frame. Reappearing in cover starts in the settled pose.
            let prone = def
                .prone_tag
                .is_some_and(|tag| super::observe::has_tag(host, &entity, tag));
            let stance = (
                prone,
                continuous.and_then(|old| {
                    if old.stance.0 != prone {
                        Some(now)
                    } else {
                        old.stance.1
                    }
                }),
            );
            let mut idle_since = continuous
                .filter(|old| moving_since.is_none() && fired.is_none() && old.stance.0 == prone)
                .map_or(now, |old| old.idle_since);
            if let Some(max) = def.idle_ticks_max {
                idle_since = continuous.map_or(now, |old| old.idle_since);
                let base = u64::from(def.idle.ticks_per_frame);
                let delay = base + engine_math::mix_u64(handle.0) % (u64::from(max) - base + 1);
                reaction = Some(VisualPose::Idle {
                    elapsed_frames: (now - idle_since) / delay * base,
                });
            }
            let mut cheering = false;
            if let Some(seq) = &def.infantry
                && def.action_tags.is_empty()
            {
                reaction = super::infantry::reaction(
                    seq,
                    now,
                    stance,
                    idle_since,
                    moving_since,
                    firing_since,
                );
                if moving_since.is_none()
                    && let Some(action) = self
                        .linked_poses
                        .get(&handle)
                        .and_then(|choices| choices[usize::from(prone)])
                {
                    reaction = seq.action_pose(usize::from(action), now.saturating_sub(idle_since));
                }
                if !prone
                    && moving_since.is_none()
                    && !self.aims.contains_key(&handle)
                    && reaction.is_none_or(|pose| {
                        matches!(pose, VisualPose::Action { action: 9 | 10, .. })
                    })
                    && firing_since.is_none_or(|s| {
                        now.saturating_sub(s)
                            >= config.fire_duration(entity.template_id).unwrap_or_default()
                    })
                    && let Some(pose) = self.gestures.pose(seq, &entity, continuous, now, host)
                {
                    idle_since = now;
                    cheering = true;
                    reaction = Some(pose);
                }
            }
            self.observed.insert(
                handle,
                Observation {
                    tags: observe_tags.then(|| {
                        let prior = previous
                            .filter(|p| {
                                p.frame.checked_add(1) == Some(now)
                                    && p.entity.observed_key() == entity.observed_key()
                            })
                            .and_then(|p| p.tags);
                        let (current, entered) = crate::presentation::tag_edges::sample_tags(
                            &config.animations.watched_tags,
                            prior,
                            |tag| super::observe::has_tag(host, &entity, engine_schema::TagId(tag)),
                        );
                        entered_tags = entered;
                        current
                    }),
                    entity,
                    frame: now,
                    move_heading,
                    stance,
                    cheering,
                    idle_since,
                    moving_since,
                },
            );
        }
        // Animation state can advance across a gap, but subframe sampling may
        // interpolate only the immediately preceding observation.
        let adjacent = continuous.filter(|old| old.frame.checked_add(1) == Some(now));
        Animated {
            entered_tags,
            reaction,
            entity,
            previous_body_facing: sample_body
                .then(|| adjacent.map(|old| old.entity.facing))
                .flatten(),
            previous_turret_facing: adjacent
                .filter(|_| snapshot_axis || def.turret_spin_per_tick != 0 || fire.is_none())
                .and_then(|old| old.entity.turret_facing),
            firing_since,
            moving_since,
            rock: motion.rock,
        }
    }

    pub(super) fn visible(&self, handle: Handle) -> Option<Entity> {
        self.observed.get(&handle).map(|s| s.entity)
    }
    pub(super) fn visible_source(&self, handle: Handle, template: u32) -> Option<Entity> {
        self.visible(handle).filter(|e| e.template_id == template)
    }

    /// Use the rendered muzzle direction for the newest shot. Queued earlier
    /// cues keep their committed origin and use their own captured aim.
    /// The committed projectile origin includes the chassis pivot and the burst side.
    pub fn muzzle(&self, config: &VisualConfig, cue: &Cue, now: u64) -> Option<Point> {
        let (CueKind::Assisted { source, .. } | CueKind::WeaponFired { source, .. }) = cue.kind
        else {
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
        let (CueKind::Assisted {
            source,
            source_template,
            source_pose,
            ability,
            destination: aim,
            ..
        }
        | CueKind::WeaponFired {
            source,
            source_template,
            source_pose,
            ability,
            aim,
            ..
        }) = cue.kind
        else {
            return None;
        };
        // A directional strip and its offset must face the same target, even
        // when the host has no independently turning visual layer.
        if config.animations.directional_flash(ability)
            || config.definition(source_template)?.infantry.is_some()
            || config
                .definition(source_template)?
                .fire_flh
                .get(&ability)
                .is_some_and(|m| m.aim)
        {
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
}

#[cfg(test)]
mod tests {
    use super::turn_by;

    #[test]
    fn turning_across_zero_takes_the_short_arc_without_skipping_a_frame_limit() {
        assert_eq!(turn_by(65_000, 500, 1, 4096), 500);
        assert_eq!(turn_by(500, 65_000, 1, 4096), 65_000);
        assert_eq!(turn_by(65_000, 8_000, 1, 4096), 3_560);
        assert_eq!(turn_by(65_000, 8_000, 0, 4096), 65_000);
        assert_eq!(turn_by(65_000, 8_000, u64::MAX, 4096), 8_000);
        assert_eq!(turn_by(65_000, 8_000, 1, 1_024), 488);
    }
}
