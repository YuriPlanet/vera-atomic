// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Decode authored SHP and VXL frames into presentation sprites.
use super::*;
use engine_assets::pal_file::Palette;

impl VisualAssets {
    pub(super) fn render(
        &self,
        def: &VisualDef,
        key: &FrameKey,
        palette: &Palette,
    ) -> Result<SpriteFrame, VisualError> {
        let material = &self.materials[key.material as usize];
        let building_depth = def
            .depth_mode
            .alignment()
            .zip(material.building_depth)
            .map(|(alignment, depth)| depth.shifted(alignment.point_move))
            .zip(self.building_shape.as_ref());
        match &def.kind {
            VisualKind::Shp => {
                let shp = self
                    .shps
                    .get(&material.image)
                    .ok_or_else(|| error(&def.image, "SHP was not loaded"))?;
                let frame = shp
                    .frames
                    .get(key.frame as usize)
                    .ok_or_else(|| error(&def.image, "frame is out of range"))?;
                let pixels = usize::from(frame.frame_width) * usize::from(frame.frame_height);
                if pixels > self.limits.max_frame_pixels {
                    return Err(error(&def.image, "frame pixel budget exhausted"));
                }
                let rgba = shp
                    .frame_to_rgba(key.frame as usize, palette)
                    .map_err(|e| error(&def.image, e.to_string()))?;
                let anchor = def.shp_anchor(shp);
                let offset_x = i32::from(frame.frame_x as i16) - anchor[0];
                let offset_y = i32::from(frame.frame_y as i16) - anchor[1];
                let width = usize::from(frame.frame_width);
                let bottom = offset_y as f32 + f32::from(frame.frame_height) - 1.0;
                let depth = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(index, pixel)| {
                        if pixel[3] == 0 {
                            f32::NEG_INFINITY
                        } else {
                            let y = offset_y + (index / width) as i32;
                            let surface = || {
                                building_depth.map_or(0.0, |(depth, shape)| {
                                    depth.at(shape, offset_x + (index % width) as i32, y)
                                })
                            };
                            let bias = def.depth_bias as f32;
                            match def.depth_mode {
                                ShpDepthMode::Vertical => {
                                    crate::sprite::depth::vertical(y as f32, bottom) + bias
                                }
                                ShpDepthMode::Upright => {
                                    crate::sprite::depth::mounted(y as f32, bottom) + bias
                                }
                                ShpDepthMode::Flat => bias,
                                ShpDepthMode::Ground => y as f32 + 0.5 + bias,
                                ShpDepthMode::Building(_) => surface() + bias,
                                ShpDepthMode::Mounted(_, host_bias) => {
                                    (crate::sprite::depth::mounted(y as f32, bottom) + bias)
                                        .max(surface() + host_bias as f32)
                                }
                            }
                        }
                    })
                    .collect();
                Ok(SpriteFrame::new(
                    u32::from(frame.frame_width),
                    u32::from(frame.frame_height),
                    offset_x,
                    offset_y,
                    rgba,
                    depth,
                ))
            }
            VisualKind::Vxl { hva } => {
                let vxl = self
                    .vxls
                    .get(&material.image)
                    .ok_or_else(|| error(&def.image, "VXL was not loaded"))?;
                let hva = self
                    .hvas
                    .get(material.hva.as_deref().unwrap_or_default())
                    .ok_or_else(|| error(hva, "HVA was not loaded"))?;
                let vpl = material
                    .vpl
                    .as_ref()
                    .map(|name| {
                        self.vpls
                            .get(name)
                            .ok_or_else(|| error(name, "VPL was not loaded"))
                    })
                    .transpose()?;
                let plan = voxel::Plan::prepare(
                    vxl.as_ref(),
                    hva,
                    key.frame,
                    key.heading,
                    key.voxel_pose,
                    None,
                )
                .map_err(|e| error(&def.image, e.to_string()))?;
                if plan.width * plan.height > self.limits.max_frame_pixels {
                    return Err(error(&def.image, "frame pixel budget exhausted"));
                }
                let image = voxel::VoxelImage {
                    model: Arc::clone(vxl),
                    offset: std::array::from_fn(|i| plan.origin[i] - def.anchor[i]),
                    plan,
                    paint: Some(Box::new(voxel::Paint {
                        palette: palette.clone(),
                        lighting: vpl.map(|v| (v.clone(), key.voxel_lighting)),
                        bias: def.depth_bias as f32,
                        mount: match def.depth_mode {
                            ShpDepthMode::Mounted(_, bias) => {
                                building_depth.map(|(profile, shape)| {
                                    crate::visuals::building_depth::Mount {
                                        profile,
                                        shape: shape.clone(),
                                        bias,
                                    }
                                })
                            }
                            _ => None,
                        },
                        gradient: match def.depth_mode {
                            ShpDepthMode::Mounted(..) => voxel::Gradient::Mounted,
                            ShpDepthMode::Flat => voxel::Gradient::Flat,
                            _ => voxel::Gradient::Vertical,
                        },
                    })),
                };
                SpriteFrame::from_voxel(image).map_err(|e| error(&def.image, e.to_string()))
            }
        }
    }
}
