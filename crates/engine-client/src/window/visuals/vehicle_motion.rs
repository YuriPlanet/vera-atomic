// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded presentation-only vehicle recoil, and acceleration.
use crate::{presentation::can_interpolate, visuals::VehicleMotionConfig};
use engine_render_proto::{Entity, Handle, Layer};
use std::collections::HashMap;

const Q32: f64 = 4_294_967_296.0;
const MAX_ROCK: f32 = 2048.0;

#[derive(Clone, Copy)]
struct State {
    entity: Entity,
    frame: u64,
    velocity: [f32; 2],
    rock: [f32; 2],
    displayed: [i16; 2],
    previous: [i16; 2],
    last_shot: Option<(u64, u32)>,
    last_contact: Option<u64>,
}

#[derive(Clone, Default)]
pub(super) struct VehicleMotion {
    entries: HashMap<Handle, State>,
    contacts: std::collections::HashSet<Handle>,
    pub grid: super::reaction::Grid,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    pub rock: Option<([i16; 2], [i16; 2])>,
}

impl VehicleMotion {
    pub fn contact(&mut self, source: Handle) {
        if self.contacts.len() < engine_sim::MAX_ENTITIES {
            self.contacts.insert(source);
        }
    }

    pub fn sample(
        &mut self,
        entity: &Entity,
        now: u64,
        config: Option<VehicleMotionConfig>,
        active_aim: Option<u16>,
        shot: Option<(u64, u32)>,
    ) -> Sample {
        let Some(config) = config.filter(|c| {
            entity.layer == Layer::Ground
                && (c.rock_scale != 0.0
                    || c.fire_kick != 0
                    || c.contact_kick != 0
                    || c.weight.is_some())
        }) else {
            return Sample::default();
        };
        // During one frame, old and replacement generations can coexist until finish().
        if self.entries.len() >= 2 * engine_sim::MAX_ENTITIES
            && !self.entries.contains_key(&entity.handle)
        {
            return Sample::default();
        }
        let old = self.entries.get(&entity.handle).copied().filter(|old| {
            old.entity.template_id == entity.template_id && can_interpolate(&old.entity, entity)
        });
        let old = old.filter(|old| old.frame == now || old.frame.checked_add(1) == Some(now));
        let last_contact = old.and_then(|state| state.last_contact);
        let contact = config.contact_kick != 0
            && last_contact != Some(now)
            && self.contacts.remove(&entity.handle);
        let [ix, iy] = config
            .weight
            .map_or([0.; 2], |w| self.grid.impulse(entity, w));
        if config.rock_scale == 0.
            && config.fire_kick == 0
            && !contact
            && ix == 0.
            && iy == 0.
            && old.is_none_or(|s| s.displayed == [0; 2] && s.previous == [0; 2])
        {
            return Sample::default();
        }
        let same_frame = old.is_some_and(|old| old.frame == now);
        let fired = shot.is_some_and(|shot| old.is_none_or(|old| old.last_shot != Some(shot)));
        let velocity = old.map_or([0.0; 2], |old| {
            if same_frame {
                return old.velocity;
            }
            [
                ((i128::from(entity.x) - i128::from(old.entity.x)) as f64 / Q32) as f32,
                ((i128::from(entity.y) - i128::from(old.entity.y)) as f64 / Q32) as f32,
            ]
        });
        let (sin, cos) = (f32::from(entity.facing) * std::f32::consts::TAU / 65536.0).sin_cos();
        let change = old.map_or([0.0; 2], |old| {
            if same_frame {
                return [0.0; 2];
            }
            [velocity[0] - old.velocity[0], velocity[1] - old.velocity[1]]
        });
        let forward = cos * change[0] + sin * change[1];
        let lateral = -sin * change[0] + cos * change[1];
        let aim = active_aim.unwrap_or(entity.facing);
        let angle = f32::from(aim.wrapping_sub(entity.facing)) * std::f32::consts::TAU / 65536.0;
        let (shot_side, shot_forward) = angle.sin_cos();
        let kick = if fired {
            f32::from(config.fire_kick)
        } else {
            0.0
        };
        let prior = old.map_or([0.0; 2], |old| old.rock);
        let damping = if same_frame { 1.0 } else { config.rock_damping };

        // Positive pitch raises model +X. Model +Y points left, so roll
        // has the opposite sign from a clockwise world bearing. The end
        // facing the shot rises as the gun travels back along that axis.
        let rock = [
            prior[0] * damping + forward * 32768.0 * config.rock_scale + kick * shot_forward
                - if contact {
                    f32::from(config.contact_kick)
                } else {
                    0.0
                }
                + cos * ix
                + sin * iy,
            prior[1] * damping + lateral * 32768.0 * config.rock_scale
                - kick * shot_side
                - sin * ix
                + cos * iy,
        ]
        .map(|x| x.clamp(-MAX_ROCK, MAX_ROCK));
        let displayed = rock.map(|angle| ((angle / 64.0).round() as i16) * 64);
        let previous = old.map_or(displayed, |old| {
            if same_frame {
                old.previous
            } else {
                old.displayed
            }
        });
        self.entries.insert(
            entity.handle,
            State {
                entity: *entity,
                frame: now,
                velocity,
                rock,
                displayed,
                previous,
                last_shot: shot.or_else(|| old.and_then(|old| old.last_shot)),
                last_contact: contact.then_some(now).or(last_contact),
            },
        );
        Sample {
            rock: Some((previous, displayed)),
        }
    }

