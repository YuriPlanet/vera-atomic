// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl VisualConfig {
    pub fn is_beam(&self, cue: &CueKind) -> bool {
        let CueKind::WeaponFired {
            source_template,
            ability,
            ..
        } = *cue
        else {
            return false;
        };
        self.definition(source_template)
            .is_some_and(|def| def.fire_beam.contains(&ability))
    }

    pub fn particles(&self, cue: &CueKind) -> Option<ParticleStyle> {
        let (trigger, template) = effects::cue_owner(cue);
        self.definition(template)?.particle?.matching(trigger)
    }

    pub fn smudge(&self, cue: &CueKind) -> Option<SmudgeStyle> {
        let (trigger, template) = effects::cue_owner(cue);
        self.definition(template)?.smudge?.matching(trigger)
    }

    #[cfg(feature = "window")]
    pub(crate) fn smudge_template(&self, cue: &CueKind) -> u32 {
        effects::cue_owner(cue).1
    }

    #[cfg(feature = "window")]
    pub(crate) fn smudge_art_name(&self, template: u32) -> Option<&str> {
        self.smudge_bindings.get(template as usize)?.as_deref()
    }

    /// Resolve a configured visual-only FLH from the committed shot pose.
    /// Leptons use 256 per world cell. Positive L is left of the facing.
    pub fn muzzle(&self, cue: &CueKind) -> Option<Point> {
        self.muzzle_facing(cue, None)
    }

    /// Use the observed presentation facing when an independent turret is available.
    pub fn muzzle_facing(&self, cue: &CueKind, facing_override: Option<u16>) -> Option<Point> {
        let (CueKind::Assisted {
            source_template,
            ability,
            source_pose,
            facing,
            ..
        }
        | CueKind::WeaponFired {
            source_template,
            ability,
            source_pose,
            facing,
            ..
        }) = *cue
        else {
            return None;
        };
        if let CueKind::WeaponFired {
            port: Some(seat), ..
        } = *cue
            && let Some(&[u, v]) = self
                .definition(source_template)?
                .fire_ports
                .get(usize::from(seat))
        {
            let scale = 1_i64 << 32;
            let p = source_pose.position;
            return Some(Point {
                x: p.x.saturating_add(i64::from(u + 2 * v) * scale / 60),
                y: p.y.saturating_add(i64::from(2 * v - u) * scale / 60),
                z: p.z,
            });
        }
        self.firing_point(
            source_template,
            ability,
            source_pose.position,
            facing,
            facing_override,
        )
    }
}
