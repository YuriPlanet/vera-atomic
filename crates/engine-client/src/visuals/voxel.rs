// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded CPU voxel rendering. Optional VPL shading uses native flat-facing
//! light pages; the cube rasterizer remains an approximation of retail.
mod lighting;
mod normals;
pub mod pose;
mod shadow;
use engine_assets::{
    hva_file::HvaFile,
    pal_file::Palette,
    vpl_file::VplFile,
    vxl_file::{VxlDecodeLimits, VxlFile},
};
pub use lighting::LightingMode;
pub use shadow::{ShadowSection, ShadowSlope, rasterize_shadow, rasterize_shadow_with_pose};
use std::{error::Error, fmt};

/// Apply these limits during parsing, before constructing a `VxlFile`.
pub const DECODE_LIMITS: VxlDecodeLimits = VxlDecodeLimits {
    max_limbs: 64,
    max_voxels: 65_536,
    max_columns: 262_144,
    max_spans: 262_144,
};
const MAX_SIDE: usize = 512;
const MAX_PIXEL_WORK: usize = 8_000_000;
const MAX_COORDINATE: f32 = 4096.0;

// A single section has an unambiguous index even when retail names differ.
// Multi-section assets retain their explicit name and order validation.
pub(crate) fn section_name_matches(vxl: &VxlFile, hva: &HvaFile, index: usize) -> bool {
    match (vxl.limbs.get(index), hva.section_names.get(index)) {
        (Some(limb), Some(section)) => {
            (vxl.limbs.len() == 1 && hva.section_names.len() == 1)
                || limb.name.eq_ignore_ascii_case(section)
        }
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoxelFrame {
    pub width: u32,
    pub height: u32,
    /// Top-left offset in pixels from the model origin at the unit's anchor.
    pub offset_x: i32,
    pub offset_y: i32,
    /// Straight-alpha RGBA8; source palette index zero is transparent.
    pub rgba: Vec<u8>,
    /// Local camera depth. Greater is nearer; transparent pixels are -infinity.
    pub depth: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VoxelError {
    SectionMismatch,
    InvalidFrame,
    InvalidGeometry,
    VoxelBudget,
    PixelBudget,
    InvalidLighting,
}
impl fmt::Display for VoxelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid voxel render: {self:?}")
    }
}
impl Error for VoxelError {}

// Quantized headings avoid platform-dependent trigonometry at cache misses.
const HEADING: [(i32, i32); 32] = [
    (32768, 0),
    (32138, 6393),
    (30274, 12540),
    (27246, 18205),
    (23170, 23170),
    (18205, 27246),
    (12540, 30274),
    (6393, 32138),
    (0, 32768),
    (-6393, 32138),
    (-12540, 30274),
    (-18205, 27246),
    (-23170, 23170),
    (-27246, 18205),
    (-30274, 12540),
    (-32138, 6393),
    (-32768, 0),
    (-32138, -6393),
    (-30274, -12540),
    (-27246, -18205),
    (-23170, -23170),
    (-18205, -27246),
    (-12540, -30274),
    (-6393, -32138),
    (0, -32768),
    (6393, -32138),
    (12540, -30274),
    (18205, -27246),
    (23170, -23170),
    (27246, -18205),
    (30274, -12540),
    (32138, -6393),
];

/// Round a full-turn simulation heading to one of 32 stable render directions.
pub fn facing_index(facing: u16) -> u8 {
    (((u32::from(facing) + 1024) / 2048) & 31) as u8
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    depth: f32,
}

fn project(p: [f32; 3], matrix: &[f32; 12], scale: f32, heading: (f32, f32)) -> Point {
    let x = matrix[0] * p[0] + matrix[1] * p[1] + matrix[2] * p[2] + matrix[3] * scale;
    let y = matrix[4] * p[0] + matrix[5] * p[1] + matrix[6] * p[2] + matrix[7] * scale;
    let z = matrix[8] * p[0] + matrix[9] * p[1] + matrix[10] * p[2] + matrix[11] * scale;
    // Atomic facing zero points along map +X. Retail's body direction uses
    // a different zero, so convert by +90° before its +90°-facing rotation.
    // The camera uses the retail 60° pitch / 45° yaw basis; screen Y negates
    // camera Y.
    // Its rounded basis matches the numeric camera used by Vera's VXL path.
    let (cos, sin) = heading;
    let (x, y) = (cos * x + sin * y, -sin * x + cos * y);
    Point {
        x: f32::from_bits(0x3f35_4bfb) * x + f32::from_bits(0x3f34_bdcf) * y,
        y: -(f32::from_bits(0xbeb4_d24b) * x
            + f32::from_bits(0x3eb5_6087) * y
            + f32::from_bits(0x3f5d_ab76) * z),
        depth: f32::from_bits(0x3f1c_80e9) * x
            + f32::from_bits(0xbf1c_fc05) * y
            + f32::from_bits(0x3f00_0e82) * z,
    }
}

fn valid(value: f32) -> bool {
    value.is_finite() && value.abs() <= MAX_COORDINATE
}

/// Rasterize section cubes in a fixed isometric camera. HVA section names and
/// order must match the VXL. Uses unlit palette indices.
pub fn rasterize(
    vxl: &VxlFile,
    hva: &HvaFile,
    palette: &Palette,
    frame: u32,
    facing: u16,
) -> Result<VoxelFrame, VoxelError> {
    rasterize_with_lighting(vxl, hva, palette, frame, facing, None)
}

/// Apply optional VPL indices before the caller's palette/House remap.
/// Light pages match ordinary flat native bodies; rasterization is approximate.
pub fn rasterize_with_lighting(
    vxl: &VxlFile,
    hva: &HvaFile,
    palette: &Palette,
    frame: u32,
    facing: u16,
    vpl: Option<&VplFile>,
) -> Result<VoxelFrame, VoxelError> {
    rasterize_with_pose(vxl, hva, palette, frame, facing, vpl, None)
}

/// Apply a client-only orientation and pivot chain to HVA-transformed voxels.
pub fn rasterize_with_pose(
    vxl: &VxlFile,
    hva: &HvaFile,
    palette: &Palette,
    frame: u32,
    facing: u16,
    vpl: Option<&VplFile>,
    pose: Option<pose::VoxelPose>,
) -> Result<VoxelFrame, VoxelError> {
    rasterize_with_mode(
        vxl,
        hva,
        palette,
        frame,
        facing,
        vpl.map(|vpl| (vpl, LightingMode::Flat)),
        pose,
    )
}

/// Render an explicitly selected client lighting mode.
pub fn rasterize_with_mode(
    vxl: &VxlFile,
    hva: &HvaFile,
    palette: &Palette,
    frame: u32,
    facing: u16,
    lighting: Option<(&VplFile, LightingMode)>,
    pose: Option<pose::VoxelPose>,
) -> Result<VoxelFrame, VoxelError> {
    let (vpl, mode) = lighting.map_or((None, LightingMode::Flat), |(vpl, mode)| (Some(vpl), mode));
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
    if vpl.is_some_and(|file| file.section_count() == 0) {
        return Err(VoxelError::InvalidLighting);
    }
    let (cx, sy) = HEADING[usize::from(facing_index(facing))];
    let heading = (cx as f32 / 32768.0, sy as f32 / 32768.0);
    let prepared_pose = pose.map(pose::PreparedPose::new);
    let pages = vpl.map(|_| {
        let first = lighting::pages(
            mode,
            vxl.limbs[0].normals_mode,
            facing,
            prepared_pose.as_ref(),
        );
        let other = (mode != LightingMode::Flat
            && vxl
                .limbs
                .iter()
                .any(|limb| (limb.normals_mode == 2) != (vxl.limbs[0].normals_mode == 2)))
        .then(|| {
            lighting::pages(
                mode,
                if vxl.limbs[0].normals_mode == 2 { 4 } else { 2 },
                facing,
                prepared_pose.as_ref(),
            )
        });
        (first, other)
    });
    let project_model = |point, matrix: &[f32; 12]| {
        if let Some(pose) = &prepared_pose {
            let transformed = pose.model_point(point, matrix, scale);
            const IDENTITY: [f32; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
            project(transformed, &IDENTITY, 1.0, (1.0, 0.0))
        } else {
            project(point, matrix, scale, heading)
        }
    };
    let mut minimum = [f32::INFINITY; 2];
    let mut maximum = [f32::NEG_INFINITY; 2];
    let mut total_voxels = 0usize;
    for (index, limb) in vxl.limbs.iter().enumerate() {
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
            let p = project_model(p, matrix);
            if !valid(p.x) || !valid(p.y) || !valid(p.depth) {
                return Err(VoxelError::InvalidGeometry);
            }
            minimum[0] = minimum[0].min(p.x);
            minimum[1] = minimum[1].min(p.y);
            maximum[0] = maximum[0].max(p.x);
            maximum[1] = maximum[1].max(p.y);
        }
    }
    let origin = [minimum[0].floor() as i32 - 1, minimum[1].floor() as i32 - 1];
    let width = (maximum[0].ceil() as i32 - origin[0] + 1) as usize;
    let height = (maximum[1].ceil() as i32 - origin[1] + 1) as usize;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(VoxelError::PixelBudget);
    }
    let pixels = width * height;
    let mut canvas = Canvas {
        width,
        height,
        origin,
        rgba: vec![0; pixels * 4],
        depth: vec![f32::NEG_INFINITY; pixels],
        tie: vec![0; pixels],
        current_rank: 0,
        work: MAX_PIXEL_WORK,
    };
    const TRIANGLES: [[usize; 3]; 12] = [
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
    ];
    for (index, limb) in vxl.limbs.iter().enumerate() {
        let matrix = hva
            .get_transform(frame, index as u32)
            .ok_or(VoxelError::InvalidFrame)?;
        let dims = [limb.size_x, limb.size_y, limb.size_z];
        let step = std::array::from_fn::<_, 3, _>(|i| {
            (limb.bounds[i + 3] - limb.bounds[i]) / f32::from(dims[i])
        });
        let base = project_model([limb.bounds[0], limb.bounds[1], limb.bounds[2]], matrix);
        let toward: [bool; 3] = std::array::from_fn(|axis| {
            let mut point = [limb.bounds[0], limb.bounds[1], limb.bounds[2]];
            point[axis] += step[axis];
            project_model(point, matrix).depth >= base.depth
        });
        for voxel in &limb.voxels {
            let coords = [voxel.x, voxel.y, voxel.z];
            if (0..3).any(|i| coords[i] >= dims[i]) {
                return Err(VoxelError::InvalidGeometry);
            }
            if vpl.is_none() && voxel.color_index == 0 {
                continue;
            }
            // Equal-depth surfaces choose a stable camera-facing side, independent
            // of VXL span order. Exact overlapping points use color/normal as a
            // deterministic final tie, while all non-equal depths remain unchanged.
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
            let index = if let Some(vpl) = vpl {
                let (first, other) = pages.as_ref().expect("VPL pages were prepared");
                let table = if mode != LightingMode::Flat
                    && (limb.normals_mode == 2) != (vxl.limbs[0].normals_mode == 2)
                {
                    other.as_ref().unwrap_or(first)
                } else {
                    first
                };
                let page = usize::from(table[usize::from(voxel.normal_index)]);
                vpl.lookup(page.min(vpl.section_count() - 1), voxel.color_index)
                    .ok_or(VoxelError::InvalidLighting)?
            } else {
                voxel.color_index
            };
            let color = palette.color(index);
            let corners: [Point; 8] = std::array::from_fn(|corner| {
                let p = std::array::from_fn(|i| {
                    limb.bounds[i]
                        + (f32::from(coords[i]) + if corner & (1 << i) == 0 { 0.0 } else { 1.0 })
                            * step[i]
                });
                project_model(p, matrix)
            });
            let rgba = if index == 0 {
                [0, 0, 0, 0]
            } else {
                [color.r, color.g, color.b, 255]
            };
            for triangle in TRIANGLES {
                canvas.triangle(
                    [
                        corners[triangle[0]],
                        corners[triangle[1]],
                        corners[triangle[2]],
                    ],
                    rgba,
                )?;
            }
            // Very small projected cubes may cover no pixel center.
            let center =
                std::array::from_fn(|i| limb.bounds[i] + (f32::from(coords[i]) + 0.5) * step[i]);
            canvas.point(project_model(center, matrix), rgba)?;
        }
    }
    // A zero index clears any farther voxel in the local visibility map, then
    // remains a transparent hole for terrain and other scene sprites.
    for (pixel, depth) in canvas.rgba.as_chunks::<4>().0.iter().zip(&mut canvas.depth) {
        if pixel[3] == 0 {
            *depth = f32::NEG_INFINITY;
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

struct Canvas {
    width: usize,
    height: usize,
    origin: [i32; 2],
    rgba: Vec<u8>,
    depth: Vec<f32>,
    tie: Vec<u64>,
    current_rank: u64,
    work: usize,
}
impl Canvas {
    fn spend(&mut self, amount: usize) -> Result<(), VoxelError> {
        self.work = self
            .work
            .checked_sub(amount)
            .ok_or(VoxelError::PixelBudget)?;
        Ok(())
    }
    fn write(&mut self, x: usize, y: usize, depth: f32, color: [u8; 4]) {
        let index = y * self.width + x;
        if depth > self.depth[index]
            || (depth == self.depth[index] && self.current_rank > self.tie[index])
        {
            self.depth[index] = depth;
            self.tie[index] = self.current_rank;
            self.rgba[index * 4..index * 4 + 4].copy_from_slice(&color);
        }
    }
    fn point(&mut self, p: Point, color: [u8; 4]) -> Result<(), VoxelError> {
        self.spend(1)?;
        let x = p.x.floor() as i32 - self.origin[0];
        let y = p.y.floor() as i32 - self.origin[1];
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            self.write(x as usize, y as usize, p.depth, color);
        }
        Ok(())
    }
    fn triangle(&mut self, vertices: [Point; 3], color: [u8; 4]) -> Result<(), VoxelError> {
        let [a, b, c] = vertices;
        let edge =
            |p: Point, q: Point, x: f32, y: f32| (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x);
        let area = edge(a, b, c.x, c.y);
        if area.abs() < 1e-6 {
            return Ok(());
        }
        let min_x = ((a.x.min(b.x).min(c.x).floor() as i32 - self.origin[0]).max(0) as usize)
            .min(self.width);
        let min_y = ((a.y.min(b.y).min(c.y).floor() as i32 - self.origin[1]).max(0) as usize)
            .min(self.height);
        let max_x = ((a.x.max(b.x).max(c.x).ceil() as i32 - self.origin[0]).max(0) as usize)
            .min(self.width);
        let max_y = ((a.y.max(b.y).max(c.y).ceil() as i32 - self.origin[1]).max(0) as usize)
            .min(self.height);
        self.spend((max_x - min_x) * (max_y - min_y))?;
        for y in min_y..max_y {
            for x in min_x..max_x {
                let px = self.origin[0] as f32 + x as f32 + 0.5;
                let py = self.origin[1] as f32 + y as f32 + 0.5;
                let (wa, wb, wc) = (edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py));
                if (area > 0.0 && wa >= 0.0 && wb >= 0.0 && wc >= 0.0)
                    || (area < 0.0 && wa <= 0.0 && wb <= 0.0 && wc <= 0.0)
                {
                    self.write(
                        x,
                        y,
                        (wa * a.depth + wb * b.depth + wc * c.depth) / area,
                        color,
                    );
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
