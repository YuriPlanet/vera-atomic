// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve authored poses and cache sprites, including their per-pixel depth.
mod render;
use super::frame_cache::CacheKey;
use super::{FrameKey, ResolvedVisual, VisualAssets, empty_shp_frame, error};
use crate::{
    sprite::SpriteFrame,
    visuals::{
        Remap, VisualConfig, VisualDef, VisualError, VisualKind, VisualPose, config::ShpDepthMode,
        voxel,
    },
};
use engine_render_proto::Entity;
use std::sync::Arc;

pub(super) struct Projection {
    pub(super) facing: u16,
    pub(super) material: u32,
    pub(super) ramp: Option<u8>,
    pub(super) overrides: super::VoxelOverrides,
}

struct ShadowProjection {
    frame: u32,
    shadow_scale: u16,
    ramp: Option<u8>,
    ground_gradient: Option<[i16; 2]>,
    voxel_pose: Option<voxel::pose::VoxelPose>,
}

impl VisualAssets {
    /// Resolve a presentation-only smudge stage; missing optional assets use the fallback.
    #[cfg(feature = "window")]
    pub(crate) fn resolve_smudge(
        &mut self,
        config: &VisualConfig,
        template: u32,
        depth: u32,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some(name) = config
            .smudge_bindings
            .get(template as usize)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        self.resolve_mark(config, name, depth)
    }

