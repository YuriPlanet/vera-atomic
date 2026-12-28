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

mod air_death;
mod attachments;
mod capture;
mod deaths;
mod gestures;
mod links;

const MAX_DEATH_CLIPS: usize = 512;

/// Reverse strips require a vacant site. Falling bodies also need current
/// visibility before sampling the actual surface beneath the observed pose.
pub(super) struct DeathSites(std::collections::BTreeSet<(i64, i64, u16)>);

impl DeathSites {
    pub(super) fn permits(
        &self,
        frame: &RenderFramePacket,
        config: &VisualConfig,
        kind: &CueKind,
    ) -> bool {
        let CueKind::EntityDestroyed {
            template,
            pose: Some(pose),
            ..
        } = kind
        else {
            return true;
        };
        let Point { x, y, .. } = pose.position;
        if pose.layer == engine_render_proto::Layer::Air
            && config
                .definition(*template)
                .and_then(|d| d.infantry.as_deref())
                .is_some_and(|s| s.air_death_speed.is_some())
            && !air_death::visible(frame, x, y)
        {
            return false;
        }
        self.0.contains(&(x, y, pose.surface_id)) || config.exit_layer(kind).is_none()
    }
}

#[derive(Clone, Copy)]
struct Shot {
    template: u32,
    frame: u64,
    sequence: u32,
    expires: u64,
    action_start: u64,
    secondary: bool,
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
enum DeathMotion {
    Exit(usize),
    Warhead(Option<u32>),
    Action(u8),
    Air(air_death::Fall),
}

#[derive(Clone, Copy)]
struct Death {
    motion: DeathMotion,
    entity: Entity,
    frame: u64,
    duration: u64,
}

#[derive(Default)]
pub(super) struct Animation {
    gestures: gestures::Broadcasts,
    shots: BTreeMap<Handle, Shot>,
    charge_ready: HashMap<Handle, (u32, u64)>,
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
            .filter(|d| !matches!(d.motion, DeathMotion::Exit(_)))
            .collect();
    }

    pub fn begin(&mut self, now: u64, config: Option<&VisualConfig>) {
        self.charge_ready.clear();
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
                        .is_some_and(|def| match death.motion {
                            DeathMotion::Exit(i) => config
                                .layers(death.entity.template_id)
                                .get(i)
                                .is_some_and(|l| l.state.exit_ability.is_some()),
                            DeathMotion::Warhead(wh) => def.death_layout(wh).is_some(),
                            DeathMotion::Action(action) => def
                                .infantry
                                .as_ref()
                                .and_then(|sequence| sequence.layout(action))
                                .is_some(),
                            DeathMotion::Air(fall) => def
                                .infantry
                                .as_deref()
                                .is_some_and(|sequence| fall.compatible(sequence, death.duration)),
                        })
            });
        } else {
            self.shots.clear();
            self.observed.clear();
            self.deaths.clear();
        }
    }

    pub fn index_targets(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&crate::session::SessionHost>,
        config: Option<&VisualConfig>,
        cues: &[Cue],
    ) -> (usize, DeathSites) {
        self.deaths.retain(|d| {
            !matches!(d.motion, DeathMotion::Air(_))
                || air_death::visible(frame, d.entity.x, d.entity.y)
        });
        // Index just active and incoming reverse-strip anchors. Never consult
        // private map occupancy or scan all visible entities per request.
        let mut vacant: std::collections::BTreeSet<_> = self
            .deaths
            .iter()
            .filter(|d| matches!(d.motion, DeathMotion::Exit(_)))
            .map(|d| (d.entity.x, d.entity.y, d.entity.surface_id))
            .collect();
        if let Some(config) = config {
            for cue in cues {
                if let CueKind::EntityDestroyed {
                    pose: Some(pose),
                    ability: Some(_),
                    ..
                } = cue.kind
                    && cue.frame <= frame.frame
                    && config.exit_layer(&cue.kind).is_some()
                {
                    vacant.insert((pose.position.x, pose.position.y, pose.surface_id));
                }
            }
        }
        if !vacant.is_empty() {
            for e in frame.entities.iter().filter(|e| !e.blueprint_pending) {
                vacant.remove(&(e.x, e.y, e.surface_id));
                if vacant.is_empty() {
                    break;
                }
            }
            self.deaths.retain(|d| {
                !matches!(d.motion, DeathMotion::Exit(_))
                    || vacant.contains(&(d.entity.x, d.entity.y, d.entity.surface_id))
            });
        }
        (self.index_aims(frame, host, config), DeathSites(vacant))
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
        context: Option<super::infantry::Context<'_>>,
    ) -> Animated {
        let host = context.map(|c| c.host);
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
        let charging = def
            .firing_actions
            .iter()
            .filter(|a| a.lead != 0)
            .find_map(|action| {
                let (elapsed, bearing) = host?
                    .sim()
                    .charge_action(engine_sim::EntityId::from_wire(handle.0)?, action.ability)?;
                Some((
                    now.checked_sub(elapsed.min(action.lead - 1))?,
                    bearing,
                    action.secondary,
                ))
            });
        let secondary = charging
            .map(|c| c.2)
            .unwrap_or_else(|| shot.is_some_and(|s| s.secondary));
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
                    .or_else(|| charging.and_then(|(_, dir, _)| dir.or(aim)))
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
            let wet = context.is_some_and(|c| c.wet);
            let working = context.is_some_and(|c| c.work.is_some());
            let mut idle_since = continuous
                .filter(|old| {
                    !working
                        && moving_since.is_none()
                        && old.moving_since.is_none()
                        && firing_since.is_none()
                        && old.stance.0 == prone
                        && old.entity.surface_id == entity.surface_id
                        && old.entity.layer == entity.layer
                })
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
                    super::infantry::Attack {
                        airborne: entity.layer == engine_render_proto::Layer::Air,
                        secondary,
                        wet,
                    },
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
                    && !wet
                    && !working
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
