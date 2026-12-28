// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble observed resource bodies, projected shadows and environment layers.
use super::*;

impl SceneVisuals {
    pub(super) fn append_resources(
        &mut self,
        frame: &RenderFramePacket,
        terrain: Option<&TerrainIndex>,
    ) -> Result<(), VisualError> {
        let now = frame.frame;
        for resource in frame
            .resources
            .iter()
            .filter(|resource| {
                frame.fog.as_ref().is_none_or(|fog| {
                    fog.get(resource.x, resource.y) == engine_render_proto::fog::FogCell::Visible
                })
            })
            .chain(self.fog_memory.resources())
        {
            if resource.amount <= 0 || resource.capacity <= 0 {
                continue;
            }
            let stage = ((i128::from(resource.amount.min(resource.capacity)) * 12 - 1)
                / i128::from(resource.capacity)
                + 1) as u8;
            let ramp = || {
                terrain
                    .and_then(|t| t.ramp(resource.x, resource.y))
                    .unwrap_or(0)
            };
            let visual = if let Some((config, assets)) = &mut self.assets {
                let (config, mut assets) = assets.at(config, resource.x, resource.y);
                assets.resolve_resource_at(
                    config,
                    resource.resource,
                    resource.amount,
                    resource.capacity,
                    [resource.x, resource.y],
                    ramp(),
                )?
            } else {
                None
            };
            if visual.is_none()
                && self
                    .assets
                    .as_ref()
                    .is_some_and(|(c, _)| !c.fallbacks.markers)
            {
                return Err(crate::ini::diagnostic(
                    "resource",
                    "ResourceVisual",
                    0,
                    format!("missing material for tile resource {}", resource.resource),
                ));
            }
            let position = [
                resource.x as f32 + 0.5,
                resource.y as f32 + 0.5,
                f32::from(resource.height) * (13.0 / 32.0),
            ];
            if let Some(shadow) = visual.as_ref().and_then(|visual| visual.shadow.as_ref()) {
                self.sprites.instances.push(SpriteInstance {
                    entity: Handle(u64::MAX),
                    frame: std::sync::Arc::clone(shadow),
                    position,
                    opacity: 1.0,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                });
            }
            #[cfg(test)]
            let mounted = visual.is_some();
            let mut sprite = SpriteInstance {
                entity: Handle(u64::MAX),
                frame: visual.map_or_else(
                    || self.markers.resource(resource.resource, stage),
                    |value| value.frame,
                ),
                position,
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            };
            if let Some(index) = terrain {
                self.depth_support.support_surface(&mut sprite, index);
            }
            #[cfg(test)]
            if mounted
                && let (Some(audit), Some((config, _))) = (&mut self.audit, &self.assets)
                && frame.fog.as_ref().is_none_or(|fog| {
                    fog.get(resource.x, resource.y) == engine_render_proto::fog::FogCell::Visible
                })
            {
                audit.resource(config, resource, ramp(), &sprite);
            }
            self.sprites.instances.push(sprite);
            if let Some((config, assets)) = &mut self.assets
                && let Some((initial, elapsed)) = self.environment.resource(resource, config, now)
            {
                let v = assets.resolve_animation(config, initial.clip, elapsed)?;
                let mut point = position;
                point[2] = terrain
                    .and_then(|t| t.ground_height([point[0], point[1]]))
                    .unwrap_or(position[2]);
                self.sprites.instances.push(SpriteInstance {
                    entity: Handle(u64::MAX),
                    frame: v.frame,
                    position: point,
                    opacity: v.opacity,
                    tint: [1.; 3],
                    lighting: [1.; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.,
                    color_mask: [0; 3],
                    ignore_fog: false,
                });
            }
        }
        Ok(())
    }
}