    #[cfg(feature = "window")]
    pub(crate) fn resolve_mark(
        &mut self,
        config: &VisualConfig,
        name: &str,
        depth: u32,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some(range) = config.smudge_catalog.get(name) else {
            return Ok(None);
        };
        let index = range.start + (depth as usize).min(range.len() - 1);
        let def = &config.smudge_art[index];
        let Some(binding) = self
            .bindings
            .material_by_smudge
            .get(index)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        if !binding.matches(def) {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let material = binding.id;
        self.resolve_def(
            config,
            None,
            VisualPose::Frame { index: 0 },
            def,
            Projection {
                facing: 0,
                material,
                ramp: None,
                overrides: super::VoxelOverrides::default(),
            },
        )
        .map(Some)
    }

    /// Resolve both source planes, including fully transparent paired masks.
    #[cfg(feature = "window")]
    pub(in crate::visuals) fn resolve_overlay_frames(
        &mut self,
        config: &VisualConfig,
        name: &str,
        data: u8,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some((index, (_, def))) = config
            .map_overlays
            .iter()
            .enumerate()
            .find(|(_, (key, _))| key.eq_ignore_ascii_case(name))
        else {
            return Ok(None);
        };
        let Some(binding) = self
            .bindings
            .material_by_map_overlay
            .get(index)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        if !binding.matches(def) {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        if u32::from(data) >= def.idle.frames {
            return Ok(None);
        }
        let material = binding.id;
        self.resolve_def(
            config,
            None,
            VisualPose::Frame {
                index: def.idle.start + u32::from(data),
            },
            def,
            Projection {
                facing: 0,
                material,
                ramp: None,
                overrides: super::VoxelOverrides::default(),
            },
        )
        .map(Some)
    }

    #[cfg(feature = "window")]
    pub(crate) fn resolve_map_overlay(
        &mut self,
        config: &VisualConfig,
        name: &str,
        data: u8,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some(mut visual) = self.resolve_overlay_frames(config, name, data)? else {
            return Ok(None);
        };
        // Empty paired SHP frames share a transparent cache sentinel. It has
        // ordinary colour/depth defaults, so never publish it as a map shadow.
        if let (Some(shadow), Some(blank)) = (&visual.shadow, &self.blank)
            && Arc::ptr_eq(shadow, blank)
        {
            visual.shadow = None;
        }
        Ok(Some(visual))
    }
    /// Resolve a positive resource amount to its authored SHP stage.
    pub fn resolve_resource(
        &mut self,
        config: &VisualConfig,
        resource: u32,
        amount: i64,
        capacity: i64,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        self.resolve_resource_at(config, resource, amount, capacity, [0, 0], 0)
    }
    pub(crate) fn resolve_resource_at(
        &mut self,
        config: &VisualConfig,
        resource: u32,
        amount: i64,
        capacity: i64,
        cell: [i32; 2],
        ramp: u8,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some(set) = config
            .resources
            .get(resource as usize)
            .and_then(Option::as_ref)
        else {
            return Ok(None);
        };
        let index = set.index(cell, ramp);
        let Some(def) = config.resource_art.get(index) else {
            return Ok(None);
        };
        if amount <= 0 || capacity <= 0 {
            return Ok(None);
        }
        let material = self
            .bindings
            .material_by_resource
            .get(index)
            .and_then(Option::as_ref);
        let Some(material) = material else {
            return Err(error(&def.image, "resource visual was not loaded"));
        };
        if !material.matches(def) {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let material = material.id;
        let frames = def.idle.frames;
        let stage = if capacity == 1 {
            frames - 1
        } else {
            ((i128::from(amount.min(capacity) - 1) * i128::from(frames - 1))
                / i128::from(capacity - 1)) as u32
        };
        self.resolve_def(
            config,
            None,
            VisualPose::Idle {
                elapsed_frames: u64::from(stage),
            },
            def,
            Projection {
                facing: 0,
                material,
                ramp: None,
                overrides: super::VoxelOverrides::default(),
            },
        )
        .map(Some)
    }

    pub(super) fn resolve_def(
        &mut self,
        config: &VisualConfig,
        entity: Option<&Entity>,
        pose: VisualPose,
        def: &VisualDef,
        projection: Projection,
    ) -> Result<ResolvedVisual, VisualError> {
        let Projection {
            facing,
            material: material_id,
            ramp,
            overrides,
        } = projection;
        if self.bindings.asset_profile != config.asset_profile {
            return Err(error(
                &def.image,
                "asset profile differs from loaded assets",
            ));
        }
        let material = &self.materials[material_id as usize];
        let hva_matches = match (&def.kind, &material.hva) {
            (VisualKind::Shp, None) => true,
            (VisualKind::Vxl { hva }, Some(loaded)) => hva.eq_ignore_ascii_case(loaded),
            _ => false,
        };
        let vpl_matches = match (&def.vpl, &material.vpl) {
            (None, None) => true,
            (Some(name), Some(loaded)) => name.eq_ignore_ascii_case(loaded),
            _ => false,
        };
        if !material.matches_shape(def)
            || !def.palette.eq_ignore_ascii_case(
                material
                    .primary_palette
                    .as_deref()
                    .unwrap_or(&material.palette),
            )
            || def.palette_style != material.palette_style
            || !hva_matches
            || !vpl_matches
        {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let (layout, elapsed) = match pose {
            VisualPose::Frame { index } => (
                crate::visuals::FrameLayout {
                    start: index,
                    facings: 1,
                    facing_stride: 1,
                    frames: 1,
                    ticks_per_frame: 1,
                    facing_offset: 0,
                },
                0,
            ),
            VisualPose::Action {
                action,
                elapsed_frames,
            } => {
                let layout = def
                    .infantry
                    .as_ref()
                    .and_then(|sequence| sequence.layout(action))
                    .ok_or_else(|| error(&def.image, "visual action is not configured"))?;
                (layout, elapsed_frames)
            }
            VisualPose::Connectivity { index } => {
                let connectivity = def
                    .connectivity
                    .as_ref()
                    .ok_or_else(|| error(&def.image, "visual has no connectivity layout"))?;
                let layout = connectivity.layout();
                if index >= layout.frames {
                    return Err(error(&def.image, "connectivity frame is out of range"));
                }
                (layout, u64::from(index))
            }
            VisualPose::Idle { elapsed_frames } => (def.idle, elapsed_frames),
            VisualPose::Moving { elapsed_frames } => {
                (def.moving.unwrap_or(def.idle), elapsed_frames)
            }
            VisualPose::Firing { elapsed_frames } => (
                def.fire.unwrap_or(def.idle),
                if def.fire.is_some() {
                    elapsed_frames
                } else {
                    0
                },
            ),
            VisualPose::Death { elapsed_frames }
            | VisualPose::DeathByWarhead {
                elapsed_frames,
                warhead: None,
            } => {
                let layout = def
                    .inf_death
                    .ok_or_else(|| error(&def.image, "visual has no InfDeath layout"))?;
                (
                    layout,
                    elapsed_frames.min(layout.duration().saturating_sub(1)),
                )
            }
            VisualPose::DeathByWarhead {
                elapsed_frames,
                warhead,
            } => {
                let layout = def
                    .death_layout(warhead)
                    .ok_or_else(|| error(&def.image, "visual has no InfDeath layout"))?;
                (
                    layout,
                    elapsed_frames.min(layout.duration().saturating_sub(1)),
                )
            }
        };
        let raw_facing = facing.wrapping_add(layout.facing_offset);
        let direction = match def.kind {
            VisualKind::Vxl { .. } if layout.facings == 32 => {
                u32::from(voxel::facing_index(raw_facing))
            }
            VisualKind::Vxl { .. } => {
                ((u32::from(raw_facing) * u32::from(layout.facings) + 32_768) / 65_536)
                    % u32::from(layout.facings)
            }
            VisualKind::Shp => u32::from(raw_facing) * u32::from(layout.facings) / 65_536,
        };
        let heading = ((direction * 65_536 / u32::from(layout.facings)) & 65_535) as u16;
        let mut frame = match def.kind {
            VisualKind::Shp => {
                let frame = if matches!(pose, VisualPose::Action { .. }) {
                    def.infantry
                        .as_ref()
                        .and_then(|sequence| sequence.frame(layout, facing, elapsed))
                } else {
                    layout.frame(facing, elapsed)
                };
                frame.ok_or_else(|| error(&def.image, "frame index overflow"))?
            }
            VisualKind::Vxl { .. } => {
                layout.start
                    + ((elapsed / u64::from(layout.ticks_per_frame)) % u64::from(layout.frames))
                        as u32
            }
        };
        if def.body_half && matches!(def.kind, VisualKind::Shp) {
            frame = super::building::body_frame(frame, self.shps[&material.image].frames.len());
        }
        let firer_mode = def
            .voxel_pose
            .is_some_and(|settings| settings.firers_palette);
        let firer = if firer_mode {
            overrides.firer.and_then(|(template, house)| {
                let binding = self
                    .bindings
                    .material_by_template
                    .get(template as usize)?
                    .as_ref()?;
                if !config
                    .definition(template)
                    .is_some_and(|source| binding.matches(source))
                {
                    return None;
                }
                let palette = &self.materials[binding.id as usize].palette;
                Some((*self.palette_ids.get(palette)?, config.house_colors(house)?))
            })
        } else {
            None
        };
        let palette_id = firer.map_or_else(
            || {
                self.palette_ids
                    .get(&material.palette)
                    .copied()
                    .ok_or_else(|| error(&def.palette, "palette was not loaded"))
            },
            |(palette_id, _)| Ok(palette_id),
        )?;
        let colors = if let Some((_, colors)) = firer {
            Some(colors)
        } else {
            match def.remap {
                Remap::None => None,
                Remap::Viewer => self.observer.and_then(|house| config.house_colors(house)),
                Remap::House => entity
                    .and_then(|e| e.identity.display_house())
                    .map(|house| {
                        config.house_colors(house).ok_or_else(|| {
                            error(
                                &def.image,
                                format!("missing remap colors for House {house}"),
                            )
                        })
                    })
                    .transpose()?,
            }
        };
        let remap = colors.map(|colors| {
            let mut bytes = [0; 48];
            for (chunk, color) in bytes.as_chunks_mut::<3>().0.iter_mut().zip(colors) {
                chunk.copy_from_slice(&[color.r, color.g, color.b]);
            }
            bytes
        });
        let ground_gradient = entity
            .filter(|entity| entity.layer == engine_render_proto::Layer::Ground)
            .filter(|_| matches!(def.kind, VisualKind::Vxl { .. }))
            .and_then(|entity| {
                overrides.ground_gradient.or_else(|| {
                    ramp.and_then(|ramp| voxel::pose::ground_gradient(ramp, entity.x, entity.y))
                })
            });
        let body_rock = entity
            .filter(|entity| entity.layer == engine_render_proto::Layer::Ground)
            .filter(|_| matches!(def.kind, VisualKind::Vxl { .. }))
            .and(overrides.body_rock);
        let voxel_pose = def
            .voxel_pose
            .or_else(|| {
                (overrides.orientation.is_some()
                    || overrides.scale_percent.is_some()
                    || body_rock.is_some_and(|rock| rock != [0, 0])
                    || ground_gradient.is_some_and(|gradient| gradient != [0, 0]))
                .then(Default::default)
            })
            .map(|settings| {
                let (yaw, pitch, roll) = overrides.orientation.unwrap_or((
                    if def.voxel_pose.is_none() && overrides.scale_percent.is_none() {
                        heading
                    } else {
                        facing.wrapping_add(128) & 0xff00
                    },
                    0,
                    0,
                ));
                voxel::pose::VoxelPose {
                    yaw,
                    pitch: i32::from(pitch)
                        .saturating_add(i32::from(settings.pitch))
                        .clamp(-16384, 16384) as i16,
                    roll,
                    body_yaw: entity.map_or(yaw, |entity| entity.facing.wrapping_add(128) & 0xff00),
                    turret_offset: settings.turret_offset,
                    barrel_pivot: settings.barrel_pivot,
                    scale_pivot: settings.scale_pivot,
                    ground_gradient: ground_gradient.unwrap_or([0, 0]),
                    body_rock: body_rock.unwrap_or([0, 0]),
                    scale_percent: overrides.scale_percent.unwrap_or(settings.scale_percent),
                }
            });
        let key = FrameKey {
            depth_only: def.depth_only,
            writes_depth: def.writes_depth,
            material: material_id,
            frame,
            heading: if matches!(def.kind, VisualKind::Vxl { .. }) {
                u16::from(voxel::facing_index(
                    voxel_pose.map_or(heading, |pose| pose.yaw),
                )) * 2048
            } else {
                0
            },
            remap,
            voxel_pose,
            voxel_lighting: def.voxel_lighting,
            palette_id,
        };
        let airborne = entity.is_some_and(|e| e.layer == engine_render_proto::Layer::Air);
        let shadow = if airborne && def.shadow_image.is_some() {
            Some(self.resolve_shadow(def, material_id, frame, true, false)?)
        } else if def.shadow {
            Some(match def.kind {
                VisualKind::Shp => {
                    // A building's paired mask belongs on the ground. Drawing
                    // it in the painter pass would multiply mounted parts whose
                    // independent sort row precedes their host.
                    let ground_mask = entity.is_none()
                        || def.writes_depth
                        || matches!(
                            def.depth_mode,
                            ShpDepthMode::Building(_) | ShpDepthMode::Mounted(..)
                        );
                    let paired =
                        self.resolve_shadow(def, material_id, frame, false, ground_mask)?;
                    if entity.is_some()
                        && def.shadow_image.is_some()
                        && self
                            .blank
                            .as_ref()
                            .is_some_and(|blank| Arc::ptr_eq(blank, &paired))
                    {
                        self.resolve_shadow(def, material_id, frame, true, false)?
                    } else {
                        paired
                    }
                }
                VisualKind::Vxl { .. } => self.resolve_voxel_shadow(
                    def,
                    material_id,
                    key.heading,
                    ShadowProjection {
                        frame,
                        shadow_scale: match (entity, def.shadow_scale) {
                            (Some(e), Some(scale)) if airborne => {
                                let height = overrides.height_above_ground.unwrap_or_else(|| {
                                    (e.z.max(0) >> 24).min(i64::from(u32::MAX)) as u32
                                });
                                scale.permille(height)
                            }
                            _ => 1000,
                        },
                        ramp,
                        ground_gradient,
                        voxel_pose: key.voxel_pose,
                    },
                )?,
            })
        } else {
            None
        };
        let material = &self.materials[material_id as usize];
        if let Some(cached) = self.cache.get(&CacheKey::Frame(key.clone())) {
            return Ok(ResolvedVisual {
                frame_index: frame,
                frame: cached,
                opacity: entity.map_or(1.0, |entity| config.alpha(entity)),
                shadow,
            });
        }
        if matches!(def.kind, VisualKind::Shp)
            && self
                .shps
                .get(&material.image)
                .and_then(|shp| shp.frames.get(frame as usize))
                .is_some_and(empty_shp_frame)
        {
            let blank = self.blank.get_or_insert_with(|| {
                Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0; 4], vec![0.0]))
            });
            return Ok(ResolvedVisual {
                frame_index: frame,
                frame: Arc::clone(blank),
                opacity: 0.0,
                shadow,
            });
        }
        let palette_name = &self.palette_names[key.palette_id as usize];
        let palette = self
            .palettes
            .get(palette_name)
            .ok_or_else(|| error(&def.palette, "palette was not loaded"))?;
        let mut palette = material.palette_style.apply(palette);
        if let Some(colors) = colors {
            palette = palette.with_house_colors(colors);
        }
        let mut sprite = self
            .render(def, &key, &palette)?
            .with_sort_adjust(def.y_sort)
            .with_world_depth(def.depth_mode == ShpDepthMode::Vertical, key.writes_depth);
        if let Some([start, end]) = def.front_arc {
            let facing = voxel::facing_index(key.heading);
            let relative = facing.wrapping_sub(start) & 31;
            let span = end.wrapping_sub(start) & 31;
            sprite.facing_order = if relative < span { 1 } else { -1 };
        }
        sprite.independent_depth = entity.is_none();
        sprite.depth_only = key.depth_only;
        sprite.unlit = material.palette_style.unlit;
        if !sprite.valid() {
            return Err(error(
                &def.image,
                "decoded sprite has invalid dimensions or depth",
            ));
        }
        let rendered = Arc::new(sprite);
        self.cache
            .insert(CacheKey::Frame(key), Arc::clone(&rendered));
        Ok(ResolvedVisual {
            frame_index: frame,
            frame: rendered,
            opacity: entity.map_or(1.0, |entity| config.alpha(entity)),
            shadow,
        })
    }

    fn resolve_voxel_shadow(
        &mut self,
        def: &VisualDef,
        material: u32,
        heading: u16,
        projection: ShadowProjection,
    ) -> Result<Arc<SpriteFrame>, VisualError> {
        let ShadowProjection {
            frame,
            shadow_scale,
            ramp,
            ground_gradient,
            voxel_pose,
        } = projection;
        let material = &self.materials[material as usize];
        // Both sources are exact multiples of 1/8192. Distinct ramps that
        // project onto the same receiver can reuse the same shadow.
        let gradient = ground_gradient.unwrap_or_else(|| {
            let slope = voxel::ShadowSlope::from_ramp(ramp);
            [(slope.x * 8192.) as i16, (slope.y * 8192.) as i16]
        });
        let offset = std::array::from_fn(|i| def.shadow_offset[i] - def.anchor[i]);
        let key = CacheKey::VoxelShadow {
            frame,
            shape: material.shape_id,
            heading: if voxel_pose.is_some() { 0 } else { heading },
            section: def.shadow_index,
            shadow_scale,
            gradient,
            voxel_pose,
            offset,
        };
        if let Some(frame) = self.cache.get(&key) {
            return Ok(frame);
        }
        let vxl = self
            .vxls
            .get(&material.image)
            .ok_or_else(|| error(&def.image, "VXL was not loaded"))?;
        let hva = self
            .hvas
            .get(material.hva.as_deref().unwrap_or_default())
            .ok_or_else(|| error(&def.image, "HVA was not loaded"))?;
        let receiver = voxel::Receiver {
            index: def.shadow_index as usize,
            scale: f32::from(shadow_scale) / 1000.,
            slope: voxel::ShadowSlope {
                x: f32::from(gradient[0]) / 8192.,
                y: f32::from(gradient[1]) / 8192.,
            },
        };
        let plan = voxel::Plan::prepare(
            vxl.as_ref(),
            hva,
            frame,
            heading,
            voxel_pose,
            Some(receiver),
        )
        .map_err(|e| error(&def.image, e.to_string()))?;
        if plan.width * plan.height > self.limits.max_frame_pixels {
            return Err(error(&def.image, "shadow frame pixel budget exhausted"));
        }
        let image = voxel::VoxelImage {
            model: Arc::clone(vxl),
            offset: std::array::from_fn(|i| plan.origin[i] + offset[i]),
            plan,
            paint: None,
        };
        let frame = Arc::new(
            SpriteFrame::from_voxel(image)
                .map_err(|e| error(&def.image, e.to_string()))?
                .with_world_depth(false, false)
                .with_projected_shadow(),
        );
        self.cache.insert(key, Arc::clone(&frame));
        Ok(frame)
    }

    fn resolve_shadow(
        &mut self,
        def: &VisualDef,
        material: u32,
        frame: u32,
        independent: bool,
        terrain: bool,
    ) -> Result<Arc<SpriteFrame>, VisualError> {
        let key = if independent {
            CacheKey::IndependentShadow(
                material,
                def.shadow_image
                    .as_deref()
                    .unwrap_or_default()
                    .to_ascii_lowercase(),
                def.shadow_frame,
            )
        } else if terrain {
            CacheKey::TerrainShadow(material, frame)
        } else {
            CacheKey::Shadow(material, frame)
        };
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached);
        }
        let image = if independent {
            def.shadow_image
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase()
        } else {
            self.materials[material as usize].image.clone()
        };
        let shp = self
            .shps
            .get(&image)
            .ok_or_else(|| error(&def.image, "SHP was not loaded"))?;
        let half = shp.frames.len() / 2;
        if !independent && (!shp.frames.len().is_multiple_of(2) || frame as usize >= half) {
            return Err(error(&def.image, "invalid SHP shadow frame"));
        }
        let part = shp
            .frames
            .get(if independent {
                def.shadow_frame as usize
            } else {
                half + frame as usize
            })
            .ok_or_else(|| error(&def.image, "invalid SHP shadow frame"))?;
        if empty_shp_frame(part) || part.pixels.iter().all(|&pixel| pixel == 0) {
            let blank = self.blank.get_or_insert_with(|| {
                Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0; 4], vec![0.0]))
            });
            let blank = Arc::clone(blank);
            self.cache.insert(key, Arc::clone(&blank));
            return Ok(blank);
        }
        let rgba: Vec<u8> = part
            .pixels
            .iter()
            .flat_map(|&p| [0, 0, 0, if p == 0 { 0 } else { 255 }])
            .collect();
        let anchor = if independent {
            [i32::from(shp.width) / 2, i32::from(shp.height) / 2]
        } else {
            def.shp_anchor(shp)
        };
        let offset_y = i32::from(part.frame_y as i16) - anchor[1];
        let depth: Vec<f32> = part
            .pixels
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                if p == 0 {
                    f32::NEG_INFINITY
                } else {
                    offset_y as f32 + (i / usize::from(part.frame_width)) as f32 + 1.0
                }
            })
            .collect();
        let result = SpriteFrame::new(
            u32::from(part.frame_width),
            u32::from(part.frame_height),
            i32::from(part.frame_x as i16) - anchor[0],
            offset_y,
            rgba,
            depth,
        );
        let result = Arc::new(if terrain {
            result.with_terrain_darken()
        } else {
            result.with_darken()
        });
        self.cache.insert(key, Arc::clone(&result));
        Ok(result)
    }
}
