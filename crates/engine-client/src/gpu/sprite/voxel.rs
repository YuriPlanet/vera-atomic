// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A single batch of cache misses per frame. The output textures enter
//! the same sprite, depth, shadow and fog passes as ordinary materials.
mod cache;
mod descriptor;
#[cfg(test)]
mod tests;
use crate::visuals::voxel::VoxelImage;
use descriptor::Draw;
use std::sync::OnceLock;

const MAX_PARTS: usize = 512;
const MAX_GROUPS: usize = 32768;
const MAX_PIXELS: u32 = 1024 * 1024;
const PLANE_BYTES: u64 = MAX_PIXELS as u64 * 8;
// The cell and output limits alone do not bound overdraw of large cells.
const MAX_WORK: u64 = 256 * 1024 * 1024;
const GROUP_SIZE: u32 = 64;
const ROW_ALIGN: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT / 4;

#[derive(Default)]
pub(super) struct Cache(OnceLock<Option<Renderer>>);

impl Cache {
    pub(super) fn warm(&self, device: &wgpu::Device) {
        self.0.get_or_init(|| Renderer::new(device));
    }
    pub(super) fn enqueue(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &VoxelImage,
        color: &wgpu::Texture,
        depth: &wgpu::Texture,
    ) -> bool {
        self.warm(device);
        self.0
            .get_mut()
            .and_then(Option::as_mut)
            .and_then(|r| r.enqueue(queue, image, color, depth))
            .is_some()
    }
    pub(super) fn encode(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        if let Some(Some(renderer)) = self.0.get_mut() {
            renderer.encode(queue, encoder);
        }
    }
}

struct Target {
    color: wgpu::Texture,
    depth: wgpu::Texture,
    first: u32,
    stride: u32,
}

struct Renderer {
    arena: cache::Arena,
    model: wgpu::Buffer,
    descriptors: wgpu::Buffer,
    worklist: wgpu::Buffer,
    planes: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    pipelines: [wgpu::ComputePipeline; 3],
    draws: Vec<Draw>,
    targets: Vec<Target>,
    groups: Vec<[u32; 4]>,
    cell_groups: usize,
    pixels: u32,
    work: u64,
}

impl Renderer {
    fn new(device: &wgpu::Device) -> Option<Self> {
        let limits = device.limits();
        let largest = cache::BYTES.max(PLANE_BYTES);
        if limits.max_compute_workgroup_size_x < GROUP_SIZE
            || limits.max_compute_invocations_per_workgroup < GROUP_SIZE
            || limits.max_compute_workgroups_per_dimension < MAX_GROUPS as u32
            || limits.max_storage_buffers_per_shader_stage < 4
            || limits.max_storage_buffer_binding_size < largest
            || limits.max_buffer_size < largest
        {
            return None;
        }
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let renderer = Self::create(device);
        let errors = [internal, memory, validation].map(|scope| pollster::block_on(scope.pop()));
        if let Some(error) = errors.into_iter().flatten().next() {
            eprintln!("VXL compute unavailable, using CPU pixels: {error}");
            None
        } else {
            Some(renderer)
        }
    }

