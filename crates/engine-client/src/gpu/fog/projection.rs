// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve overlapping terrain in projection before filtering the two
//! visibility channels. Neither colour nor an entity enters this mask.
//! The sample lattice is tied to world pixels even for subpixel pans.
use crate::{Camera, geometry::Draw, gpu::terrain::TexturedTerrain};

pub(in crate::gpu) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
use crate::geometry::{FOG_GUARD as GUARD, fog_steps};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Grid {
    pub world: [f32; 4],
    pub size: [u32; 2],
}

struct Surfaces {
    size: [u32; 2],
    owners: wgpu::TextureView,
    depth: wgpu::TextureView,
    horizontal: wgpu::TextureView,
    bindings: [wgpu::BindGroup; 2],
}

pub(in crate::gpu) struct Projection {
    layout: wgpu::BindGroupLayout,
    pipelines: [wgpu::RenderPipeline; 2],
    pub(super) output: wgpu::TextureView,
    pub(super) sampler: wgpu::Sampler,
    surfaces: Option<Surfaces>,
    last: Option<(Grid, [i32; 2], u32)>,
    terrain_ranges: Vec<std::ops::Range<u32>>,
    dirty: bool,
    pub(in crate::gpu) draw_calls: usize,
}

fn image(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("projected shroud and fog"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl Projection {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("projected visibility filter"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("visibility only"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("projected visibility filter"),
            source: wgpu::ShaderSource::Wgsl(include_str!("projection.wgsl").into()),
        });
        let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("projected visibility filter"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipelines = ["horizontal", "vertical"].map(|entry| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        Self {
            layout,
            pipelines,
            output: image(device, [1, 1]),
            sampler,
            surfaces: None,
            last: None,
            terrain_ranges: Vec::new(),
            dirty: true,
            draw_calls: 0,
        }
    }

    fn allocate(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        let owners = image(device, size);
        let horizontal = image(device, size);
        let bindings = [&owners, &horizontal].map(|view| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("projected visibility filter"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        });
        self.output = image(device, size);
        self.surfaces = Some(Surfaces {
            size,
            owners,
            horizontal,
            bindings,
            depth: crate::gpu::depth_view(device, size[0], size[1]),
        });
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        camera: Option<&Camera>,
        min: [i32; 2],
        mode: u32,
        changed: bool,
    ) -> (Grid, bool) {
        self.draw_calls = 0;
        let Some(camera) = camera else {
            self.last = None;
            return (Grid::default(), false);
        };
        // Bound temporary memory even at extreme zoom and resolution.
        let limit = device.limits().max_texture_dimension_2d.min(4096);
        // Four by two world pixels preserve the isometric aspect ratio.
        // Keep overscan on all sides; an edge just outside the window still
        // influences the same world pixels after a pan.
        let mut grid = Grid::default();
        for (axis, step) in fog_steps(camera, limit).into_iter().enumerate() {
            let span = camera.size[axis] / camera.zoom;
            grid.world[axis] =
                (((camera.center[axis] - span * 0.5) / step).floor() - GUARD as f32) * step;
            grid.world[axis + 2] = 1. / step;
            grid.size[axis] = ((span / step).ceil() as u32 + GUARD * 2)
                .next_multiple_of(64)
                .min(limit);
        }
        // Bucket allocation while zooming. Bound excess work when zooming in.
        let resize = self.surfaces.as_ref().is_none_or(|s| {
            (0..2).any(|i| grid.size[i] > s.size[i] || 2 * grid.size[i] < s.size[i])
        });
        if resize {
            self.allocate(device, grid.size);
        } else if let Some(s) = &self.surfaces {
            grid.size = s.size;
        }
        let key = (grid, min, mode);
        self.dirty |= changed || resize || self.last != Some(key);
        self.last = Some(key);
        (grid, resize)
    }

    pub(in crate::gpu) fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        terrain: &TexturedTerrain,
        coordinates: &wgpu::Buffer,
        commands: &[Draw],
        camera: &wgpu::BindGroup,
        fog: &wgpu::BindGroup,
    ) {
        let Some(s) = self.surfaces.as_ref().filter(|_| self.last.is_some()) else {
            return;
        };
        // One FogGpu and one immutable terrain mesh share a scene lifetime.
        // Animation, palette and light changes never change the mask.
        let submitted = commands.iter().filter_map(|command| match command {
            Draw::Terrain(range) => Some(range),
            _ => None,
        });
        if !self.dirty && self.terrain_ranges.iter().eq(submitted.clone()) {
            return;
        }
        self.terrain_ranges.clear();
        self.terrain_ranges.extend(submitted.cloned());
        self.dirty = false;
        self.draw_calls = self.terrain_ranges.len() + 2;
        let mut pass = projection_pass(encoder, &s.owners, Some(&s.depth));
        pass.set_pipeline(&terrain.visibility);
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &terrain.bind_group, &[]);
        pass.set_bind_group(2, fog, &[]);
        pass.set_vertex_buffer(0, terrain.buffer.slice(..));
        pass.set_vertex_buffer(1, coordinates.slice(..));
        for range in &self.terrain_ranges {
            pass.draw(range.clone(), 0..1);
        }
        drop(pass);
        for (i, target) in [&s.horizontal, &self.output].into_iter().enumerate() {
            let mut filter = projection_pass(encoder, target, None);
            filter.set_pipeline(&self.pipelines[i]);
            filter.set_bind_group(0, &s.bindings[i], &[]);
            filter.draw(0..3, 0..1);
        }
    }
}

fn projection_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("projected visibility"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                // Sparse geometry and uncovered pixels are not occluders.
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}