    pub fn finish(&mut self, now: u64) {
        self.contacts.clear();
        self.entries.retain(|_, state| state.frame == now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit() -> Entity {
        Entity {
            handle: Handle(1),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: Some(0),
        }
    }

    fn config() -> VehicleMotionConfig {
        VehicleMotionConfig {
            float: None,
            ground_sample_radius: 0,
            weight: None,
            rock_scale: 1.0,
            fire_kick: 1024,
            contact_kick: 0,
            rock_damping: 0.0,
        }
    }

    #[test]
    fn contact_pitch_is_applied_once_and_cannot_follow_a_reused_slot() {
        let mut motion = VehicleMotion::default();
        let config = Some(VehicleMotionConfig {
            contact_kick: 512,
            ..config()
        });
        let mut actor = unit();
        for _ in 0..2 {
            motion.contact(actor.handle);
            assert_eq!(
                motion.sample(&actor, 1, config, None, None).rock.unwrap().1,
                [-512, 0]
            );
        }
        motion.finish(1);
        motion.contact(actor.handle);
        actor.handle = Handle((1u64 << 32) | 1);
        assert_eq!(
            motion.sample(&actor, 2, config, None, None).rock.unwrap().1,
            [0, 0]
        );
    }

    #[test]
    fn acceleration_brake_and_fire_rock_and_zero_damping_settles() {
        let mut motion = VehicleMotion::default();
        let mut unit = unit();
        motion.sample(&unit, 1, Some(config()), None, None);
        unit.x += 1_i64 << 28;
        let accelerated = motion
            .sample(&unit, 2, Some(config()), None, None)
            .rock
            .unwrap()
            .1;
        assert!(accelerated[0] > 0);
        unit.x += 1_i64 << 28;
        assert_eq!(
            motion
                .sample(&unit, 3, Some(config()), None, None)
                .rock
                .unwrap()
                .1,
            [0, 0]
        );
        let braked = motion
            .sample(&unit, 4, Some(config()), None, None)
            .rock
            .unwrap()
            .1;
        assert!(braked[0] < 0);
        let shot = motion
            .sample(&unit, 5, Some(config()), Some(0), Some((5, 0)))
            .rock
            .unwrap()
            .1;
        assert!(shot[0] > 0);
        assert_eq!(
            motion
                .sample(&unit, 6, Some(config()), None, None)
                .rock
                .unwrap()
                .1,
            [0, 0]
        );
    }

    #[test]
    fn disabled_motion_does_not_allocate_and_reused_handle_is_fresh() {
        let mut motion = VehicleMotion::default();
        let mut unit = unit();
        motion.sample(&unit, 1, None, Some(16384), Some((1, 0)));
        let passive = VehicleMotionConfig {
            rock_scale: 0.,
            fire_kick: 0,
            weight: Some(2.),
            ..config()
        };
        assert_eq!(
            motion.sample(&unit, 1, Some(passive), None, None).rock,
            None
        );
        assert_eq!(motion.entries.capacity(), 0);
        motion.sample(&unit, 2, Some(config()), Some(16384), None);
        unit.handle = Handle((1_u64 << 32) | 1);
        let sample = motion.sample(&unit, 3, Some(config()), None, None);
        assert_eq!(sample.rock, Some(([0, 0], [0, 0])));
        motion.finish(3);
        assert_eq!(motion.entries.len(), 1);
    }

    #[test]
    fn acceleration_never_implies_fire_kick_and_explicit_kick_tracks_the_mount() {
        let at = |yaw, kick| {
            let c = VehicleMotionConfig {
                fire_kick: kick,
                ..config()
            };
            VehicleMotion::default()
                .sample(&unit(), 1, Some(c), Some(yaw), Some((1, 1)))
                .rock
                .unwrap()
                .1
        };
        for yaw in [0, 16384, 32768, 49152] {
            assert_eq!(at(yaw, 0), [0; 2]);
        }
        assert_eq!(at(0, 256), [256, 0]);
        assert_eq!(at(16384, 256), [0, -256]);
        assert_eq!(at(32768, 256), [-256, 0]);
        assert_eq!(at(49152, 256), [0, 256]);
    }

    #[test]
    fn new_same_frame_fire_applies_once_with_authoritative_aim() {
        let mut motion = VehicleMotion::default();
        let unit = unit();
        motion.sample(&unit, 1, Some(config()), None, None);
        let shot = motion.sample(&unit, 1, Some(config()), Some(16384), Some((1, 3)));
        assert_ne!(shot.rock.unwrap().1, [0, 0]);
        let duplicate = motion.sample(&unit, 1, Some(config()), Some(16384), Some((1, 3)));
        assert_eq!(duplicate.rock.unwrap().1, shot.rock.unwrap().1);
        let next = motion.sample(&unit, 1, Some(config()), Some(32768), Some((1, 4)));
        assert_ne!(next.rock.unwrap().1, shot.rock.unwrap().1);
    }

    #[test]
    fn presentation_state_caps_old_and_new_generations() {
        let mut motion = VehicleMotion::default();
        let mut unit = unit();
        motion.sample(&unit, 1, Some(config()), None, None);
        let state = motion.entries[&unit.handle];
        for id in 0..(2 * engine_sim::MAX_ENTITIES) {
            motion.entries.insert(Handle(id as u64), state);
        }
        unit.handle = Handle((2 * engine_sim::MAX_ENTITIES) as u64);
        let refused = motion.sample(&unit, 1, Some(config()), None, None);
        assert!(refused.rock.is_none());
        assert_eq!(motion.entries.len(), 2 * engine_sim::MAX_ENTITIES);
    }
}
