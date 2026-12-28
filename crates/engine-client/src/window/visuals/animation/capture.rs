// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Translate the observed charge, shot and destruction stream into bounded clips.
use super::super::infantry;
use super::*;
use engine_render_proto::{Layer, fx::ChargePhase};

impl Animation {
    pub fn capture(
        &mut self,
        config: &VisualConfig,
        cue: &Cue,
        now: u64,
        on_map: bool,
        host: Option<&crate::session::SessionHost>,
        water: Option<&infantry::WaterIndex>,
    ) -> usize {
        let Some(elapsed) = now.checked_sub(cue.frame) else {
            return 0;
        };
        // Inspect only observed charge completions from this cue batch. A skipped
        // conditional charge (e.g. prone fire) must start at the beginning of its strip.
        if let CueKind::Charge {
            source,
            ability,
            phase: ChargePhase::Ready,
            ..
        } = cue.kind
        {
            if self.charge_ready.len() < engine_sim::MAX_ENTITIES
                || self.charge_ready.contains_key(&source)
            {
                self.charge_ready.insert(source, (ability, cue.frame));
            }
            return 0;
        }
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
                .filter_map(|layer| layer.recoil.map(|kick| kick.duration()))
                .max()
                .unwrap_or(0);
            let mount = layers.iter().any(|layer| layer.turret_facing);
            let binding = match cue.kind {
                CueKind::WeaponFired { ability, .. } => config
                    .definition(source_template)
                    .and_then(|d| d.firing_actions.iter().find(|a| a.ability.0 == ability)),
                _ => None,
            };
            let lead = binding
                .filter(|action| {
                    !action.conditional
                        || self.charge_ready.remove(&source) == Some((action.ability.0, cue.frame))
                })
                .map_or(0, |action| action.lead);
            let secondary = binding.is_some_and(|a| a.secondary);
            // A terminal strike (stage == length) is displayed on the strip's
            // last frame. The request's cue, damage and cooldown keep the actual tick.
            let lead = if lead == 0 {
                0
            } else {
                config
                    .definition(source_template)
                    .and_then(|d| d.infantry.as_ref())
                    .and_then(|s| {
                        s.layout(s.firing_action(
                            source_pose.layer == Layer::Air,
                            false,
                            secondary,
                            false,
                        ))
                    })
                    .map_or(lead, |strip| lead.min(strip.duration().saturating_sub(1)))
            };
            let duration = config
                .fire_duration(source_template)
                .unwrap_or(0)
                .saturating_sub(lead)
                .max(u64::from(lead != 0))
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
                        secondary,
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
            contact_source,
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
            if let Some(source) = contact_source
                && matches!(def.kind, crate::visuals::VisualKind::Vxl { .. })
            {
                self.vehicle_motion.contact(source);
            }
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
            let (motion, duration) = if let Some(i) = exit {
                (
                    DeathMotion::Exit(i),
                    config.layers(template)[i].visual.idle.duration(),
                )
            } else if entity.layer == Layer::Air
                && let Some(sequence) = def
                    .infantry
                    .as_deref()
                    .filter(|s| s.air_death_speed.is_some())
            {
                // The filtered cue discloses a pose, not a new identity. Require a
                // witnessed owner before retaining the full body beyond its lifetime.
                if previous.is_none_or(|p| {
                    p.frame > cue.frame
                        || p.entity.blueprint_pending
                        || !p.entity.identity.identified()
                }) {
                    return 0;
                }
                let Some((fall, duration)) = host
                    .filter(|h| h.sim().frame() == now)
                    .and_then(|h| air_death::Fall::observe(h, &entity, sequence))
                else {
                    return 0;
                };
                (DeathMotion::Air(fall), duration)
            } else {
                let Some((action, duration)) =
                    infantry::death_selection(host, water, def, &entity, warhead)
                else {
                    return 0;
                };
                (
                    action.map_or(DeathMotion::Warhead(warhead), DeathMotion::Action),
                    duration,
                )
            };
            if elapsed >= duration {
                return 0;
            }
            if self.deaths.len() == MAX_DEATH_CLIPS {
                return 1;
            }
            self.deaths.push(Death {
                motion,
                entity,
                frame: cue.frame,
                duration,
            });
        }
        0
    }
}
