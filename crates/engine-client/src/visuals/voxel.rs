// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded VXL projection shared by GPU materials and on-demand CPU pixels.
mod cpu;
#[cfg(all(test, feature = "window"))]
pub(crate) mod fixtures;
mod geometry;
mod image;
mod lighting;
mod normals;
pub(crate) mod plan;
pub mod pose;
mod raster;
mod shadow;
#[cfg(feature = "window")]
mod upload;
use engine_assets::{
    hva_file::HvaFile,
    pal_file::Palette,
    vpl_file::VplFile,
    vxl_file::{VxlDecodeLimits, VxlFile},
};
pub(crate) use geometry::Model;
pub(crate) use image::{Gradient, Paint, VoxelImage};
pub use lighting::LightingMode;
pub(crate) use plan::{Plan, Receiver};
pub(crate) use shadow::HeightScale;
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

#[inline(always)]
fn apply_hva(p: [f32; 3], matrix: &[f32; 12], scale: f32) -> [f32; 3] {
    std::array::from_fn(|i| {
        let row = i * 4;
        matrix[row] * p[0]
            + matrix[row + 1] * p[1]
            + matrix[row + 2] * p[2]
            + matrix[row + 3] * scale
    })
}

#[inline(always)]
fn heading_point(p: [f32; 3], matrix: &[f32; 12], scale: f32, heading: (f32, f32)) -> [f32; 3] {
    let [x, y, z] = apply_hva(p, matrix, scale);
    // Atomic facing zero points along map +X.
    let (cos, sin) = heading;
    [cos * x + sin * y, -sin * x + cos * y, z]
}

#[inline(always)]
fn camera([x, y, z]: [f32; 3]) -> Point {
    // Rounded retail 60° pitch / 45° yaw camera. Screen Y negates camera Y.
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
    let model = Model::new(vxl);
    let plan = Plan::prepare(&model, hva, frame, facing, pose, None)?;
    plan.rasterize(&model, Some((palette, lighting)))
}

// Multiple HVA sections can land exactly on the same plane. Bin their
// internal comparisons to absorb interpolation roundoff on different GPUs.
// A single grid keeps its full depth precision. Never bin the world Z test.
pub(crate) const DEPTH_STEPS: f32 = 4096.0;

struct Canvas {
    width: usize,
    height: usize,
    origin: [i32; 2],
    rgba: Vec<u8>,
    depth: Vec<f32>,
    tie: Vec<u64>,
    current_rank: u64,
    compound: bool,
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
        let old = self.depth[index];
        let rank = self.tie[index];
        let (a, b) = if self.compound
            && (depth - old).abs() <= 1. / DEPTH_STEPS
            && self.current_rank != rank
        {
            (
                (depth * DEPTH_STEPS).round_ties_even(),
                (old * DEPTH_STEPS).round_ties_even(),
            )
        } else {
            (depth, old)
        };
        if a > b || (a == b && self.current_rank > rank) {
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
}

#[cfg(test)]
mod tests;
