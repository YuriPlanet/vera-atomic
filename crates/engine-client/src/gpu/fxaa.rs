// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The optional second world target tracks the final visible material per pixel.
//! 0 is an unsafe sample, 0.5 a visible neighbour, 1 a visible voxel.
//! All passes retain the same colour blend and hardware depth test.
pub(super) const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
pub(super) const SHADER: &str = include_str!("fxaa.wgsl");

pub(super) struct Pipeline {
    normal: wgpu::RenderPipeline,
    masked: Option<wgpu::RenderPipeline>,
}
impl Pipeline {
    pub fn new(world: bool, build: impl Fn(bool) -> wgpu::RenderPipeline) -> Self {
        Self {
            normal: build(false),
            masked: world.then(|| build(true)),
        }
    }
    pub fn get(&self, masked: bool) -> &wgpu::RenderPipeline {
        if masked {
            self.masked
                .as_ref()
                .expect("world pipeline has a material target")
        } else {
            &self.normal
        }
    }
}

pub(super) fn targets(
    color: wgpu::ColorTargetState,
    masked: bool,
) -> Vec<Option<wgpu::ColorTargetState>> {
    let writes = color.write_mask;
    let mut targets = vec![Some(color)];
    if masked {
        targets.push(Some(wgpu::ColorTargetState {
            format: MASK_FORMAT,
            blend: None,
            write_mask: writes & wgpu::ColorWrites::RED,
        }));
    }
    targets
}
