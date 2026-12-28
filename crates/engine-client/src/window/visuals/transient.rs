// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl SceneVisuals {
    pub(super) fn begin_transient<'a>(
        &mut self,
        frame: &'a RenderFramePacket,
        host: Option<&'a crate::session::SessionHost>,
    ) -> Option<animation_pool::Observation<'a>> {
        let now = frame.frame;
        self.debris.retain_at(now);
        self.smudges.retain_at(now);
        self.animation
            .begin(now, self.assets.as_ref().map(|(config, _)| config));
        self.assets
            .as_ref()
            .map(|(cfg, _)| self.animation_pool.begin(cfg, frame, host.map(|h| h.sim())))
    }

    pub(super) fn capture_actions(
        &mut self,
        frame: &RenderFramePacket,
        original: &[Cue],
        cues: &[Cue],
        host: Option<&crate::session::SessionHost>,
    ) -> usize {
        let now = frame.frame;
        let (mut dropped, sites) = self.animation.index_targets(
            frame,
            host,
            self.assets.as_ref().map(|(cfg, _)| cfg),
            original,
        );
        if let Some((config, _)) = &self.assets {
            for cue in original {
                let death_on_map = matches!(cue.kind, CueKind::EntityDestroyed { pose: Some(pose), .. }
                    if self.in_map(pose.position));
                if let CueKind::EntityDestroyed {
                    entity,
                    pose: Some(pose),
                    ..
                } = cue.kind
                    && death_on_map
                    && wake::water(host, pose.surface_id, pose.position.x, pose.position.y)
                {
                    self.sinking
                        .observe(config, cue, self.animation.observed_entity(entity), now);
                }
                dropped += self.animation.capture(
                    config,
                    cue,
                    now,
                    death_on_map && sites.permits(frame, config, &cue.kind),
                    host,
                    self.infantry_water.as_ref(),
                );
            }
            self.animation.observe_offset_launches(cues, now);
        }
        dropped
    }

    pub(super) fn update_transient(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
        terrain: Option<&TerrainIndex>,
        host: Option<&crate::session::SessionHost>,
        observation: Option<animation_pool::Observation<'_>>,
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
        if let (Some((config, assets)), Some(observation)) = (&mut self.assets, observation) {
            dropped += self.animation_pool.update(
                config,
                assets,
                &mut self.sprites,
                animation_pool::Input {
                    observation,
                    cues,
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
