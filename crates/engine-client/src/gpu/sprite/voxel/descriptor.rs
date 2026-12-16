// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Mirrors Pose and Draw in voxel.wgsl. No trigonometry or light-page
//! selection is repeated in the shader.
use super::cache::Samples;
use crate::visuals::voxel::{VoxelImage, plan::Part};

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct Draw {
    base: [f32; 4],
    step: [f32; 4],
    hva: [f32; 12],
    yaw: [f32; 4],
    tilt: [f32; 4],
    rock: [f32; 4],
    normal: [f32; 4],
    pivot: [f32; 4],
    barrel: [f32; 4],
    mount: [f32; 4],
    receiver: [f32; 4],
    source: [u32; 4],
    shape: [u32; 4],
    image: [u32; 4],
    placement: [f32; 4],
    surface: [[i32; 4]; 2],
    pages: [u32; 64],
    palette: [u32; 256],
}

/// Each decoded cell is unique. Mixed-radix ordering preserves the CPU
/// section/axis tie order without holes between limbs. Reserve 8 bits for
/// the colour, including VPL-remapped zero that erases a farther voxel.
pub(super) fn ranks(image: &VoxelImage) -> Option<Vec<u32>> {
    let mut base = 0;
    let mut ranks = vec![0; image.plan.parts.len()];
    if image.paint.is_some() {
        for (i, part) in image.plan.parts.iter().enumerate().rev() {
            ranks[i] = base;
            base += image.model.shape(part).iter().product::<u32>();
            if base > 1 << 24 {
                return None;
            }
        }
    }
    Some(ranks)
}

impl Draw {
    pub(super) fn new(
        image: &VoxelImage,
        part: &Part,
        samples: Samples,
        vpl: u32,
        rank: u32,
        output: [u32; 4],
        surface: [[i32; 4]; 2],
    ) -> Self {
        let plan = &image.plan;
        let [sx, sy, sz] = image.model.shape(part);
        let [x, y, z] = part.toward.map(u32::from);
        let mut d = Self {
            base: image.base(part),
            step: [part.step[0], part.step[1], part.step[2], 0.],
            hva: part.matrix,
            yaw: [plan.heading.1, plan.heading.0, 0., 0.],
            source: [samples.offset, samples.count, vpl, rank],
            shape: [
                sx,
                sy,
                sz,
                x | y << 1 | z << 2 | u32::from(plan.compound()) << 3,
            ],
            image: output,
            surface,
            placement: [
                plan.origin[0] as f32,
                plan.origin[1] as f32,
                image.offset[1] as f32 + plan.height as f32 - 1.,
                0.,
            ],
            ..bytemuck::Zeroable::zeroed()
        };
        if let Some(t) = &plan.pose {
            let pair = |a: (f32, f32), b: (f32, f32)| [a.0, a.1, b.0, b.1];
            let quad = |v: [i16; 3], w: f32| [f32::from(v[0]), f32::from(v[1]), f32::from(v[2]), w];
            d.yaw = pair(t.yaw, t.body);
            d.tilt = pair(t.roll, t.pitch);
            d.rock = pair(t.rock_roll, t.rock_pitch);
            let [x, y, z] = t.normal;
            d.normal = [x, y, z, f32::from(t.pose.body_rock != [0, 0])];
            d.pivot = quad(t.pose.scale_pivot, f32::from(t.pose.scale_percent) / 100.);
            d.barrel = quad(t.pose.barrel_pivot, 0.);
            d.mount = quad(t.pose.turret_offset, 0.);
        }
        if let Some(r) = plan.receiver {
            d.receiver = [r.slope.x, r.slope.y, r.factor(), f32::from(part.columns)];
        }
        if let Some(paint) = &image.paint {
            d.step[3] = f32::from(paint.gradient as i8);
            d.placement[3] = paint.bias;
            if let Some(pages) = image.light_pages(part) {
                d.pages = std::array::from_fn(|i| u32::from_le_bytes(pages.as_chunks::<4>().0[i]));
            }
            d.palette = paint.palette_words();
        }
        d
    }
}
