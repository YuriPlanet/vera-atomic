// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl SceneVisuals {
    pub(super) fn begin_observation(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        host: Option<&crate::session::SessionHost>,
    ) {
        if self.infantry_water.is_none()
            && let Some(host) = host
        {
            let needed = self
                .assets
                .as_ref()
                .is_some_and(|(config, _)| config.needs_infantry_water());
            self.infantry_water = Some(infantry::WaterIndex::new(host, needed));
        }
        let now = frame.frame;
        if let Some((config, assets)) = &mut self.assets {
            assets.observer = frame.observer;
            self.voxel_tracker.observe_frame(config, frame, cues, host);
        }
        let discontinuity = self
            .last_effect_observation
            .is_some_and(|(observer, previous)| observer != frame.observer || now < previous);
        self.last_effect_observation = Some((frame.observer, now));
        if discontinuity {
            self.map_overlay_cache = None;
            self.effects.clear();
            self.emitters = Default::default();
            self.impact.reset();
            self.animation = Default::default();
            self.animation_pool = Default::default();
            self.debris = Default::default();
            self.environment.reset_view();
            self.sinking.reset();
            self.wake.reset();
        } else {
            self.effects.retain(|effect| effect.opacity(now) > 0.0);
        }
        self.observe_gestures(host, frame);
    }
}

/// A visible single seat is part of the carrier's body, never a second
/// pick target. Only called after the host has passed the visibility gate.
pub(super) fn occupied_seat(
    session: &crate::session::SessionHost,
    config: &VisualConfig,
    assets: &mut VisualAssets,
    parent: &Entity,
    body: &SpriteInstance,
    offset: [i32; 4],
    now: u64,
) -> Result<Option<SpriteInstance>, VisualError> {
    let Some(id) = engine_sim::EntityId::from_wire(parent.handle.0) else {
        return Ok(None);
    };
    let Some((template, facing, turret_facing)) = session.sim().seat_pose(id, 0) else {
        return Ok(None);
    };
    if !assets.has_template(template.0) {
        return Ok(None);
    }
    let subject = Entity {
        template_id: template.0,
        facing,
        turret_facing,
        ..*parent
    };
    let resolved = assets.resolve_frame(
        config,
        &subject,
        VisualPose::Idle {
            elapsed_frames: now,
        },
    )?;
    Ok(Some(SpriteInstance {
        position: std::array::from_fn(|i| body.position[i] + offset[i] as f32 / 256.),
        depth_offset: body.depth_offset + offset[3] as f32,
        primary: false,
        frame: resolved.frame,
        opacity: resolved.opacity,
        ..body.clone()
    }))
}
