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
        match &def.kind {
            VisualKind::Shp => {
                let material = &self.materials[key.material as usize];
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
                let offset_x = i32::from(frame.frame_x as i16) - def.anchor[0];
                let offset_y = i32::from(frame.frame_y as i16) - def.anchor[1];
                let width = usize::from(frame.frame_width);
                let bottom = offset_y as f32 + f32::from(frame.frame_height) - 1.0;
                let building_depth = material.building_depth.zip(self.building_shape.as_ref());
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
                            let base = match def.depth_mode {
                                ShpDepthMode::Vertical => {
                                    crate::sprite::depth::vertical(y as f32, bottom)
                                }
                                ShpDepthMode::Flat => 0.0,
                                ShpDepthMode::Ground => y as f32 + 0.5,
                                ShpDepthMode::Building(_) => {
                                    building_depth.map_or(0.0, |(depth, shape)| {
                                        depth.at(shape, offset_x + (index % width) as i32, y)
                                    })
                                }
                            };
                            base + def.depth_bias as f32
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
                let material = &self.materials[key.material as usize];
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
                let image = voxel::rasterize_with_mode(
                    vxl,
                    hva,
                    palette,
                    key.frame,
                    key.heading,
                    vpl.map(|vpl| (vpl, key.voxel_lighting)),
                    key.voxel_pose,
                )
                .map_err(|e| error(&def.image, e.to_string()))?;
                let pixels = image.width as usize * image.height as usize;
                if pixels > self.limits.max_frame_pixels {
                    return Err(error(&def.image, "frame pixel budget exhausted"));
                }
                let offset_y = image.offset_y - def.anchor[1];
                let bottom = offset_y as f32 + image.height as f32 - 1.0;
                let width = image.width as usize;
                let depth = image
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(index, pixel)| {
                        if pixel[3] == 0 {
                            f32::NEG_INFINITY
                        } else {
                            let depth = match def.depth_mode {
                                ShpDepthMode::Flat => 0.0,
                                _ => crate::sprite::depth::vertical(
                                    (offset_y + (index / width) as i32) as f32,
                                    bottom,
                                ),
                            };
                            depth + def.depth_bias as f32
                        }
                    })
                    .collect();
                Ok(SpriteFrame::new(
                    image.width,
                    image.height,
                    image.offset_x - def.anchor[0],
                    offset_y,
                    image.rgba,
                    depth,
                ))
            }
        }
    }
}
