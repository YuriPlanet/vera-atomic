// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl SceneVisuals {
    pub(super) fn update_transient(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
        terrain: Option<&TerrainIndex>,
        host: Option<&crate::session::SessionHost>,
    ) -> Result<usize, VisualError> {
        let now = frame.frame;
        let mut dropped = 0;
        let muzzles: BTreeMap<_, _> =
            self.assets
                .as_ref()
                .filter(|(config, _)| {
                    config.animations.bindings.iter().any(|binding| {
                        binding.trigger == crate::visuals::AnimationTrigger::WeaponFired
                    })
                })
                .map(|(config, _)| {
                    cues.iter()
                        .filter_map(|cue| {
                            self.animation
                                .muzzle(config, cue, now)
                                .map(|point| ((cue.frame, cue.sequence), point))
                        })
                        .collect()
                })
                .unwrap_or_default();
        if let Some((config, assets)) = &mut self.assets {
            dropped += self.animation_pool.update(
                config,
                assets,
                &mut self.sprites,
                animation_pool::Input {
                    frame,
                    cues,
                    sim: host.map(|h| h.sim()),
                    muzzles: &muzzles,
                    bounds: self.bounds,
                },
            )?;
        }
        dropped += self.apply_cue_effects(cues, frame, host);
        dropped += self.emitters.update(
            emitters::Observation {
                frame,
                cues,
                config: self.assets.as_ref().map(|(config, _)| config),
                assets: self.assets.as_ref().map(|(_, assets)| assets),
                host,
                terrain,
                alpha: visual_alpha,
            },
            &mut self.effects,
            MAX_ACTIVE_EFFECTS.saturating_sub(self.debris.count()),
        );
        if let Some((config, assets)) = &mut self.assets {
            let first = self.animation_pool.len();
            dropped += particles::step(
                &mut self.effects,
                &mut self.animation_pool,
                &mut self.sprites,
                (config, assets),
                frame,
                terrain,
            )?;
            self.animation_pool
                .draw_from(first, now, config, assets, &mut self.sprites)?;
            dropped += self.debris.append(
                config,
                assets,
                &mut self.sprites,
                extended::DrawContext {
                    fog: frame.fog.as_ref(),
                    bounds: self.bounds,
                    frame: now,
                    terrain,
                    host,
                },
                &mut self.animation_pool,
            )?;
        }
        if let Some(host) = host
            && terrain.is_some()
        {
            dropped += self.place_clip_marks(frame, host);
        }
        if let (Some((config, assets)), Some(terrain)) = (&mut self.assets, terrain) {
            self.smudges.append_art(
                config,
                assets,
                &mut self.sprites,
                terrain,
                now,
                frame.fog.as_ref(),
            )?;
            #[cfg(test)]
            if let Some(audit) = &mut self.audit {
                self.smudges.observe_marks(
                    audit,
                    config,
                    &self.animation_pool.stamps,
                    now,
                    &self.sprites,
                );
            }
        }
        Ok(dropped)
    }
}
