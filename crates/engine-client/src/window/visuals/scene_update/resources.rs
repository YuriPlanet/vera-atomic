// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble observed resource bodies, projected shadows and environment layers.
use super::*;
use crate::visuals::ResolvedVisual;
use engine_render_proto::ResourceCell;

/// One entry per observed resource, in snapshot order. A changed amount,
/// slope, position or observer order is a miss, never a search over the map.
/// Only the material is reusable. Visibility, surface support and animation
/// still run against this tick's observation.
#[derive(Default)]
pub(in crate::window::visuals) struct ResourceArt(Vec<(ResourceCell, u8, Option<ResolvedVisual>)>);

impl ResourceArt {
    fn resolve(
        &mut self,
        index: usize,
        cell: ResourceCell,
        ramp: u8,
        load: impl FnOnce() -> Result<Option<ResolvedVisual>, VisualError>,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        if let Some((old, slope, art)) = self.0.get(index)
            && *old == cell
            && *slope == ramp
        {
            return Ok(art.clone());
        }
        let art = load()?;
        let entry = (cell, ramp, art.clone());
        if let Some(slot) = self.0.get_mut(index) {
            *slot = entry;
        } else {
            debug_assert_eq!(index, self.0.len());
            self.0.push(entry);
        }
        Ok(art)
    }
}

impl SceneVisuals {
    pub(super) fn append_resources(
        &mut self,
        frame: &RenderFramePacket,
        terrain: Option<&TerrainIndex>,
    ) -> Result<(), VisualError> {
        let now = frame.frame;
        let mut observed = 0;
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
            let ramp = terrain
                .and_then(|t| t.ramp(resource.x, resource.y))
                .unwrap_or(0);
            let visual = if let Some((config, assets)) = &mut self.assets {
                let visual = self.resource_art.resolve(observed, *resource, ramp, || {
                    let (config, mut assets) = assets.at(config, resource.x, resource.y);
                    assets.resolve_resource_at(
                        config,
                        resource.resource,
                        resource.amount,
                        resource.capacity,
                        [resource.x, resource.y],
                        ramp,
                    )
                })?;
                observed += 1;
                visual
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
                audit.resource(config, resource, ramp, &sprite);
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
        self.resource_art.0.truncate(observed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_resource_requires_the_same_cell_amount_and_surface() {
        let mut cache = ResourceArt::default();
        let mut cell = ResourceCell {
            x: 0,
            y: 3,
            height: 1,
            resource: 2,
            amount: 5,
            capacity: 10,
        };
        cache.resolve(0, cell, 0, || Ok(None)).unwrap();
        cache
            .resolve(0, cell, 0, || panic!("unchanged material"))
            .unwrap();
        let miss = || Err(crate::ini::diagnostic("test", "ResourceVisual", 0, "miss"));
        assert!(cache.resolve(0, cell, 1, miss).is_err());
        cell.amount += 1;
        assert!(cache.resolve(0, cell, 0, miss).is_err());
        cell.amount -= 1;
        cell.x += 1;
        assert!(cache.resolve(0, cell, 0, miss).is_err());
    }
}
