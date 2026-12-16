// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One lifetime for the decoded model and its occupied shadow columns.
use super::{DECODE_LIMITS, VoxelError};
use engine_assets::vxl_file::{VxlFile, VxlLimb};
use std::{borrow::Borrow, sync::OnceLock};

/// Cached assets own the file. One-shot previews can borrow a decoded file.
pub(crate) struct Model<T = VxlFile> {
    file: T,
    sections: Box<[OnceLock<Geometry>]>,
}

impl<T: Borrow<VxlFile>> Model<T> {
    pub(crate) fn new(file: T) -> Self {
        let count = file.borrow().limbs.len().min(DECODE_LIMITS.max_limbs);
        Self {
            file,
            sections: (0..count).map(|_| OnceLock::new()).collect(),
        }
    }

    pub(crate) fn file(&self) -> &VxlFile {
        self.file.borrow()
    }

    pub(crate) fn geometry(&self, index: usize) -> Result<&Geometry, VoxelError> {
        let limb = &self.file().limbs[index];
        let cache = &self.sections[index];
        if let Some(data) = cache.get() {
            return Ok(data);
        }
        let size = [limb.size_x, limb.size_y, limb.size_z];
        if limb
            .voxels
            .iter()
            .any(|v| v.x >= size[0] || v.y >= size[1] || v.z >= size[2])
        {
            return Err(VoxelError::InvalidGeometry);
        }
        Ok(cache.get_or_init(|| Geometry::new(limb, size)))
    }
}

/// Only a projection independent of Z can use the column set. Pitched HVA,
/// ground gradients and recoil always sample the actual occupied heights.
pub(crate) struct Geometry {
    pub step: [f32; 3],
    pub columns: Box<[[u8; 2]]>,
}

impl Geometry {
    fn new(limb: &VxlLimb, size: [u8; 3]) -> Self {
        let step =
            std::array::from_fn(|i| (limb.bounds[i + 3] - limb.bounds[i]) / f32::from(size[i]));
        let mut columns: Vec<_> = limb
            .voxels
            .iter()
            .filter(|v| v.color_index != 0)
            .map(|v| [v.x, v.y])
            .collect();
        // The decoder emits columns in order. Preview callers may supply a
        // different order, so don't depend on adjacent duplicate coordinates.
        columns.sort_unstable();
        columns.dedup();
        Self {
            step,
            columns: columns.into_boxed_slice(),
        }
    }
}
