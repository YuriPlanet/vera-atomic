// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse-in-time projected brightness plane. One texture for all world passes.
//! Position in world pixels makes panning and zooming independent of rasterization.
use crate::geometry::LightStamp;
use std::sync::Arc;

const MAX_INDICES: usize = 8 * 1024 * 1024;
const NEUTRAL: u8 = 127;

pub(super) struct Stamps {
    pub texture: wgpu::Texture,
    pub bounds: [i32; 4],
    cached: Vec<LightStamp>,
    pixels: Vec<u8>,
}

impl Stamps {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            texture: super::FogGpu::texture(device, [1; 2]),
            bounds: [0; 4],
            cached: Vec::new(),
            pixels: Vec::new(),
        }
    }

    pub(super) fn rgb(&self) -> bool {
        self.texture.format() == wgpu::TextureFormat::Rgba8Uint
    }

    /// Rebuild only when an admitted stamp moved or changed its indexed image.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        stamps: &[LightStamp],
    ) -> bool {
        if self.cached.len() == stamps.len()
            && self.cached.iter().zip(stamps).all(|(a, b)| {
                a.origin == b.origin
                    && a.size == b.size
                    && a.color == b.color
                    && Arc::ptr_eq(&a.indices, &b.indices)
            })
        {
            return false;
        }
        self.cached.clear();
        self.bounds = [0; 4];
        let mut remaining = MAX_INDICES;
        let max = device.limits().max_texture_dimension_2d as i32;
        let mut lo = [i32::MAX; 2];
        let mut hi = [i32::MIN; 2];
        for stamp in stamps {
            let extent = stamp.size.map(|v| v as i32);
            let pixels = stamp.indices.len();
            if pixels > remaining
                || pixels == 0
                || stamp.size[0].checked_mul(stamp.size[1]).map(|n| n as usize) != Some(pixels)
                || extent.iter().any(|&v| v <= 0 || v > max)
            {
                continue;
            }
            let min: [i32; 2] = std::array::from_fn(|i| lo[i].min(stamp.origin[i]));
            let end: [i32; 2] =
                std::array::from_fn(|i| hi[i].max(stamp.origin[i].saturating_add(extent[i])));
            let size: [i32; 2] = std::array::from_fn(|i| end[i].saturating_sub(min[i]));
            if size.iter().any(|&s| s > max)
                || size[0] as usize * size[1] as usize > MAX_INDICES
                || (0..2).any(|i| end[i] - stamp.origin[i] < extent[i])
            {
                continue;
            }
            self.cached.push(stamp.clone());
            remaining -= pixels;
            lo = min;
            hi = end;
        }
        if self.cached.is_empty() {
            return false;
        }
        let [w, h] = [hi[0] - lo[0], hi[1] - lo[1]];
        self.bounds = [lo[0], lo[1], w, h];
        // Preserve the one-byte pipeline until a colored stamp is admitted.
        // Reuse an existing RGBA plane instead of toggling textures for each
        // pulse. Both input samples and the atlas footprint stay bounded.
        let grow = self.texture.width() < w as u32 || self.texture.height() < h as u32;
        let rgb = self.rgb() && !grow || self.cached.iter().any(|stamp| stamp.color != [255; 3]);
        let stride = if rgb { 4 } else { 1 };
        self.pixels.clear();
        self.pixels
            .resize(w as usize * h as usize * stride, NEUTRAL);
        for stamp in &self.cached {
            let x = (stamp.origin[0] - lo[0]) as usize;
            let y = (stamp.origin[1] - lo[1]) as usize;
            for (dy, row) in stamp
                .indices
                .chunks_exact(stamp.size[0] as usize)
                .enumerate()
            {
                let i = ((y + dy) * w as usize + x) * stride;
                let output = &mut self.pixels[i..i + row.len() * stride];
                if rgb {
                    mix_rgb(output, row, stamp.color);
                } else {
                    for (to, &from) in output.iter_mut().zip(row) {
                        *to = rescale(*to, from);
                    }
                }
            }
        }
        let realloc = grow || self.rgb() != rgb;
        if realloc {
            // Round in small tiles. A moving source should not reallocate a texture per pixel.
            let format = if rgb {
                wgpu::TextureFormat::Rgba8Uint
            } else {
                wgpu::TextureFormat::R8Uint
            };
            self.texture = super::FogGpu::world_texture(
                device,
                [w, h].map(|n| (n as u32).next_multiple_of(64).min(max as u32)),
                format,
            );
        }
        queue.write_texture(
            self.texture.as_image_copy(),
            &self.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w as u32 * stride as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w as u32,
                height: h as u32,
                depth_or_array_layers: 1,
            },
        );
        realloc
    }
}

// A zero channel leaves the existing receiver unchanged. Interpolate the
// multiplier, never replace source hue or brighten black pixels.
fn mix_rgb(dst: &mut [u8], src: &[u8], color: [u8; 3]) {
    for (pixel, &sample) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
        if sample == NEUTRAL {
            continue;
        }
        for (dst, weight) in pixel.iter_mut().zip(color) {
            let w = u32::from(weight);
            let gain = (u32::from(sample) * w + u32::from(NEUTRAL) * (255 - w) + 127) / 255;
            *dst = rescale(*dst, gain as u8);
        }
    }
}

fn rescale(dst: u8, src: u8) -> u8 {
    (u32::from(dst) * u32::from(src) / u32::from(NEUTRAL)).min(255) as u8
}

#[test]
fn indexed_overlap_preserves_neutral_and_black_and_saturates() {
    assert_eq!(rescale(127, 194), 194);
    assert_eq!(rescale(194, 127), 194);
    assert_eq!(rescale(194, 194), 255);
    assert_eq!(rescale(0, 255), 0);
    assert_eq!(rescale(100, 63), 49);
}

#[test]
fn colored_overlap_only_multiplies_enabled_channels() {
    let mut pixels = [NEUTRAL; 8];
    mix_rgb(&mut pixels, &[194, NEUTRAL], [255, 0, 0]);
    assert_eq!(pixels, [194, 127, 127, 127, 127, 127, 127, 127]);
    mix_rgb(&mut pixels, &[194, 194], [0, 255, 0]);
    assert_eq!(pixels, [194, 194, 127, 127, 127, 194, 127, 127]);
    mix_rgb(&mut pixels, &[194, 194], [255; 3]);
    assert_eq!(pixels, [255, 255, 194, 127, 194, 255, 194, 127]);
    mix_rgb(&mut pixels, &[0, 0], [255, 255, 0]);
    mix_rgb(&mut pixels, &[255, 255], [255; 3]);
    assert_eq!(pixels, [0, 0, 255, 127, 0, 0, 255, 127]);
}
