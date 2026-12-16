// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate and project just the limb bounds on a cache miss. The same
//! plan drives GPU material generation and CPU sampling for hits and slopes.
use super::{
    DECODE_LIMITS, HEADING, MAX_PIXEL_WORK, MAX_SIDE, Model, Point, ShadowSlope, VoxelError,
    camera, facing_index, heading_point,
    pose::{PreparedPose, VoxelPose},
    raster::Footprint,
    section_name_matches, valid,
};
use engine_assets::{hva_file::HvaFile, vxl_file::VxlFile};
use std::borrow::Borrow;

#[derive(Clone, Copy)]
pub(crate) struct Receiver {
    pub index: usize,
    pub slope: ShadowSlope,
    pub airborne: bool,
}

impl Receiver {
    pub(crate) fn factor(self) -> f32 {
        if self.airborne { 0.5 } else { 1.0 }
    }
}

pub(crate) struct Part {
    pub index: usize,
    pub matrix: [f32; 12],
    pub step: [f32; 3],
    pub toward: [bool; 3],
    pub columns: bool,
    pub(super) footprint: Footprint,
}

pub(crate) struct Plan {
    pub origin: [i32; 2],
    pub width: usize,
    pub height: usize,
    pub pose: Option<PreparedPose>,
    pub scale: f32,
    pub heading: (f32, f32),
    pub facing: u16,
    pub receiver: Option<Receiver>,
    pub parts: Box<[Part]>,
    /// Large projections must be checked by the exact CPU work counter
    /// before admission. Do not defer a fallible render to picking.
    pub work: u64,
}

impl Plan {
    pub(crate) fn compound(&self) -> bool {
        self.parts.len() > 1
    }

    pub(crate) fn can_defer(&self) -> bool {
        self.work <= MAX_PIXEL_WORK as u64
    }

