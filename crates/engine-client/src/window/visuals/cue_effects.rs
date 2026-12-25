// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cue-driven transient effects and presentation-only position admission.
use super::*;

mod overlap;
#[cfg(test)]
mod tests;

const ARRIVAL_TICKS: u64 = 4;
const DAMAGE_TICKS: u64 = 3;
const DEATH_TICKS: u64 = 6;

impl SceneVisuals {
    pub(super) fn apply_cue_effects(
        &mut self,
        cues: &[Cue],
        frame: &RenderFramePacket,
        host: Option<&crate::session::SessionHost>,
    ) -> usize {
        let now = frame.frame;
        let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        if let Some((config, _)) = &self.assets {
            for effect in &mut self.effects {
                let Shape::StyledBeam { from, source, .. } = &mut effect.shape else {
                    continue;
                };
                let Some(link) = source.as_mut() else {
                    continue;
                };
                if link.last == now {
                    continue;
                }
                let Some(e) = self.animation.visible_source(link.handle, link.template) else {
                    *source = None;
                    continue;
                };
                let pos = Point {
                    x: e.x,
                    y: e.y,
                    z: e.z,
                };
                let p = config
                    .firing_point(e.template_id, link.ability, pos, e.facing, e.turret_facing)
                    .unwrap_or(pos);
                link.previous = *from;
                link.last = now;
                *from = world(p);
            }
        }
        // Committed support may follow the shot in the same projected batch.
        let assisted = cues
            .iter()
            .filter_map(|cue| match cue.kind {
                CueKind::Assisted { receiver, .. } => Some((cue.frame, receiver)),
                _ => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        let suppressed = overlap::suppressed(
            cues,
            |cue| {
                let duration = match cue.kind {
                    CueKind::ProjectileArrived { .. } => ARRIVAL_TICKS,
                    CueKind::DamageApplied { .. } => DAMAGE_TICKS,
                    CueKind::EntityDestroyed { .. } => DEATH_TICKS,
                    _ => return false,
                };
                !self.animation_pool.replaces(cue)
                    && now.checked_sub(cue.frame).is_some_and(|age| age < duration)
                    && cue_point(cue.kind).is_some_and(|point| self.in_map(point))
            },
            |cue| {
                self.animation_pool.replaces(cue)
                    || (now
                        .checked_sub(cue.frame)
                        .is_some_and(|age| age < ARRIVAL_TICKS)
                        && cue_point(cue.kind).is_some_and(|point| self.in_map(point)))
            },
        );
        cues.iter()
            .zip(suppressed)
            .map(|(cue, suppress)| {
                let boosted = match cue.kind {
                    CueKind::WeaponFired {
                        source,
                        source_template,
                        ..
                    } => {
                        if let Some((condition, _)) = self
                            .config()
                            .and_then(|c| c.beam(&cue.kind))
                            .and_then(|s| s.alternate)
                        {
                            self.animation
                                .visible_source(source, source_template)
                                .and_then(|e| {
                                    let id = engine_sim::EntityId::from_wire(e.handle.0)?;
                                    let observer =
                                        engine_sim::HouseId(frame.observer.unwrap_or(e.house));
                                    host?
                                        .sim()
                                        .observe_entity_condition(
                                            observer,
                                            id,
                                            condition,
                                            &mut budget,
                                        )
                                        .ok()
                                })
                                .unwrap_or(false)
                        } else {
                            assisted.contains(&(cue.frame, source))
                        }
                    }
                    _ => false,
                };
                self.apply_effects(cue, now, suppress, boosted)
            })
            .sum()
    }

    fn apply_effects(
        &mut self,
        cue: &Cue,
        now: u64,
        suppress_fallback: bool,
        boosted: bool,
    ) -> usize {
        let Some(age) = now.checked_sub(cue.frame) else {
            return 0;
        };
        let config = self.assets.as_ref().map(|(config, _)| config);
        let muzzle = config.and_then(|config| self.animation.muzzle(config, cue, now));
        let mut dropped = 0;
        let beam_style = config.and_then(|config| config.beam(&cue.kind));
        if (beam_style.is_some() || (!suppress_fallback && !self.animation_pool.replaces(cue)))
            && let Some(effect) = self.effect(cue, muzzle, boosted)
            && effect.opacity(now) > 0.0
        {
            if self.effects.len() + self.debris.count() < MAX_ACTIVE_EFFECTS {
                if let Some(config) = config {
                    dropped += emitters::on_beam(
                        &mut self.effects,
                        MAX_ACTIVE_EFFECTS.saturating_sub(self.debris.count() + 1),
                        config,
                        cue,
                        &effect,
                    );
                }
                self.effects.push(effect);
            } else {
                dropped += 1;
            }
        }
        if let (
            Some(style),
            CueKind::WeaponFired {
                aim, source_pose, ..
            },
        ) = (beam_style, cue.kind)
            && style.kind == crate::visuals::BeamKind::Radiation
            && style.ground_radius > 0
            && age < u64::from(style.ground_ticks)
            && self.in_map(aim.position)
            && self.in_map(muzzle.unwrap_or(source_pose.position))
            && self.in_map(source_pose.position)
        {
            if self.effects.len() + self.debris.count() < MAX_ACTIVE_EFFECTS {
                self.effects.push(Effect {
                    shape: Shape::GroundTint {
                        cell: ((aim.position.x >> 32) as i32, (aim.position.y >> 32) as i32),
                        style,
                    },
                    color: [1.0; 3],
                    frame: cue.frame,
                    duration: u64::from(style.ground_ticks),
                });
            } else {
                dropped += 1;
            }
        }
        if let Some(config) = config
            && let Some(point) = cue_point(cue.kind).filter(|&point| self.in_map(point))
        {
            if let Some(style) = config.debris(&cue.kind)
                && (age == 0
                    || config.animations.fragments.choices[style.choices]
                        .iter()
                        .any(|part| age < u64::from(part.motion.ticks)))
            {
                let allowance =
                    MAX_ACTIVE_EFFECTS.saturating_sub(self.effects.len() + self.debris.count());
                dropped += self.debris.capture(cue, point, style, config, allowance);
            }
            if let Some(style) = config.particles(&cue.kind)
                && age < u64::from(style.ticks)
            {
                let emitter = muzzle.unwrap_or(point);
                if self.in_map(emitter) {
                    let available =
                        MAX_ACTIVE_EFFECTS.saturating_sub(self.effects.len() + self.debris.count());
                    let count = usize::from(style.count).min(available);
                    self.effects.extend(
                        (0..count as u8).map(|index| Effect::particle(cue, emitter, style, index)),
                    );
                    dropped += usize::from(style.count) - count;
                }
            }
            if let Some(style) = config.smudge(&cue.kind)
                && style.opacity(age) > 0.
                && !self.smudges.insert(
                    point,
                    cue,
                    style,
                    config.smudge_template(&cue.kind),
                    config.smudge_art_name(config.smudge_template(&cue.kind)),
                )
            {
                dropped += 1;
            }
        }
        dropped
    }

    fn effect(&self, cue: &Cue, muzzle: Option<Point>, boosted: bool) -> Option<Effect> {
        let config = self.assets.as_ref().map(|(config, _)| config);
        let flare = |position, radius, color, duration| {
            self.in_map(position).then(|| Effect {
                shape: Shape::Flare {
                    center: world(position),
                    radius,
                },
                color,
                frame: cue.frame,
                duration,
            })
        };
        match cue.kind {
            CueKind::Assisted {
                source,
                ability,
                source_pose,
                source_template,
                destination: aim,
                ..
            }
            | CueKind::Distributed {
                source,
                ability,
                source_pose,
                source_template,
                aim,
                ..
            }
            | CueKind::WeaponFired {
                source,
                ability,
                source_pose,
                source_template,
                aim,
                ..
            } => {
                if !self.in_map(source_pose.position) {
                    return None;
                }
                let derived = matches!(cue.kind, CueKind::Distributed { .. });
                let muzzle = if derived {
                    source_pose.position
                } else {
                    muzzle.unwrap_or(source_pose.position)
                };
                if let Some(mut style) = config.and_then(|config| config.beam(&cue.kind)) {
                    let e = self.animation.visible_source(source, source_template);
                    if style.house_color {
                        let rgb = e
                            .and_then(|e| config?.representative_color(e.house))
                            .unwrap_or(style.core);
                        style.core = rgb;
                        style.color = rgb.map(|v| v / 2);
                        if !boosted {
                            style.supported_width = None
                        }
                    }
                    if boosted && let Some((_, color)) = style.alternate {
                        style.color = color;
                        style.fork = color;
                    }

                    let source = (style.follow && !derived).then_some(e).flatten().map(|e| {
                        effects::Source {
                            handle: e.handle,
                            template: source_template,
                            ability,
                            previous: world(muzzle),
                            last: cue.frame,
                        }
                    });
                    let destination = if let Some(mount) = style.target_muzzle {
                        let handle = match cue.kind {
                            CueKind::Assisted { receiver, .. } => receiver,
                            CueKind::WeaponFired {
                                target: Some(target),
                                ..
                            } => target,
                            _ => return None,
                        };
                        let other = self.animation.visible(handle)?;
                        config?.firing_point(
                            other.template_id,
                            mount,
                            aim.position,
                            other.facing,
                            other.turret_facing,
                        )?
                    } else {
                        aim.position
                    };
                    let mut to = world(destination);
                    to[2] += f32::from(style.target_height) / 256.;
                    // Projected elevation changes paint order only, never the actual endpoints.
                    let depth = |base: Point, p: [f32; 3]| {
                        let [x, y, z] = world(base);
                        let elevation = project(x, y, z)[1] - project(p[0], p[1], p[2])[1];
                        2. + elevation.max(0.)
                    };
                    let lift = [
                        depth(source_pose.position, world(muzzle)),
                        depth(aim.position, to),
                    ];
                    return (self.in_map(muzzle) && self.in_map(aim.position)).then(|| Effect {
                        shape: Shape::StyledBeam {
                            from: world(muzzle),
                            lift,
                            to,
                            style,
                            source,
                            seed: cue.frame ^ u64::from(cue.sequence).rotate_left(32),
                        },
                        color: [1.0; 3],
                        frame: cue.frame.saturating_add(u64::from(style.delay)),
                        duration: u64::from(style.ticks),
                    });
                }
                if matches!(
                    cue.kind,
                    CueKind::Assisted { .. } | CueKind::Distributed { .. }
                ) {
                    return None;
                }
                if config.is_some_and(|config| config.is_beam(&cue.kind))
                    && self.in_map(aim.position)
                {
                    Some(Effect {
                        shape: Shape::Beam {
                            from: world(muzzle),
                            to: world(aim.position),
                        },
                        color: [1.0, 0.35, 0.14],
                        frame: cue.frame,
                        duration: 3,
                    })
                } else if config
                    .and_then(|cfg| cfg.definition(source_template))
                    .is_some_and(|def| !def.fallback_flash)
                {
                    None
                } else {
                    flare(muzzle, 7.0, [1.0, 0.78, 0.25], 2)
                }
            }
            CueKind::ProjectileArrived { pose, .. } => {
                flare(pose.position, 9.0, [1.0, 0.63, 0.26], ARRIVAL_TICKS)
            }
            CueKind::DamageApplied { pose, .. } => {
                if config.is_some_and(|cfg| !cfg.damage_flash) {
                    return None;
                }
                flare(pose?.position, 5.0, [1.0, 0.7, 0.33], DAMAGE_TICKS)
            }
            CueKind::EntityDestroyed { pose, .. } => {
                flare(pose?.position, 15.0, [1.0, 0.38, 0.1], DEATH_TICKS)
            }
            CueKind::Emitted { .. }
            | CueKind::UnitProduced { .. }
            | CueKind::Charge { .. }
            | CueKind::EntityTransformed { .. }
            | CueKind::BlueprintPlaced { .. }
            | CueKind::ProjectileLaunched { .. } => None,
        }
    }

    pub(super) fn in_map(&self, point: Point) -> bool {
        let cell = CellCoord {
            x: (point.x >> 32) as i32,
            y: (point.y >> 32) as i32,
        };
        self.bounds
            .is_some_and(|bounds| bounds.index(cell).is_some())
    }
}

pub(super) fn cue_point(cue: CueKind) -> Option<Point> {
    cue_pose(cue).map(|pose| pose.position)
}
pub(super) fn cue_pose(cue: CueKind) -> Option<engine_render_proto::fx::Pose> {
    use CueKind::*;
    match cue {
        Assisted {
            source_pose: pose, ..
        }
        | Charge {
            source_pose: pose, ..
        }
        | Distributed {
            source_pose: pose, ..
        }
        | WeaponFired {
            source_pose: pose, ..
        }
        | ProjectileLaunched { pose, .. }
        | ProjectileArrived { pose, .. }
        | Emitted { pose, .. }
        | UnitProduced { pose, .. }
        | BlueprintPlaced { pose, .. } => Some(pose),
        EntityTransformed { .. } => None,
        EntityDestroyed { pose, .. } | DamageApplied { pose, .. } => pose,
    }
}
