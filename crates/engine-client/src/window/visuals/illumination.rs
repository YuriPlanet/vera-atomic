// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local light sources and shading of interpolated artwork.
use crate::{
    lighting::{LightGrid, Lighting, PointLight},
    sprite::SpriteScene,
    terrain::TerrainIndex,
    visuals::VisualConfig,
};
use engine_render_proto::{Handle, Layer, RenderFramePacket};
use std::collections::{HashMap, VecDeque};

pub(in crate::window) struct SceneLighting {
    profile: Lighting,
    map_profile: Lighting,
    sources: Option<Vec<(SourceKey, PointLight)>>,
    grid: LightGrid,
    frame: Option<(u64, Option<u32>)>,
    field_cells: std::sync::Arc<[engine_render_proto::FieldCell]>,
    styles: Vec<Option<crate::visuals::Illumination>>,
    objects: HashMap<Handle, (crate::visuals::Illumination, Layer)>,
    dirty: Vec<[i32; 4]>,
    samples: HashMap<(i32, i32, i16), crate::lighting::LightSample>,
    sample_order: VecDeque<(i32, i32, i16)>,
    transient: Vec<((u64, u32), PointLight)>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum SourceKey {
    Entity(Handle),
    Cue(u64, u32),
    Field(i32, i32, u32),
}

#[cfg(test)]
mod tests;

impl SceneLighting {
    /// Rebuild cached samples only on a profile transition. Keep the original
    /// map lighting intact for the last override to expire.
    pub fn set_scene(&mut self, profile: Option<Lighting>) -> bool {
        let next = profile.unwrap_or(self.map_profile);
        if next == self.profile {
            return false;
        }
        self.profile = next;
        self.samples.clear();
        self.sample_order.clear();
        true
    }

    pub fn invalidate(&mut self) {
        self.frame = None;
    }

    /// Apply an accepted F5 configuration even while the simulation is paused.
    pub fn reconfigure(
        &mut self,
        config: Option<&VisualConfig>,
        frame: &RenderFramePacket,
        geometry: &mut crate::geometry::StaticGeometry,
        terrain: &engine_render_proto::TerrainPacket,
    ) -> Vec<std::ops::Range<usize>> {
        let changed = self.set_scene(config.and_then(VisualConfig::explicit_lighting))
            || self.grid.smooth_terrain != config.is_some_and(|c| c.light_detail.smooth_terrain);
        self.invalidate();
        let sources_changed = self.update(frame, config);
        if changed {
            self.relight(geometry, terrain);
            self.dirty.clear();
            let count = geometry.terrain_vertex_count();
            if count == 0 {
                Vec::new()
            } else {
                std::iter::once(0..count).collect()
            }
        } else if sources_changed {
            self.relight_changed(geometry, terrain)
        } else {
            Vec::new()
        }
    }
    #[cfg(test)]
    pub fn new(profile: Lighting) -> Self {
        Self::with_map(profile, Lighting::default())
    }

    pub fn base_lighting(&self) -> Lighting {
        self.map_profile
    }

    pub fn from_map(
        config: Option<&VisualConfig>,
        map: Option<engine_map::retail::MapLighting>,
    ) -> Self {
        let map_profile = map.map_or_default(|profile| Lighting {
            ambient: profile.ambient,
            rgb: profile.rgb,
            ground: profile.ground,
            level: profile.level,
        });
        let profile = config
            .and_then(VisualConfig::explicit_lighting)
            .unwrap_or(map_profile);
        Self::with_map(profile, map_profile)
    }
    pub fn with_map(profile: Lighting, map_profile: Lighting) -> Self {
        Self {
            profile,
            map_profile,
            sources: None,
            grid: LightGrid::default(),
            frame: None,
            field_cells: Default::default(),
            styles: Vec::new(),
            objects: HashMap::new(),
            dirty: Vec::new(),
            samples: HashMap::new(),
            sample_order: VecDeque::new(),
            transient: Vec::new(),
        }
    }

