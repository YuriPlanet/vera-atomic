// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only projection of one sampled HVA section onto the ground.
use super::{
    Canvas, DECODE_LIMITS, HEADING, MAX_COORDINATE, MAX_PIXEL_WORK, MAX_SIDE, Point, VoxelError,
    VoxelFrame, facing_index, project, section_name_matches, valid,
};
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
    let count = vxl.limbs.len();
    if count == 0
        || count > DECODE_LIMITS.max_limbs
        || vxl.limb_count as usize != count
        || hva.section_count as usize != count
        || hva.section_names.len() != count
    {
        return Err(VoxelError::SectionMismatch);
    }
    let index = sample.index as usize;
    let limb = vxl.limbs.get(index).ok_or(VoxelError::SectionMismatch)?;
    if !section_name_matches(vxl, hva, index) {
        return Err(VoxelError::SectionMismatch);
    }
    let matrix = hva
        .get_transform(sample.frame, sample.index)
        .ok_or(VoxelError::InvalidFrame)?;
    let scale = vxl.limbs[0].scale;
    if !valid(scale)
        || scale <= 0.0
        || !matrix.iter().copied().all(valid)
        || !limb.bounds.iter().copied().all(valid)
        || !slope.x.is_finite()
        || !slope.y.is_finite()
        || slope.x.abs() > 1.0
        || slope.y.abs() > 1.0
        || [limb.size_x, limb.size_y, limb.size_z].contains(&0)
        || (0..3).any(|i| limb.bounds[i] >= limb.bounds[i + 3])
    {
        return Err(VoxelError::InvalidGeometry);
    }
    if limb.voxels.len() > DECODE_LIMITS.max_voxels {
        return Err(VoxelError::VoxelBudget);
    }
    let (cx, sy) = HEADING[usize::from(facing_index(facing))];
    let (cos, sin) = (cx as f32 / 32768.0, sy as f32 / 32768.0);
    let prepared = voxel_pose.map(super::pose::PreparedPose::new);
    let factor = if airborne { 0.5 } else { 1.0 };
    let pose = |x: f32, y: f32, z: f32| {
        let (x, y) = if let Some(prepared) = &prepared {
            let point = prepared.model_point([x, y, z], matrix, scale);
            (point[0] * factor, point[1] * factor)
        } else {
            let xx = matrix[0] * x + matrix[1] * y + matrix[2] * z + matrix[3] * scale;
            let yy = matrix[4] * x + matrix[5] * y + matrix[6] * z + matrix[7] * scale;
            (
                (cos * xx + sin * yy) * factor,
                (-sin * xx + cos * yy) * factor,
            )
        };
        let z = x * slope.x + y * slope.y;
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        project([x, y, z], &identity, 1.0, (1.0, 0.0))
    };
    let corners: [Point; 8] = std::array::from_fn(|i| {
        pose(
            limb.bounds[if i & 1 == 0 { 0 } else { 3 }],
            limb.bounds[if i & 2 == 0 { 1 } else { 4 }],
            limb.bounds[if i & 4 == 0 { 2 } else { 5 }],
        )
    });
    if corners
        .iter()
        .any(|p| !valid(p.x) || !valid(p.y) || p.depth.abs() > MAX_COORDINATE)
    {
        return Err(VoxelError::InvalidGeometry);
    }
    let min_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f32::INFINITY, f32::min)
        .floor() as i32
        - 1;
    let min_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min)
        .floor() as i32
        - 1;
    let max_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32
        + 1;
    let max_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32
        + 1;
    let (width, height) = ((max_x - min_x) as usize, (max_y - min_y) as usize);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(VoxelError::PixelBudget);
    }
    let mut canvas = Canvas {
        width,
        height,
        origin: [min_x, min_y],
        rgba: vec![0; width * height * 4],
        depth: vec![f32::NEG_INFINITY; width * height],
        tie: vec![0; width * height],
        current_rank: 0,
        work: MAX_PIXEL_WORK,
    };
    let dx = (limb.bounds[3] - limb.bounds[0]) / f32::from(limb.size_x);
    let dy = (limb.bounds[4] - limb.bounds[1]) / f32::from(limb.size_y);
    let dz = (limb.bounds[5] - limb.bounds[2]) / f32::from(limb.size_z);
    let mut occupied = vec![false; usize::from(limb.size_x) * usize::from(limb.size_y)];
    let flat_hva = matrix[2] == 0.0
        && matrix[6] == 0.0
        && voxel_pose.is_none_or(|pose| {
            pose.pitch == 0
                && pose.roll == 0
                && pose.ground_gradient == [0, 0]
                && pose.body_rock == [0, 0]
        });
    for voxel in &limb.voxels {
        if voxel.x >= limb.size_x || voxel.y >= limb.size_y || voxel.z >= limb.size_z {
            return Err(VoxelError::InvalidGeometry);
        }
        if voxel.color_index == 0 {
            continue;
        }
        if flat_hva {
            occupied[usize::from(voxel.y) * usize::from(limb.size_x) + usize::from(voxel.x)] = true;
        } else {
            let x = limb.bounds[0] + f32::from(voxel.x) * dx;
            let y = limb.bounds[1] + f32::from(voxel.y) * dy;
            let z = limb.bounds[2] + f32::from(voxel.z) * dz;
            let points: [Point; 8] = std::array::from_fn(|i| {
                pose(
                    x + if i & 1 == 0 { 0.0 } else { dx },
                    y + if i & 2 == 0 { 0.0 } else { dy },
                    z + if i & 4 == 0 { 0.0 } else { dz },
                )
            });
            for [a, b, c] in [
                [0, 1, 3],
                [0, 3, 2],
                [4, 6, 7],
                [4, 7, 5],
                [0, 4, 5],
                [0, 5, 1],
                [2, 3, 7],
                [2, 7, 6],
                [0, 2, 6],
                [0, 6, 4],
                [1, 5, 7],
                [1, 7, 3],
            ] {
                canvas.triangle([points[a], points[b], points[c]], [0, 0, 0, 255])?;
            }
            canvas.point(
                pose(x + dx * 0.5, y + dy * 0.5, z + dz * 0.5),
                [0, 0, 0, 255],
            )?;
        }
    }
    for (i, present) in occupied.into_iter().enumerate() {
        if !present {
            continue;
        }
        let x = limb.bounds[0] + (i % usize::from(limb.size_x)) as f32 * dx;
        let y = limb.bounds[1] + (i / usize::from(limb.size_x)) as f32 * dy;
        let [a, b, c, d]: [Point; 4] = [
            pose(x, y, limb.bounds[2]),
            pose(x + dx, y, limb.bounds[2]),
            pose(x, y + dy, limb.bounds[2]),
            pose(x + dx, y + dy, limb.bounds[2]),
        ];
        canvas.triangle([a, b, d], [0, 0, 0, 255])?;
        canvas.triangle([a, d, c], [0, 0, 0, 255])?;
        canvas.point(
            pose(x + dx * 0.5, y + dy * 0.5, limb.bounds[2]),
            [0, 0, 0, 255],
        )?;
    }
    // Projected masks share the TMP receiver. Point/triangle coverage can
    // disagree at subpixel edges, so derive Z from the final covered row.
    for (index, depth) in canvas.depth.iter_mut().enumerate() {
        if depth.is_finite() {
            let row = min_y + (index / width) as i32;
            *depth = row as f32 + 0.5 + 1.0;
        }
    }
    Ok(VoxelFrame {
        width: width as u32,
        height: height as u32,
        offset_x: min_x,
        offset_y: min_y,
        rgba: canvas.rgba,
        depth: canvas.depth,
    })
}