    pub(crate) fn prepare<T: Borrow<VxlFile>>(
        model: &Model<T>,
        hva: &HvaFile,
        frame: u32,
        facing: u16,
        pose: Option<VoxelPose>,
        receiver: Option<Receiver>,
    ) -> Result<Self, VoxelError> {
        let vxl = model.file();
        if pose.is_some_and(|value| value.scale_percent == 0 || value.scale_percent > 400) {
            return Err(VoxelError::InvalidGeometry);
        }
        let count = vxl.limbs.len();
        if count == 0
            || count > DECODE_LIMITS.max_limbs
            || vxl.limb_count as usize != count
            || hva.section_count as usize != count
            || hva.section_names.len() != count
        {
            return Err(VoxelError::SectionMismatch);
        }
        if frame >= hva.frame_count {
            return Err(VoxelError::InvalidFrame);
        }
        let end = usize::try_from(frame)
            .ok()
            .and_then(|frame| frame.checked_mul(count))
            .and_then(|start| start.checked_add(count))
            .ok_or(VoxelError::InvalidFrame)?;
        if end > hva.transforms.len() {
            return Err(VoxelError::InvalidFrame);
        }
        let scale = vxl.limbs[0].scale;
        if !valid(scale) || scale <= 0.0 {
            return Err(VoxelError::InvalidGeometry);
        }
        if let Some(r) = receiver {
            if r.index >= count {
                return Err(VoxelError::SectionMismatch);
            }
            if ![r.slope.x, r.slope.y].iter().all(|n| n.abs() <= 1.) {
                return Err(VoxelError::InvalidGeometry);
            }
        }
        let (cx, sy) = HEADING[usize::from(facing_index(facing))];
        let mut plan = Self {
            origin: [0; 2],
            width: 0,
            height: 0,
            scale,
            heading: (cx as f32 / 32768., sy as f32 / 32768.),
            facing,
            pose: pose.map(PreparedPose::new),
            receiver,
            parts: Box::default(),
            work: 0,
        };
        let mut parts = Vec::with_capacity(if receiver.is_some() { 1 } else { count });
        let expansion = receiver.map_or(1., |r| {
            r.factor() * (1. + r.slope.x * r.slope.x + r.slope.y * r.slope.y).sqrt()
        });
        let mut minimum = [f32::INFINITY; 2];
        let mut maximum = [f32::NEG_INFINITY; 2];
        let mut total_voxels = 0usize;
        for (index, limb) in vxl.limbs.iter().enumerate() {
            if receiver.is_some_and(|r| r.index != index) {
                continue;
            }
            if !section_name_matches(vxl, hva, index)
                || (0..index).any(|prior| limb.name.eq_ignore_ascii_case(&vxl.limbs[prior].name))
            {
                return Err(VoxelError::SectionMismatch);
            }
            let matrix = hva
                .get_transform(frame, index as u32)
                .ok_or(VoxelError::InvalidFrame)?;
            if !matrix.iter().copied().all(valid)
                || !limb.bounds.iter().copied().all(valid)
                || [limb.size_x, limb.size_y, limb.size_z].contains(&0)
                || (0..3).any(|i| limb.bounds[i] >= limb.bounds[i + 3])
            {
                return Err(VoxelError::InvalidGeometry);
            }
            total_voxels = total_voxels
                .checked_add(limb.voxels.len())
                .ok_or(VoxelError::VoxelBudget)?;
            if total_voxels > DECODE_LIMITS.max_voxels {
                return Err(VoxelError::VoxelBudget);
            }
            for corner in 0..8 {
                let p = std::array::from_fn(|i| {
                    limb.bounds[i + if corner & (1 << i) == 0 { 0 } else { 3 }]
                });
                let p = plan.project(p, matrix);
                if !valid(p.x) || !valid(p.y) || !valid(p.depth) {
                    return Err(VoxelError::InvalidGeometry);
                }
                minimum[0] = minimum[0].min(p.x);
                minimum[1] = minimum[1].min(p.y);
                maximum[0] = maximum[0].max(p.x);
                maximum[1] = maximum[1].max(p.y);
            }

            let geometry = model.geometry(index)?;
            let step = geometry.step;
            let base = [limb.bounds[0], limb.bounds[1], limb.bounds[2]];
            let depth = plan.project(base, matrix).depth;
            let toward = std::array::from_fn(|axis| {
                let mut point = base;
                point[axis] += step[axis];
                plan.project(point, matrix).depth >= depth
            });
            // Collapse only when the entire transform keeps height out of XY.
            let columns = receiver.is_some()
                && matrix[2] == 0.
                && matrix[6] == 0.
                && pose.is_none_or(|p| {
                    p.pitch == 0
                        && p.roll == 0
                        && p.ground_gradient == [0, 0]
                        && p.body_rock == [0, 0]
                });
            let footprint = Footprint::new(step, limb.bounds, matrix, scale, pose, expansion);
            let (samples, triangles) = if columns {
                (geometry.columns.len(), 2)
            } else {
                (limb.voxels.len(), 12)
            };
            let side = footprint.max_span();
            plan.work += samples as u64 * (1 + side * side * triangles);
            parts.push(Part {
                index,
                matrix: *matrix,
                step,
                toward,
                columns,
                footprint,
            });
        }
        let origin = [minimum[0].floor() as i32 - 1, minimum[1].floor() as i32 - 1];
        let width = (maximum[0].ceil() as i32 - origin[0] + 1) as usize;
        let height = (maximum[1].ceil() as i32 - origin[1] + 1) as usize;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(VoxelError::PixelBudget);
        }
        plan.origin = origin;
        plan.width = width;
        plan.height = height;
        plan.parts = parts.into_boxed_slice();
        Ok(plan)
    }

    #[inline(always)]
    pub(super) fn project(&self, p: [f32; 3], matrix: &[f32; 12]) -> Point {
        let [mut x, mut y, mut z] = if let Some(pose) = &self.pose {
            pose.model_point(p, matrix, self.scale)
        } else {
            heading_point(p, matrix, self.scale, self.heading)
        };
        if let Some(r) = self.receiver {
            x *= r.factor();
            y *= r.factor();
            z = x * r.slope.x + y * r.slope.y;
        }
        camera([x, y, z])
    }
}