    /// Rebuild only when the actual source list or a source position changed.
    pub fn update(&mut self, frame: &RenderFramePacket, config: Option<&VisualConfig>) -> bool {
        let smooth = config.is_some_and(|c| c.light_detail.smooth_terrain);
        let styles = config.map_or(&[][..], VisualConfig::illumination_styles);
        let styles = if styles.iter().any(Option::is_some) {
            styles
        } else {
            &[]
        };
        // Two observers can see different emitters even when both field sets are empty.
        let view = (
            frame.frame,
            frame
                .observer
                .or_else(|| frame.fog.as_ref().map(|f| f.observer)),
        );
        if self.frame == Some(view)
            && self.grid.smooth_terrain == smooth
            && self.styles == styles
            && (std::sync::Arc::ptr_eq(&self.field_cells, &frame.fields)
                || self.field_cells == frame.fields)
        {
            return false;
        }
        self.frame = Some(view);
        self.field_cells.clone_from(&frame.fields);
        if self.styles != styles {
            self.styles.clear();
            self.styles.extend_from_slice(styles);
        }
        self.objects.clear();
        if styles.iter().flatten().any(|style| style.modifies_sample()) {
            for entity in &frame.entities {
                if let Some(style) =
                    config.and_then(|config| config.illumination(entity.template_id))
                    && style.modifies_sample()
                {
                    self.objects.insert(entity.handle, (style, entity.layer));
                }
            }
        }
        let has_sources = styles.iter().flatten().any(|style| {
            style.visibility > 0.0 && (style.intensity != 0.0 || style.tint != [0.0; 3])
        });
        let sources: Vec<_> = if has_sources {
            frame
                .entities
                .iter()
                .filter_map(|entity| {
                    if entity.blueprint_pending {
                        return None;
                    }
                    let style = config?.illumination(entity.template_id)?;
                    if style.visibility <= 0.0 || (style.intensity == 0.0 && style.tint == [0.0; 3])
                    {
                        return None;
                    }
                    Some((
                        SourceKey::Entity(entity.handle),
                        PointLight {
                            position: [
                                (entity.x as f64 / 4294967296.0) as f32,
                                (entity.y as f64 / 4294967296.0) as f32,
                            ],
                            visibility: style.visibility,
                            intensity: style.intensity,
                            tint: style.tint,
                        },
                    ))
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut sources = sources;
        if let Some(config) = config {
            for item in frame.fields.iter() {
                let Some(Some(style)) = config.fields.get(item.field as usize) else {
                    continue;
                };
                if item.maximum == 0 || item.level == 0 {
                    continue;
                }
                let power =
                    f32::from(item.level.min(item.maximum)) / f32::from(item.maximum) / 100.;
                sources.push((
                    SourceKey::Field(item.x, item.y, item.field),
                    PointLight {
                        position: [item.x as f32 + 0.5, item.y as f32 + 0.5],
                        visibility: 128.,
                        intensity: f32::from(style.light) * power,
                        tint: style.color.map(|v| {
                            (2. * f32::from(v) / 255. - 1.) * f32::from(style.tint) * power
                        }),
                    },
                ));
            }
        }
        sources.extend(
            self.transient
                .iter()
                .map(|&((frame, sequence), light)| (SourceKey::Cue(frame, sequence), light)),
        );
        sources.sort_unstable_by_key(|(handle, _)| *handle);
        if self.sources.as_ref() == Some(&sources) && self.grid.smooth_terrain == smooth {
            return false;
        }
        self.dirty.clear();
        let mut tiles = std::collections::BTreeSet::new();
        if let Some(previous) = &self.sources {
            let (mut old_index, mut new_index) = (0, 0);
            while old_index < previous.len() || new_index < sources.len() {
                let old = previous.get(old_index);
                let new = sources.get(new_index);
                let take_old = old.is_some_and(|old| new.is_none_or(|new| old.0 <= new.0));
                let take_new = new.is_some_and(|new| old.is_none_or(|old| new.0 <= old.0));
                let old_light = old.filter(|_| take_old).map(|entry| &entry.1);
                let new_light = new.filter(|_| take_new).map(|entry| &entry.1);
                old_index += usize::from(take_old);
                new_index += usize::from(take_new);
                if old_light == new_light {
                    continue;
                }
                if let Some((SourceKey::Field(x, y, _), _)) = old.filter(|_| take_old).or(new) {
                    tiles.insert((x.div_euclid(16) * 16, y.div_euclid(16) * 16));
                    continue;
                }
                for light in [old_light, new_light].into_iter().flatten() {
                    let radius = light.visibility / 256.0;
                    self.dirty.push([
                        (light.position[0] - radius).floor() as i32,
                        (light.position[1] - radius).floor() as i32,
                        (light.position[0] + radius).ceil() as i32,
                        (light.position[1] + radius).ceil() as i32,
                    ]);
                }
            }
        }
        self.dirty
            .extend(tiles.into_iter().map(|(x, y)| [x, y, x + 15, y + 15]));
        self.grid = LightGrid::new(&sources.iter().map(|(_, light)| *light).collect::<Vec<_>>())
            .with_terrain_smoothing(smooth);
        self.samples.clear();
        self.sample_order.clear();
        self.sources = Some(sources);
        true
    }

    pub fn update_transient(
        &mut self,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
        lights: Vec<((u64, u32), PointLight)>,
    ) -> bool {
        if self.transient != lights {
            self.transient = lights;
            self.invalidate();
        }
        self.update(frame, config)
    }

    pub fn relight(
        &self,
        geometry: &mut crate::geometry::StaticGeometry,
        terrain: &engine_render_proto::TerrainPacket,
    ) {
        geometry.relight(terrain, self.profile, &self.grid);
    }

    pub fn relight_changed(
        &mut self,
        geometry: &mut crate::geometry::StaticGeometry,
        terrain: &engine_render_proto::TerrainPacket,
    ) -> Vec<std::ops::Range<usize>> {
        let ranges = geometry.relight_regions(terrain, self.profile, &self.grid, &self.dirty);
        self.dirty.clear();
        ranges
    }

    pub fn apply(&mut self, terrain: &TerrainIndex, sprites: &mut SpriteScene) {
        if self.uses_default_uniform_lighting() {
            return;
        }
        for sprite in &mut sprites.instances {
            self.shade_sprite_inner(terrain, sprite);
        }
    }

    pub fn shade_sprite(
        &mut self,
        terrain: &TerrainIndex,
        sprite: &mut crate::sprite::SpriteInstance,
    ) {
        if self.uses_default_uniform_lighting() {
            return;
        }
        self.shade_sprite_inner(terrain, sprite);
    }

    fn uses_default_uniform_lighting(&self) -> bool {
        self.profile == Lighting::default()
            && self.sources.as_ref().is_none_or(Vec::is_empty)
            && self.objects.is_empty()
    }

    fn shade_sprite_inner(
        &mut self,
        terrain: &TerrainIndex,
        sprite: &mut crate::sprite::SpriteInstance,
    ) {
        if sprite.frame.darken() {
            return;
        }
        let [x, y, z] = sprite.position;
        let cell = [x.floor(), y.floor()];
        let elevation = terrain.height(cell[0] as i32, cell[1] as i32);
        let key = (cell[0] as i32, cell[1] as i32, elevation);
        let mut sample = if let Some(&sample) = self.samples.get(&key) {
            sample
        } else {
            let sample = self
                .grid
                .sample(self.profile, [cell[0] + 0.5, cell[1] + 0.5], elevation);
            if self.samples.len() >= engine_sim::MAX_ENTITIES
                && let Some(oldest) = self.sample_order.pop_front()
            {
                self.samples.remove(&oldest);
            }
            self.samples.insert(key, sample);
            self.sample_order.push_back(key);
            sample
        };
        if let Some((style, layer)) = self.objects.get(&sprite.entity) {
            let airborne = if style.air_level_scale > 0. && *layer == Layer::Air {
                Some((
                    z - f32::from(elevation) * (13.0 / 32.0),
                    style.air_level_scale,
                ))
            } else {
                None
            };
            sample = self
                .profile
                .object_sample(sample, style.extra_light, airborne);
            if style.intensity_only {
                sample.tint = [1.; 3];
            }
        }
        sprite.lighting = [
            sample.tint[0],
            sample.tint[1],
            sample.tint[2],
            sample.intensity,
        ];
    }
}
