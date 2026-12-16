// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Texture recipe for one exact pose. Nothing here owns a device or a
//! simulation reference. Only pixels requested by CPU consumers are memoized.
use super::{LightingMode, Model, Plan, VoxelError, VoxelFrame};
use engine_assets::{pal_file::Palette, vpl_file::VplFile};
use std::sync::Arc;

pub(crate) struct Paint {
    pub palette: Palette,
    pub lighting: Option<(VplFile, LightingMode)>,
    pub bias: f32,
    pub flat: bool,
}

pub(crate) struct VoxelImage {
    pub model: Arc<Model>,
    pub plan: Plan,
    pub offset: [i32; 2],
    pub paint: Option<Box<Paint>>,
}

impl VoxelImage {
    /// World Z is a scanline property. The local camera Z only resolves
    /// which voxel wins *within* the image.
    pub(crate) fn row_depth(&self, row: usize) -> f32 {
        match self.paint.as_deref() {
            None => (self.plan.origin[1] + row as i32) as f32 + 1.5,
            Some(p) if p.flat => p.bias,
            Some(p) => {
                let bottom = self.offset[1] as f32 + self.plan.height as f32 - 1.;
                crate::sprite::depth::vertical((self.offset[1] + row as i32) as f32, bottom)
                    + p.bias
            }
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        size_of_val(&*self.plan.parts) + self.paint.as_ref().map_or(0, |_| size_of::<Paint>())
    }

    pub(crate) fn rasterize(&self) -> Result<VoxelFrame, VoxelError> {
        let paint = self.paint.as_ref().map(|p| {
            let lighting = p.lighting.as_ref().map(|(vpl, mode)| (vpl, *mode));
            (&p.palette, lighting)
        });
        let mut frame = self.plan.rasterize(self.model.as_ref(), paint)?;
        if self.paint.is_some() {
            for (row, values) in frame.depth.chunks_exact_mut(self.plan.width).enumerate() {
                let depth = self.row_depth(row);
                for value in values.iter_mut().filter(|z| z.is_finite()) {
                    *value = depth;
                }
            }
        }
        Ok(frame)
    }
}
