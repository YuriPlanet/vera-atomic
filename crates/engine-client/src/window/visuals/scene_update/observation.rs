// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl SceneVisuals {
    #[cfg(test)]
    pub(super) fn begin_audit(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&crate::session::SessionHost>,
        cues: &[Cue],
    ) {
        self.animation_pool.audit_enabled = self.audit.is_some();
        let Some(audit) = self.audit.as_mut() else {
            return;
        };
        audit.begin(frame, host.map(|h| h.sim()), cues);
        if let (Some(matches), Some((config, _)), Some(host)) =
            (&self.state_tints.audit, &self.assets, host)
        {
            for (entity, index) in matches {
                audit.material_gate(config, host.sim(), entity, *index);
            }
        }
    }

    // Redraws can include the previous packet, with additional late cues.
    // The session assigns one sequence per event, across all cue kinds.
    pub(super) fn unseen_cues<'a>(
        &mut self,
        frame: &RenderFramePacket,
        cues: &'a [Cue],
    ) -> std::borrow::Cow<'a, [Cue]> {
        if self.last_effect_observation != Some((frame.observer, frame.frame)) {
            self.observed_cues.clear();
        }
        let mut fresh = None;
        for (i, cue) in cues.iter().enumerate() {
            if !self.observed_cues.insert((cue.frame, cue.sequence)) {
                fresh.get_or_insert_with(|| cues[..i].to_vec());
            } else if let Some(output) = &mut fresh {
                output.push(*cue);
            }
        }
        fresh.map_or(std::borrow::Cow::Borrowed(cues), std::borrow::Cow::Owned)
    }

    pub(super) fn effect_cues<'a>(&self, cues: &'a [Cue]) -> std::borrow::Cow<'a, [Cue]> {
        if let Some(config) = self.config()
            && cues.iter().any(|c| !config.death_effects.accepts(&c.kind))
        {
            std::borrow::Cow::Owned(
                cues.iter()
                    .copied()
                    .filter(|c| config.death_effects.accepts(&c.kind))
                    .collect(),
            )
        } else {
            std::borrow::Cow::Borrowed(cues)
        }
    }

    pub(super) fn fallback_marker(
        &mut self,
        entity: &Entity,
        entity_index: usize,
        position: [f32; 3],
        visual_alpha: &[Option<i64>],
        terrain: Option<&TerrainIndex>,
        ignore_fog: bool,
    ) {
        if !entity.blueprint_pending {
            self.marker_samples
                .push((self.sprites.instances.len(), entity_index));
        }
        let frame = if entity.blueprint_pending {
            self.markers.blueprint()
        } else {
            self.markers
                .frame(entity.facing, entity.identity.display_house())
        };
        let policy = self
            .assets
            .as_ref()
            .and_then(|(config, _)| config.definition(entity.template_id));
        self.sprites.instances.push(SpriteInstance {
            entity: entity.handle,
            frame,
            position,
            opacity: marker_opacity(entity, visual_alpha),
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: policy.is_none_or(|def| def.pickable) || !entity.identity.identified(),
            pick_through: policy.is_some_and(|def| def.pick_through),
            band: depth_bias::band(entity, policy, terrain),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog,
        });
    }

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
            self.state_tints = Default::default();
            self.map_overlay_cache = None;
            self.effects.clear();
            self.emitters = Default::default();
            self.impact.reset();
            self.flashes = Default::default();
            self.animation = Default::default();
            self.animation_pool = Default::default();
            self.smudges = Default::default();
            self.debris = Default::default();
            self.environment.reset_view();
            self.sinking.reset();
            self.wake.reset();
        } else {
            self.effects.retain(|effect| effect.opacity(now) > 0.0);
        }
        if let Some(host) = host {
            #[cfg(test)]
            if self.audit.is_some() {
                self.state_tints.audit.get_or_insert_default();
            }
            self.state_tints
                .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
        } else {
            self.state_tints = Default::default();
        }
        self.flashes.observe(frame);
        self.observe_gestures(host, frame);
    }
}

/// A visible single seat is part of the carrier's body, never a second
/// pick target. Only called after the host has passed the visibility gate.
pub(super) fn occupied_seat(
    session: &crate::session::SessionHost,
    config: &VisualConfig,
    assets: &mut VisualAssets,
    instances: &mut Vec<SpriteInstance>,
    parent: &Entity,
    seat: crate::visuals::VisibleSeat,
    now: u64,
) -> Result<(), VisualError> {
    let sim = session.sim();
    let Some((template, facing, turret_facing)) =
        engine_sim::EntityId::from_wire(parent.handle.0).and_then(|host| sim.seat_pose(host, 0))
    else {
        return Ok(());
    };
    if !assets.has_template(template.0) {
        return Ok(());
    };
    let mut yaw = seat.facing.unwrap_or(facing);
    let body = instances.last().expect("host body").clone();
    let mut position = std::array::from_fn(|i| body.position[i] + seat.offset[i] as f32 / 256.);
    // Never reconstruct an unseen approach cell for an opposing observer.
    if assets
        .observer
        .is_none_or(|viewer| parent.identity.controlled_by(viewer))
        && let Some(id) = engine_sim::EntityId::from_wire(parent.handle.0)
        && let Some(status) = seat.entry_status
        && sim.status_visible_to(assets.observer.map(engine_sim::HouseId), id, status)
        && let Some((left, duration)) = sim.observe_status_remaining(id, status)
        && let Some(pose) = sim.seat_origin(id, 0)
    {
        let origin = [
            pose.position.x.to_bits(),
            pose.position.y.to_bits(),
            pose.z.to_bits(),
        ];
        let goal = position.map(|value| (f64::from(value) * Q32) as i64);
        let (progress, angle) = transfer_phase(
            origin,
            goal,
            facing,
            yaw,
            duration.saturating_sub(left) as f32 / duration.max(1) as f32,
        );
        yaw = angle;
        for (axis, start) in position.iter_mut().zip(origin) {
            let base = (start as f64 / Q32) as f32;
            *axis = base + (*axis - base) * progress;
        }
    }
    let subject = Entity {
        template_id: template.0,
        facing: yaw,
        turret_facing,
        health: None,
        ..*parent
    };
    let layers = config.layers(template.0);
    let mut append = |resolved: crate::visuals::ResolvedVisual| {
        instances.push(SpriteInstance {
            position,
            depth_offset: body.depth_offset + seat.offset[3] as f32,
            primary: false,
            frame: resolved.frame,
            opacity: resolved.opacity,
            ..body.clone()
        })
    };
    for behind in [true, false] {
        if !behind {
            append(assets.resolve_frame(
                config,
                &subject,
                VisualPose::Idle {
                    elapsed_frames: now,
                },
            )?);
        }
        for (index, layer) in layers.iter().enumerate() {
            if layer.behind != behind || !assets.has_layer(template.0, index) {
                continue;
            }
            // A seat only exposes public geometry. Do not evaluate predicates
            // against the host, or recover the guest's private handle.
            if layer.state != Default::default() {
                continue;
            }
            let pose = layer.pose(now, None);
            append(assets.resolve_layer(config, &subject, index, pose)?);
        }
    }
    Ok(())
}