    fn create(device: &wgpu::Device) -> Self {
        let buffer = |label, size, extra| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
                mapped_at_creation: false,
            })
        };
        let empty = wgpu::BufferUsages::empty();
        let model = buffer("VXL immutable cells", cache::BYTES, empty);
        let descriptors = buffer("VXL poses", (MAX_PARTS * size_of::<Draw>()) as u64, empty);
        let worklist = buffer(
            "VXL groups",
            (MAX_GROUPS * size_of::<[u32; 4]>()) as u64,
            empty,
        );
        let planes = buffer(
            "VXL transient planes",
            PLANE_BYTES,
            wgpu::BufferUsages::COPY_SRC,
        );
        let label = Some("VXL raster");
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &[0, 1, 2, 3].map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage {
                        read_only: binding != 3,
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout: &layout,
            entries: &[&model, &descriptors, &worklist, &planes]
                .iter()
                .enumerate()
                .map(|(i, b)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect::<Vec<_>>(),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(include_str!("voxel.wgsl").into()),
        });
        let pipelines = [("raster", 0.), ("raster", 1.), ("resolve", 0.)].map(|(entry, colour)| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[
                        ("choose_colour", colour),
                        ("depth_steps", f64::from(crate::visuals::voxel::DEPTH_STEPS)),
                    ],
                    ..Default::default()
                },
                cache: None,
            })
        });
        Self {
            arena: cache::Arena::default(),
            model,
            descriptors,
            worklist,
            planes,
            bindings,
            pipelines,
            draws: Vec::new(),
            targets: Vec::new(),
            groups: Vec::new(),
            cell_groups: 0,
            pixels: 0,
            work: 0,
        }
    }

    /// Reserve a complete sprite before emitting work. Unsupported layouts
    /// and over-budget frames use the exact CPU image with no partial limbs.
    fn enqueue(
        &mut self,
        queue: &wgpu::Queue,
        image: &VoxelImage,
        color: &wgpu::Texture,
        depth: &wgpu::Texture,
    ) -> Option<()> {
        let plan = &image.plan;
        let stride = (plan.width as u32).next_multiple_of(ROW_ALIGN);
        let area = stride * plan.height as u32;
        if self.draws.len() + plan.parts.len() > MAX_PARTS
            || self.pixels + area > MAX_PIXELS
            || self.work + plan.work > MAX_WORK
        {
            return None;
        }
        let ranks = descriptor::ranks(image)?;
        let vpl = match image.light_tables() {
            Some(tables) => self.arena.table(queue, &self.model, tables)? + 1,
            None => 0,
        };
        let surface = if let Some(mount) = image.mount() {
            let address = self.arena.table(queue, &self.model, mount.table())?;
            mount.descriptor(image.offset, address)
        } else {
            [[0; 4]; 2]
        };
        let samples = plan
            .parts
            .iter()
            .map(|part| self.arena.samples(queue, &self.model, &image.model, part))
            .collect::<Option<Vec<_>>>()?;
        let groups = samples
            .iter()
            .map(|s| s.count.div_ceil(GROUP_SIZE) as usize)
            .sum::<usize>();
        if self.cell_groups + groups > MAX_GROUPS {
            return None;
        }
        let start = self.pixels * 2;
        let output = [start, stride, plan.width as u32, plan.height as u32];
        let first_job = self.draws.len() as u32;
        let pixel_groups = ((self.pixels + area) / GROUP_SIZE) as usize;
        self.groups
            .resize((self.cell_groups + groups).max(pixel_groups), [0; 4]);
        for ((part, sample), rank) in plan.parts.iter().zip(samples).zip(ranks) {
            let job = self.draws.len() as u32;
            self.draws
                .push(Draw::new(image, part, sample, vpl, rank, output, surface));
            for group in 0..sample.count.div_ceil(GROUP_SIZE) {
                let work = &mut self.groups[self.cell_groups];
                work[0] = job;
                work[1] = group * GROUP_SIZE;
                self.cell_groups += 1;
            }
        }
        // The row alignment makes every resolve group exactly full.
        for (i, g) in self.groups[(self.pixels / GROUP_SIZE) as usize..pixel_groups]
            .iter_mut()
            .enumerate()
        {
            g[2] = first_job;
            g[3] = i as u32 * GROUP_SIZE;
        }
        self.targets.push(Target {
            color: color.clone(),
            depth: depth.clone(),
            first: start,
            stride,
        });
        self.pixels += area;
        self.work += plan.work;
        Some(())
    }

    fn encode(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        self.arena.recycle();
        if self.targets.is_empty() {
            return;
        }
        queue.write_buffer(&self.descriptors, 0, bytemuck::cast_slice(&self.draws));
        queue.write_buffer(&self.worklist, 0, bytemuck::cast_slice(&self.groups));
        encoder.clear_buffer(&self.planes, 0, Some(u64::from(self.pixels) * 8));
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("VXL new materials"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &self.bindings, &[]);
            let n = self.cell_groups as u32;
            for (pipeline, count) in self.pipelines.iter().zip([n, n, self.pixels / GROUP_SIZE]) {
                if count > 0 {
                    pass.set_pipeline(pipeline);
                    pass.dispatch_workgroups(count, 1, 1);
                }
            }
        }
        for target in self.targets.drain(..) {
            let stride = target.stride;
            let area = stride * target.color.height();
            for (texture, offset) in [
                (&target.depth, target.first),
                (&target.color, target.first + area),
            ] {
                encoder.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &self.planes,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: u64::from(offset) * 4,
                            bytes_per_row: Some(stride * 4),
                            rows_per_image: None,
                        },
                    },
                    texture.as_image_copy(),
                    texture.size(),
                );
            }
        }
        self.pixels = 0;
        self.work = 0;
        self.cell_groups = 0;
        self.draws.clear();
        self.groups.clear();
    }
}
