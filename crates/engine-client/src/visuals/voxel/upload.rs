// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only device inputs. Keep file sections, VPL lookup and voxel order
//! on the asset side; the renderer only caches the packed words it needs.
use super::{Model, Paint, VoxelImage, plan::Part};
use engine_assets::vxl_file::VxlVoxel;
use std::sync::Arc;

pub(crate) enum Cells<'a> {
    Voxels(&'a [VxlVoxel]),
    Columns(&'a [[u8; 2]]),
}

impl Cells<'_> {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Voxels(v) => v.len(),
            Self::Columns(c) => c.len(),
        }
    }

    // Pack only on device cache misses, preserving the decoder's cell order.
    pub(crate) fn packed(&self) -> Vec<[u32; 2]> {
        match self {
            Self::Voxels(voxels) => voxels
                .iter()
                .map(|v| {
                    [
                        u32::from_be_bytes([v.x, v.y, v.z, v.color_index]),
                        u32::from(v.normal_index),
                    ]
                })
                .collect(),
            Self::Columns(columns) => columns
                .iter()
                .map(|&[x, y]| [u32::from_be_bytes([x, y, 0, 255]), 0])
                .collect(),
        }
    }
}

impl Model {
    pub(crate) fn shape(&self, part: &Part) -> [u32; 3] {
        let limb = &self.file().limbs[part.index];
        [limb.size_x, limb.size_y, limb.size_z].map(u32::from)
    }

    pub(crate) fn cells(&self, part: &Part) -> Option<Cells<'_>> {
        if part.columns {
            Some(Cells::Columns(&self.geometry(part.index).ok()?.columns))
        } else {
            Some(Cells::Voxels(&self.file().limbs[part.index].voxels))
        }
    }
}

impl VoxelImage {
    pub(crate) fn base(&self, part: &Part) -> [f32; 4] {
        let [x, y, z, ..] = self.model.file().limbs[part.index].bounds;
        [x, y, z, self.plan.scale]
    }

    pub(crate) fn light_tables(&self) -> Option<&Arc<[u8]>> {
        Some(self.paint.as_ref()?.lighting.as_ref()?.0.tables())
    }

    pub(crate) fn light_pages(&self, part: &Part) -> Option<[u8; 256]> {
        let (file, mode) = self.paint.as_ref()?.lighting.as_ref()?;
        let normals = self.model.file().limbs[part.index].normals_mode;
        let last = (file.section_count() - 1) as u8;
        Some(self.plan.pages(*mode, normals).map(|page| page.min(last)))
    }
}

impl Paint {
    pub(crate) fn palette_words(&self) -> [u32; 256] {
        std::array::from_fn(|i| {
            let c = self.palette.color(i as u8);
            u32::from_le_bytes([c.r, c.g, c.b, 255])
        })
    }
}
