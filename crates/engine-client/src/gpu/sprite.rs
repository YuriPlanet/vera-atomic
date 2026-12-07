// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached sprite materials and depth-tested world-space quads.
use super::*;
use crate::sprite::{DepthMode, SpriteFrame, SpriteInstance, SpriteScene};
mod materials;
#[cfg(test)]
use materials::MATERIAL_BYTES;
use materials::{Material, Materials};

const SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
@group(1) @binding(2) var depth_picture: texture_2d<f32>;
struct Input { @location(0) position: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) depth: f32, @location(3) opacity: f32, @location(4) tint: vec3<f32>, @location(5) lighting: vec4<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) depth: f32, @location(2) opacity: f32, @location(3) tint: vec3<f32>, @location(4) lighting: vec4<f32> };
struct Fragment { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
@vertex fn vs_main(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.uv = v.uv; o.depth = v.depth; o.opacity = v.opacity; o.tint = v.tint; o.lighting = v.lighting;
    return o;
}
fn sample_sprite(v: Output) -> Fragment {
    var o: Fragment;
    o.color = textureSample(picture, picture_sampler, v.uv);
    o.color = vec4<f32>(o.color.rgb * v.tint * v.lighting.rgb * v.lighting.a, o.color.a);
    o.color.a *= v.opacity;
    if (o.color.a <= 0.0) { discard; }
    let dims = textureDimensions(depth_picture);
    let at = clamp(vec2<i32>(v.uv * vec2<f32>(dims)), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
    let local = textureLoad(depth_picture, at, 0).r;
    o.depth = clamp(1.0 - (v.depth + local - camera.size.z) * camera.size.w, 0.0, 1.0);
    return o;
}
@fragment fn fs_main(v: Output) -> Fragment {
    return sample_sprite(v);
}
@fragment fn fs_darken(v: Output) -> Fragment {
    var o = sample_sprite(v);
    // White on an sRGB target becomes 0.5 encoded; other values retain
    // a constant linear-light multiplier, so their encoded ratios can differ.
    let factor = 1.0 - o.color.a * (1.0 - 0.21404114);
    o.color = vec4<f32>(vec3<f32>(factor), o.color.a);
    return o;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SpriteVertex {
    position: [f32; 2],
    uv: [f32; 2],
    depth: f32,
    opacity: f32,
    tint: [f32; 3],
    lighting: [f32; 4],
}

struct Batch {
    material: usize,
    range: std::ops::Range<u32>,
    transparent: bool,
}

pub(super) struct Sprites {
    layout: wgpu::BindGroupLayout,
    opaque: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    darken: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    materials: Materials,
    overlay_cache: Materials,
    buffer: wgpu::Buffer,
    capacity: u64,
    batches: Vec<Batch>,
    terrain_batches: usize,
    overlay_buffer: wgpu::Buffer,
    overlay_capacity: u64,
    overlay_materials: Vec<Option<usize>>,
    overlay_vertices: Vec<SpriteVertex>,
    warned_world_limit: bool,
    warned_world_material: bool,
    warned_overlay_limit: bool,
    warned_overlay_material: bool,
}

impl Sprites {
    pub(super) fn degraded(&self) -> bool {
        self.warned_world_limit
            || self.warned_world_material
            || self.warned_overlay_limit
            || self.warned_overlay_material
    }

    /// Count the actual batches submitted by `draw`, without touching the hot path.
    pub(super) fn draw_counts(&self) -> (usize, usize) {
        let opaque = self
            .batches
            .iter()
            .filter(|batch| !batch.transparent)
            .count();
        (opaque, self.batches.len() - opaque)
    }

    pub(super) fn new(
        device: &wgpu::Device,
        camera: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite image layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite layout"),
            bind_group_layouts: &[Some(camera), Some(&layout)],
            immediate_size: 0,
        });
        let shader_source = if format.is_srgb() {
            SHADER.to_owned()
        } else {
            SHADER.replace("0.21404114", "0.5")
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source.into()),
        });
        let pipeline = |write, compare, darken| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"), layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SpriteVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32, 4 => Float32x3, 5 => Float32x4] })] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(if darken { "fs_darken" } else { "fs_main" }), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(if darken { wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::Src, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                }} else { wgpu::BlendState::ALPHA_BLENDING }), write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: Some(depth_state(write, compare)),
            multisample: Default::default(), multiview_mask: None, cache: None,
        })
        };
        let capacity = 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite vertices"),
            size: capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("overlay texture vertices"),
            size: capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            opaque: pipeline(true, wgpu::CompareFunction::LessEqual, false),
            transparent: pipeline(false, wgpu::CompareFunction::LessEqual, false),
            darken: pipeline(false, wgpu::CompareFunction::LessEqual, true),
            overlay: pipeline(false, wgpu::CompareFunction::Always, false),
            sampler,
            materials: Materials::default(),
            overlay_cache: Materials::default(),
            buffer,
            capacity,
            batches: Vec::new(),
            terrain_batches: 0,
            overlay_buffer,
            overlay_capacity: capacity,
            overlay_materials: Vec::new(),
            overlay_vertices: Vec::new(),
            warned_world_limit: false,
            warned_world_material: false,
            warned_overlay_limit: false,
            warned_overlay_material: false,
        }
    }

    pub(super) fn prepare_overlays(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &[crate::geometry::OverlayTexture],
    ) -> Result<(), Box<dyn Error>> {
        let max_textures = (device.limits().max_buffer_size
            / (6 * std::mem::size_of::<SpriteVertex>()) as u64) as usize;
        let visible = textures.len().min(max_textures);
        if visible < textures.len() && !self.warned_overlay_limit {
            eprintln!(
                "HUD textures exceeded the GPU buffer limit; remaining textures were omitted"
            );
            self.warned_overlay_limit = true;
        } else if visible == textures.len() {
            self.warned_overlay_limit = false;
        }
        let count = visible
            .checked_mul(6)
            .ok_or("overlay vertex count overflow")?;
        super::buffer_limit::bytes_for::<SpriteVertex>(count, device.limits().max_buffer_size)?;
        self.overlay_vertices.clear();
        self.overlay_materials.clear();
        // Keep cached textures while a caller still owns their frames.
        self.overlay_cache
            .entries
            .retain(|_, material| Arc::strong_count(&material.frame) > 1);
        self.overlay_cache.bytes = self
            .overlay_cache
            .entries
            .values()
            .map(|material| material.frame.rgba.len() + material.frame.depth.len() * 4)
            .sum();
        self.overlay_cache
            .begin_frame(textures.iter().take(visible).map(|texture| &texture.frame));
        let mut material_failure = false;
        for (index, texture) in textures.iter().enumerate() {
            if index >= visible {
                self.overlay_materials.push(None);
                continue;
            }
            if texture
                .rect
                .iter()
                .chain(&texture.uv)
                .any(|v| !v.is_finite())
            {
                return Err("invalid overlay texture coordinates".into());
            }
            let max_dimension = device.limits().max_texture_dimension_2d;
            let key = if texture.frame.width > max_dimension || texture.frame.height > max_dimension
            {
                Err("HUD texture exceeds device dimension limit".into())
            } else {
                self.overlay_cache.prepare_frame(&texture.frame, |frame| {
                    Self::material(device, queue, &self.layout, &self.sampler, frame)
                })
            };
            let key = match key {
                Ok(key) => Some(key),
                Err(error) => {
                    material_failure = true;
                    if !self.warned_overlay_material {
                        eprintln!("HUD texture unavailable: {error}");
                        self.warned_overlay_material = true;
                    }
                    None
                }
            };
            self.overlay_materials.push(key);
            let [x0, y0, x1, y1] = texture.rect;
            let [u0, v0, u1, v1] = texture.uv;
            let make = |position, uv| SpriteVertex {
                position,
                uv,
                depth: 0.0,
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
            };
            let corners = [
                make([x0, y0], [u0, v0]),
                make([x1, y0], [u1, v0]),
                make([x1, y1], [u1, v1]),
                make([x0, y1], [u0, v1]),
            ];
            self.overlay_vertices.extend_from_slice(&[
                corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
            ]);
        }
        if !material_failure {
            self.warned_overlay_material = false;
        }
        let bytes = bytemuck::cast_slice(&self.overlay_vertices);
        if bytes.len() as u64 > self.overlay_capacity {
            self.overlay_capacity = super::buffer_limit::capacity(
                bytes.len() as u64,
                self.overlay_capacity,
                device.limits().max_buffer_size,
            )?;
            self.overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("overlay texture vertices"),
                size: self.overlay_capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.overlay_buffer, 0, bytes);
        }
        Ok(())
    }

    pub(super) fn draw_overlay(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        camera: &wgpu::BindGroup,
        index: usize,
    ) {
        let Some(Some(key)) = self.overlay_materials.get(index) else {
            return;
        };
        pass.set_pipeline(&self.overlay);
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.overlay_cache.entries[key].bind_group, &[]);
        pass.set_vertex_buffer(0, self.overlay_buffer.slice(..));
        let start = index as u32 * 6;
        pass.draw(start..start + 6, 0..1);
    }

    /// Upload the replacement materials under an independent budget. The old
    /// generation remains available if the candidate cannot be drawn.
    pub(super) fn replace_materials(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
    ) -> Result<(), Box<dyn Error>> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let mut next = Materials::default();
        next.begin_frame(
            scene
                .instances
                .iter()
                .filter(|item| item.opacity > 0.0)
                .map(|item| &item.frame),
        );
        let loaded = scene.instances.iter().try_for_each(|item| {
            let max = device.limits().max_texture_dimension_2d;
            if item.frame.width > max || item.frame.height > max {
                return Err("sprite texture exceeds device dimension limit".into());
            }
            next.prepare(item, |frame| {
                Self::material(device, queue, &self.layout, &self.sampler, frame)
            })
            .map(|_| ())
        });
        let internal = pollster::block_on(internal.pop());
        let memory = pollster::block_on(memory.pop());
        let validation = pollster::block_on(validation.pop());
        loaded?;
        if let Some(error) = internal.or(memory).or(validation) {
            return Err(Box::new(error));
        }
        self.materials = next;
        self.batches.clear();
        self.terrain_batches = 0;
        Ok(())
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &SpriteScene,
        mode: DepthMode,
    ) -> Result<(), Box<dyn Error>> {
        let max_instances = (device.limits().max_buffer_size
            / (6 * std::mem::size_of::<SpriteVertex>()) as u64)
            as usize;
        let instance_count = scene.instances.len().min(max_instances);
        if instance_count < scene.instances.len() && !self.warned_world_limit {
            eprintln!(
                "world sprites exceeded the GPU buffer limit; remaining sprites were omitted"
            );
            self.warned_world_limit = true;
        } else if instance_count == scene.instances.len() {
            self.warned_world_limit = false;
        }
        let count = instance_count
            .checked_mul(6)
            .ok_or("sprite vertex count overflow")?;
        super::buffer_limit::bytes_for::<SpriteVertex>(count, device.limits().max_buffer_size)?;
        self.batches.clear();
        self.terrain_batches = 0;
        let mut vertices = Vec::with_capacity(count);
        let mut instances = Vec::with_capacity(instance_count);
        let layout = &self.layout;
        let sampler = &self.sampler;
        let mut material_failure = false;
        self.materials.begin_frame(
            scene
                .instances
                .iter()
                .take(instance_count)
                .filter(|item| item.opacity > 0.0)
                .map(|item| &item.frame),
        );
        for (index, item) in scene.instances.iter().take(instance_count).enumerate() {
            let max = device.limits().max_texture_dimension_2d;
            let prepared = if item.frame.width > max || item.frame.height > max {
                Err("sprite texture exceeds device dimension limit".into())
            } else {
                self.materials.prepare(item, |frame| {
                    Self::material(device, queue, layout, sampler, frame)
                })
            };
            let key = match prepared {
                Ok(Some(key)) => key,
                Ok(None) => continue,
                Err(error) => {
                    material_failure = true;
                    if !self.warned_world_material {
                        eprintln!("world sprite unavailable: {error}");
                        self.warned_world_material = true;
                    }
                    continue;
                }
            };
            let transparent = item.transparent();
            instances.push((index, item, key, transparent));
        }
        if !material_failure {
            self.warned_world_material = false;
        }
        instances.sort_by(|(ia, a, _, ta), (ib, b, _, tb)| {
            b.frame
                .terrain_darken()
                .cmp(&a.frame.terrain_darken())
                .then(ta.cmp(tb))
                .then_with(|| {
                    if *ta {
                        mode.at(a.position).total_cmp(&mode.at(b.position))
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then(ia.cmp(ib))
        });
        for (_, item, key, transparent) in instances {
            let position = crate::project(item.position[0], item.position[1], item.position[2]);
            let min = [
                position[0] + item.frame.offset_x as f32,
                position[1] + item.frame.offset_y as f32,
            ];
            let max = [
                min[0] + item.frame.width as f32,
                min[1] + item.frame.height as f32,
            ];
            let make = |position, uv| SpriteVertex {
                position,
                uv,
                depth: mode.at(item.position),
                opacity: item.opacity.clamp(0.0, 1.0),
                tint: item.tint.map(|value| value.clamp(0.0, 1.0)),
                lighting: item.lighting.map(|value| value.clamp(0.0, 2.0)),
            };
            let corners = [
                make(min, [0.0, 0.0]),
                make([max[0], min[1]], [1.0, 0.0]),
                make(max, [1.0, 1.0]),
                make([min[0], max[1]], [0.0, 1.0]),
            ];
            let start = vertices.len() as u32;
            vertices.extend_from_slice(&[
                corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
            ]);
            if let Some(last) = self.batches.last_mut().filter(|last| {
                last.material == key && last.transparent == transparent && last.range.end == start
            }) {
                last.range.end = vertices.len() as u32;
            } else {
                self.batches.push(Batch {
                    material: key,
                    range: start..vertices.len() as u32,
                    transparent,
                });
            }
        }
        self.terrain_batches = self.batches.partition_point(|batch| {
            self.materials.entries[&batch.material]
                .frame
                .terrain_darken()
        });
        let data = bytemuck::cast_slice(&vertices);
        if data.len() as u64 > self.capacity {
            self.capacity = super::buffer_limit::capacity(
                data.len() as u64,
                self.capacity,
                device.limits().max_buffer_size,
            )?;
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sprite vertices"),
                size: self.capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !data.is_empty() {
            queue.write_buffer(&self.buffer, 0, data);
        }
        Ok(())
    }

    fn material(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        frame: Arc<SpriteFrame>,
    ) -> Material {
        let dimensions = wgpu::Extent3d {
            width: frame.width,
            height: frame.height,
            depth_or_array_layers: 1,
        };
        let texture = |format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sprite image"),
                size: dimensions,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let color = texture(wgpu::TextureFormat::Rgba8UnormSrgb);
        let depth = texture(wgpu::TextureFormat::R32Float);
        let upload = |target: &wgpu::Texture, data: &[u8]| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: target,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.width * 4),
                    rows_per_image: Some(frame.height),
                },
                dimensions,
            )
        };
        upload(&color, &frame.rgba);
        let local: Vec<f32> = frame
            .depth
            .iter()
            .map(|&z| if z.is_finite() { z } else { 0.0 })
            .collect();
        upload(&depth, bytemuck::cast_slice(&local));
        let color_view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite image"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
            ],
        });
        Material { frame, bind_group }
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, camera: &wgpu::BindGroup) {
        self.draw_phase(pass, camera, false);
    }

    pub(super) fn draw_terrain_shadows(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        camera: &wgpu::BindGroup,
    ) {
        self.draw_phase(pass, camera, true);
    }

    fn draw_phase(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        camera: &wgpu::BindGroup,
        terrain_darken: bool,
    ) {
        pass.set_bind_group(0, camera, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        let batches = if terrain_darken {
            &self.batches[..self.terrain_batches]
        } else {
            &self.batches[self.terrain_batches..]
        };
        for batch in batches {
            let material = &self.materials.entries[&batch.material];
            let _keep_frame_alive = &material.frame;
            pass.set_pipeline(if material.frame.darken() {
                &self.darken
            } else if batch.transparent {
                &self.transparent
            } else {
                &self.opaque
            });
            pass.set_bind_group(1, &material.bind_group, &[]);
            pass.draw(batch.range.clone(), 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::Handle;

    fn instance(shade: u8) -> SpriteInstance {
        SpriteInstance {
            entity: Handle(1),
            frame: Arc::new(SpriteFrame::new(
                1,
                1,
                0,
                0,
                vec![shade, shade, shade, 255],
                vec![0.0],
            )),
            position: [0.5, 0.5, 0.0],
            opacity: 1.0,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn reload_stages_a_fresh_material_budget_and_retains_cache_on_failure() {
        let adapter = pollster::block_on(
            wgpu::Instance::default().request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let (_, layout, _) = camera_bindings(&device);
        let mut sprites = Sprites::new(&device, &layout, wgpu::TextureFormat::Rgba8UnormSrgb);

        let old = instance(50);
        let old_frame = Arc::downgrade(&old.frame);
        let first = SpriteScene {
            instances: vec![old],
        };
        sprites
            .prepare(&device, &queue, &first, DepthMode::Placeholder)
            .unwrap();
        drop(first);
        // Model a full old-generation budget without allocating large textures.
        sprites.materials.bytes = MATERIAL_BYTES;
        let mut invalid = instance(100);
        invalid.position[0] = f32::NAN;
        let rejected = SpriteScene {
            instances: vec![instance(70), invalid],
        };
        assert!(
            sprites
                .replace_materials(&device, &queue, &rejected)
                .is_err()
        );
        assert_eq!(sprites.materials.bytes, MATERIAL_BYTES);
        assert!(old_frame.upgrade().is_some());
        assert_eq!(sprites.draw_counts(), (1, 0));

        let second = SpriteScene {
            instances: vec![instance(200)],
        };
        sprites.replace_materials(&device, &queue, &second).unwrap();
        assert_eq!(sprites.materials.bytes, 8);
        assert_eq!(sprites.materials.entries.len(), 1);
        assert!(old_frame.upgrade().is_none());
        sprites
            .prepare(&device, &queue, &second, DepthMode::Placeholder)
            .unwrap();
        assert_eq!(sprites.materials.bytes, 8);
        assert_eq!(sprites.draw_counts(), (1, 0));
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn materials_evict_idle_frames_but_keep_the_whole_current_draw() {
        let adapter = pollster::block_on(
            wgpu::Instance::default().request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let (_, layout, _) = camera_bindings(&device);
        let mut sprites = Sprites::new(&device, &layout, wgpu::TextureFormat::Rgba8UnormSrgb);
        sprites.materials.max_bytes = 16;
        let a = instance(50);
        let b = instance(100);
        let weak_b = Arc::downgrade(&b.frame);
        let first = SpriteScene {
            instances: vec![a.clone(), b],
        };
        sprites
            .prepare(&device, &queue, &first, DepthMode::Placeholder)
            .unwrap();
        drop(first);
        let c = instance(150);
        // The old A appears after the new C, so it must be protected before
        // the preparation loop starts, not only when it is encountered.
        let second = SpriteScene {
            instances: vec![c, a],
        };
        sprites
            .prepare(&device, &queue, &second, DepthMode::Placeholder)
            .unwrap();
        assert!(weak_b.upgrade().is_none());
        assert_eq!(sprites.materials.bytes, 16);
        assert_eq!(sprites.materials.entries.len(), 2);
        assert_eq!(sprites.draw_counts(), (2, 0));

        let mut oversized = second;
        oversized.instances.push(instance(200));
        sprites
            .prepare(&device, &queue, &oversized, DepthMode::Placeholder)
            .unwrap();
        assert!(sprites.warned_world_material);
        assert_eq!(sprites.materials.entries.len(), 2);
        assert_eq!(sprites.draw_counts(), (2, 0));

        // With bytes unconstrained, the independent entry limit still evicts
        // an idle frame while protecting a later frame in this same draw.
        let old_c = Arc::downgrade(&oversized.instances[0].frame);
        let keep = oversized.instances[1].clone();
        drop(oversized);
        sprites.materials.max_bytes = MATERIAL_BYTES;
        sprites.materials.max_entries = 2;
        let replacement = SpriteScene {
            instances: vec![instance(220), keep],
        };
        sprites
            .prepare(&device, &queue, &replacement, DepthMode::Placeholder)
            .unwrap();
        assert!(old_c.upgrade().is_none());
        assert_eq!(sprites.materials.entries.len(), 2);
        let mut over_count = replacement;
        over_count.instances.push(instance(230));
        sprites
            .prepare(&device, &queue, &over_count, DepthMode::Placeholder)
            .unwrap();
        assert!(sprites.warned_world_material);
        assert_eq!(sprites.materials.entries.len(), 2);
        assert_eq!(sprites.draw_counts(), (2, 0));
    }
}
