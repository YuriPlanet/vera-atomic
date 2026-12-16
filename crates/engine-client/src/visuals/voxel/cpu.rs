// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exact CPU samples for picking, terrain support and device-less callers.
use super::{
    Canvas, LightingMode, MAX_PIXEL_WORK, Model, Plan, Point, VoxelError, VoxelFrame, lighting,
    plan::Part,
};
use engine_assets::{pal_file::Palette, vpl_file::VplFile, vxl_file::VxlFile};
use std::borrow::Borrow;

pub(super) type Paint<'a> = (&'a Palette, Option<(&'a VplFile, LightingMode)>);

impl Plan {
    pub(crate) fn pages(&self, mode: LightingMode, normals: u8) -> [u8; 256] {
        lighting::pages(mode, normals, self.facing, self.pose.as_ref())
    }

    pub(super) fn rasterize<T: Borrow<VxlFile>>(
        &self,
        model: &Model<T>,
        paint: Option<Paint<'_>>,
    ) -> Result<VoxelFrame, VoxelError> {
        let (width, height, origin) = (self.width, self.height, self.origin);
        let pixels = width * height;
        let mut canvas = Canvas {
            width,
            height,
            origin,
            rgba: vec![0; pixels * 4],
            depth: vec![f32::NEG_INFINITY; pixels],
            tie: if paint.is_some() {
                vec![0; pixels]
            } else {
                Vec::new()
            },
            current_rank: 0,
            compound: self.compound(),
            work: MAX_PIXEL_WORK,
        };
        if let Some((palette, lighting)) = paint {
            if lighting.is_some_and(|(file, _)| file.section_count() == 0) {
                return Err(VoxelError::InvalidLighting);
            }
            for part in &self.parts {
                self.body(&mut canvas, part, model.file(), palette, lighting)?;
            }
            // A VPL lookup may erase a farther voxel. Clear its depth too.
            for (pixel, depth) in canvas.rgba.as_chunks::<4>().0.iter().zip(&mut canvas.depth) {
                if pixel[3] == 0 {
                    *depth = f32::NEG_INFINITY;
                }
            }
        } else {
            self.shadow(&mut canvas, &self.parts[0], model)?;
            // A mask lies on its receiver, regardless of the winning triangle.
            for (i, depth) in canvas.depth.iter_mut().enumerate() {
                if canvas.rgba[i * 4 + 3] != 0 {
                    *depth = (origin[1] + (i / width) as i32) as f32 + 1.5;
                }
            }
        }
        Ok(VoxelFrame {
            width: width as u32,
            height: height as u32,
            offset_x: origin[0],
            offset_y: origin[1],
            rgba: canvas.rgba,
            depth: canvas.depth,
        })
    }

    fn body(
        &self,
        canvas: &mut Canvas,
        part: &Part,
        vxl: &VxlFile,
        palette: &Palette,
        lighting: Option<(&VplFile, LightingMode)>,
    ) -> Result<(), VoxelError> {
        let index = part.index;
        let limb = &vxl.limbs[index];
        let pages = lighting.map(|(vpl, mode)| (vpl, self.pages(mode, limb.normals_mode)));
        let step = part.step;
        let toward = part.toward;
        // Seed exact centre hits (including sub-pixel voxels). Ignore a cube
        // only when its entire footprint already has strictly nearer depth.
        let mut samples = Vec::with_capacity(limb.voxels.len());
        for voxel in &limb.voxels {
            let coords = [voxel.x, voxel.y, voxel.z];
            if pages.is_none() && voxel.color_index == 0 {
                continue;
            }
            // Equal-depth surfaces choose a stable camera-facing side, independent
            // of VXL span order. Exact overlapping points use color/normal as a
            // deterministic final tie.
            let side = std::array::from_fn::<_, 3, _>(|axis| {
                if toward[axis] {
                    coords[axis]
                } else {
                    u8::MAX - coords[axis]
                }
            });
            canvas.current_rank = ((255 - index as u64) << 40)
                | (u64::from(side[0]) << 32)
                | (u64::from(side[1]) << 24)
                | (u64::from(side[2]) << 16)
                | (u64::from(voxel.color_index) << 8)
                | u64::from(voxel.normal_index);
            let index = if let Some((vpl, table)) = &pages {
                let page = usize::from(table[usize::from(voxel.normal_index)]);
                vpl.lookup(page.min(vpl.section_count() - 1), voxel.color_index)
                    .ok_or(VoxelError::InvalidLighting)?
            } else {
                voxel.color_index
            };
            let color = palette.color(index);
            let rgba = if index == 0 {
                [0, 0, 0, 0]
            } else {
                [color.r, color.g, color.b, 255]
            };
            let center =
                std::array::from_fn(|i| limb.bounds[i] + (f32::from(coords[i]) + 0.5) * step[i]);
            let p = self.project(center, &part.matrix);
            canvas.point(p, rgba)?;
            samples.push((coords, p, rgba, canvas.current_rank));
        }
        for (coords, p, color, rank) in samples {
            if !canvas.visible::<false>(p, part.footprint) {
                continue;
            }
            canvas.current_rank = rank;
            let corners: [Point; 8] = std::array::from_fn(|corner| {
                let p = std::array::from_fn(|i| {
                    limb.bounds[i]
                        + (f32::from(coords[i]) + if corner & (1 << i) == 0 { 0.0 } else { 1.0 })
                            * step[i]
                });
                self.project(p, &part.matrix)
            });
            canvas.cube(&corners, color)?;
        }
        Ok(())
    }

    fn shadow<T: Borrow<VxlFile>>(
        &self,
        canvas: &mut Canvas,
        part: &Part,
        model: &Model<T>,
    ) -> Result<(), VoxelError> {
        let geometry = model.geometry(part.index)?;
        let limb = &model.file().limbs[part.index];
        let [dx, dy, dz] = geometry.step;
        let pose = |x, y, z| self.project([x, y, z], &part.matrix);
        if part.columns {
            for &[ix, iy] in &geometry.columns {
                let x = limb.bounds[0] + f32::from(ix) * dx;
                let y = limb.bounds[1] + f32::from(iy) * dy;
                let z = limb.bounds[2];
                canvas.mask_point(pose(x + dx * 0.5, y + dy * 0.5, z))?;
                canvas.shadow_cell(&[
                    pose(x, y, z),
                    pose(x + dx, y, z),
                    pose(x, y + dy, z),
                    pose(x + dx, y + dy, z),
                ])?;
            }
        } else {
            let mut samples = Vec::with_capacity(limb.voxels.len());
            for voxel in &limb.voxels {
                if voxel.color_index == 0 {
                    continue;
                }
                let x = limb.bounds[0] + f32::from(voxel.x) * dx;
                let y = limb.bounds[1] + f32::from(voxel.y) * dy;
                let z = limb.bounds[2] + f32::from(voxel.z) * dz;
                let p = pose(x + dx * 0.5, y + dy * 0.5, z + dz * 0.5);
                canvas.mask_point(p)?;
                samples.push(([x, y, z], p));
            }
            for ([x, y, z], p) in samples {
                if !canvas.visible::<true>(p, part.footprint) {
                    continue;
                }
                let points: [Point; 8] = std::array::from_fn(|i| {
                    pose(
                        x + if i & 1 == 0 { 0.0 } else { dx },
                        y + if i & 2 == 0 { 0.0 } else { dy },
                        z + if i & 4 == 0 { 0.0 } else { dz },
                    )
                });

                canvas.shadow_cell(&points)?;
            }
        }

        Ok(())
    }
}

impl Canvas {
    fn mask_point(&mut self, p: Point) -> Result<(), VoxelError> {
        self.spend(1)?;
        let x = (p.x.floor() as i32 - self.origin[0]) as usize;
        let y = (p.y.floor() as i32 - self.origin[1]) as usize;
        if x < self.width && y < self.height {
            self.rgba[(y * self.width + x) * 4 + 3] = 255;
        }
        Ok(())
    }
}
