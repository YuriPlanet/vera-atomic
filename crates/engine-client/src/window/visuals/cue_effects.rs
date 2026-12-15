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
    pub(super) fn apply_cue_effects(&mut self, cues: &[Cue], now: u64) -> usize {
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
            .map(|(cue, suppress)| self.apply_effects(cue, now, suppress))
            .sum()
    }

    fn apply_effects(&mut self, cue: &Cue, now: u64, suppress_fallback: bool) -> usize {
        let Some(age) = now.checked_sub(cue.frame) else {
            return 0;
        };
        let config = self.assets.as_ref().map(|(config, _)| config);
        let muzzle = config.and_then(|config| self.animation.muzzle(config, cue, now));
        let mut dropped = 0;
        let beam_style = config.and_then(|config| config.beam(&cue.kind));
        if (beam_style.is_some() || (!suppress_fallback && !self.animation_pool.replaces(cue)))
            && let Some(effect) = self.effect(cue, muzzle)
            && effect.opacity(now) > 0.0
        {
            if self.effects.len() + self.debris.count() < MAX_ACTIVE_EFFECTS {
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
                && age < u64::from(style.ticks)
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

    fn effect(&self, cue: &Cue, muzzle: Option<Point>) -> Option<Effect> {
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
                source_pose,
                source_template,
                destination: aim,
                ..
            }
            | CueKind::WeaponFired {
                source_pose,
                source_template,
                aim,
                ..
            } => {
                if !self.in_map(source_pose.position) {
                    return None;
                }
                let muzzle = muzzle.unwrap_or(source_pose.position);
                if let Some(style) = config.and_then(|config| config.beam(&cue.kind)) {
                    let mut to = world(aim.position);
                    to[2] += f32::from(style.target_height) / 256.;
                    return (self.in_map(muzzle) && self.in_map(aim.position)).then(|| Effect {
                        shape: Shape::StyledBeam {
                            from: world(muzzle),
                            to,
                            style,
                            seed: cue.frame ^ u64::from(cue.sequence).rotate_left(32),
                        },
                        color: [1.0; 3],
                        frame: cue.frame,
                        duration: u64::from(style.ticks),
                    });
                }
                if matches!(cue.kind, CueKind::Assisted { .. }) {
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
                flare(pose?.position, 5.0, [1.0, 0.7, 0.33], DAMAGE_TICKS)
            }
            CueKind::EntityDestroyed { pose, .. } => {
                flare(pose?.position, 15.0, [1.0, 0.38, 0.1], DEATH_TICKS)
            }
            CueKind::UnitProduced { .. }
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
        | WeaponFired {
            source_pose: pose, ..
        }
        | ProjectileLaunched { pose, .. }
        | ProjectileArrived { pose, .. }
        | UnitProduced { pose, .. }
        | BlueprintPlaced { pose, .. } => Some(pose),
        EntityTransformed { .. } => None,
        EntityDestroyed { pose, .. } | DamageApplied { pose, .. } => pose,
    }
}
