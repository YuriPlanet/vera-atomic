// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only projection of one sampled HVA section onto the ground.
use super::{Model, Plan, Receiver, VoxelError, VoxelFrame};
use engine_assets::{hva_file::HvaFile, vxl_file::VxlFile};

/// Ground height gradients in world X and Y, expressed in model units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShadowSlope {
    pub x: f32,
    pub y: f32,
}

impl ShadowSlope {
    /// Legacy airborne shadow plane; ground uses the shared analytic sample.
    pub fn from_ramp(ramp: Option<u8>) -> Self {
        const CORNERS: [[i8; 4]; 19] = [
            [0, 0, 0, 0],
            [0, 1, 1, 0],
            [0, 0, 1, 1],
            [1, 0, 0, 1],
            [1, 1, 0, 0],
            [0, 0, 1, 0],
            [0, 0, 0, 1],
            [1, 0, 0, 0],
            [0, 1, 0, 0],
            [0, 1, 1, 1],
            [1, 0, 1, 1],
            [1, 1, 0, 1],
            [1, 1, 1, 0],
            [0, 1, 2, 1],
            [1, 0, 1, 2],
            [2, 1, 0, 1],
            [1, 2, 1, 0],
            [0, 1, 0, 1],
            [1, 0, 1, 0],
        ];
        let Some([nw, ne, se, sw]) = ramp
            .and_then(|value| CORNERS.get(usize::from(value)))
            .copied()
        else {
            return Self::default();
        };
        Self {
            x: f32::from(ne + se - nw - sw) * (13.0 / 64.0),
            y: -f32::from(sw + se - nw - ne) * (13.0 / 64.0),
        }
    }
}

#[derive(Clone, Copy)]
pub struct ShadowSection {
    pub frame: u32,
    pub index: u32,
}

/// Rasterize the transformed occupied voxels of one section as a darken mask.
/// For static previews, sample the first frame. Airborne masks use half model scale.
pub fn rasterize_shadow(
    vxl: &VxlFile,
    hva: &HvaFile,
    shadow_index: u32,
    facing: u16,
    slope: ShadowSlope,
    airborne: bool,
) -> Result<VoxelFrame, VoxelError> {
    rasterize_shadow_with_pose(
        vxl,
        hva,
        ShadowSection {
            index: shadow_index,
            frame: 0,
        },
        facing,
        slope,
        airborne,
        None,
    )
}

/// Project a posed ground attachment with its pivot and body-relative offset.
pub fn rasterize_shadow_with_pose(
    vxl: &VxlFile,
    hva: &HvaFile,
    sample: ShadowSection,
    facing: u16,
    slope: ShadowSlope,
    airborne: bool,
    voxel_pose: Option<super::pose::VoxelPose>,
) -> Result<VoxelFrame, VoxelError> {
    let model = Model::new(vxl);
    let receiver = Receiver {
        index: sample.index as usize,
        slope,
        airborne,
    };
    let plan = Plan::prepare(
        &model,
        hva,
        sample.frame,
        facing,
        voxel_pose,
        Some(receiver),
    )?;
    plan.rasterize(&model, None)
}
