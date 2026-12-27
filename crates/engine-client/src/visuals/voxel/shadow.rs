// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only projection of one sampled HVA section onto the ground.
use super::{Model, Plan, Receiver, VoxelError, VoxelFrame};
use engine_assets::{hva_file::HvaFile, vxl_file::VxlFile};

/// Projection-only response. The quantized scale, not a continuous altitude,
/// keys the cached silhouette shared by GPU rendering and CPU fallback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeightScale {
    pub base: f32,
    pub minimum: f32,
    pub reference: f32,
}

impl HeightScale {
    pub(crate) fn permille(self, leptons: u32) -> u16 {
        let ratio = leptons as f32 / self.reference;
        (self.base.powf(ratio).max(self.minimum) * 1000.)
            .round()
            .max(1.) as u16
    }
}

/// Ground height gradients in world X and Y, expressed in model units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShadowSlope {
    pub x: f32,
    pub y: f32,
}

impl ShadowSlope {
    /// Airborne receivers follow the tile ramp, ground uses the analytic sample.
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
/// For static previews, sample the first frame at the requested projection scale.
pub fn rasterize_shadow(
    vxl: &VxlFile,
    hva: &HvaFile,
    shadow_index: u32,
    facing: u16,
    slope: ShadowSlope,
    scale: f32,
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
        scale,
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
    scale: f32,
    voxel_pose: Option<super::pose::VoxelPose>,
) -> Result<VoxelFrame, VoxelError> {
    let model = Model::new(vxl);
    let receiver = Receiver {
        index: sample.index as usize,
        slope,
        scale,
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
