// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached sprite materials and depth-tested world-space quads.
use super::*;
use crate::sprite::{DepthMode, SpriteFrame, SpriteInstance, SpriteScene};
mod materials;
mod overlay;
#[cfg(feature = "app")]
mod voxel;
#[cfg(test)]
use materials::MATERIAL_BYTES;
use materials::{Material, Materials};

const SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var depth_picture: texture_2d<f32>;
struct OverlayInput { @location(0) rect: vec4<f32>, @location(1) uv: vec4<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) depth: f32, @location(2) opacity: f32, @location(3) tint: vec3<f32>, @location(4) lighting: vec4<f32>, @location(5) fog_pos: vec2<f32>, @location(6) @interpolate(flat) fog_kind: f32, @location(7) @interpolate(flat) vertical: vec3<f32> };
struct Fragment { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
fn quad_corner(index: u32) -> vec2<bool> {
    let corner = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u)[index];
    return vec2<bool>(corner == 1u || corner == 2u, corner == 2u || corner == 3u);
}
@vertex fn vs_overlay(v: OverlayInput, @builtin(vertex_index) index: u32) -> Output {
    let corner = quad_corner(index);
    let position = select(v.rect.xy, v.rect.zw, corner);
    var o: Output;
    let p = (position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.uv = select(v.uv.xy, v.uv.zw, corner);
    o.opacity = 1.0; o.tint = vec3<f32>(1.0); o.lighting = vec4<f32>(1.0);
    return o;
}
struct InstanceInput {
    @location(0) rect: vec4<f32>,
    @location(1) anchor: vec2<f32>,
    @location(2) fog: vec3<f32>,
    @location(3) depth_opacity: vec2<f32>,
    @location(4) tint: vec3<f32>,
    @location(5) lighting: vec4<f32>,
    @location(6) vertical: vec3<f32>,
};
@vertex fn vs_instance(v: InstanceInput, @builtin(vertex_index) index: u32) -> Output {
    let corner = quad_corner(index);
    let position = select(v.rect.xy, v.rect.zw, corner);
    var o: Output;
    let p = (position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
    o.uv = select(vec2<f32>(0.0), vec2<f32>(1.0), corner);
    o.depth = v.depth_opacity.x;
    o.opacity = clamp(v.depth_opacity.y, 0.0, 1.0);
    o.tint = clamp(v.tint, vec3<f32>(0.0), vec3<f32>(1.0));
    o.lighting = clamp(v.lighting, vec4<f32>(0.0), vec4<f32>(2.0));
    let dx = (position.x - v.anchor.x) / __HALF_WIDTH__;
    let dy = (position.y - v.anchor.y) / __HALF_HEIGHT__;
    o.fog_pos = v.fog.xy + vec2<f32>(dx + dy, dy - dx) * 0.5;
    o.fog_kind = v.fog.z; o.vertical = v.vertical;
    return o;
}
fn sample_sprite(v: Output) -> Fragment {
    var o: Fragment;
    // The same texel must own both alpha and depth, including UV ties at fractional zoom.
    let dims = textureDimensions(depth_picture);
    let at = clamp(vec2<i32>(v.uv * vec2<f32>(dims)), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
    o.color = textureLoad(picture, at, 0);
    // Voxel masks have a transparent guard texel. Interpolate only coverage:
    // palette artwork and the TMP depth plane remain point sampled.
    if (v.vertical.z < 0.0) {
        let coord = v.uv * vec2<f32>(dims) - 0.5;
        let base = vec2<i32>(floor(coord));
        let weight = fract(coord);
        let last = vec2<i32>(dims) - 1;
        let lo = max(base, vec2<i32>(0));
        let hi = min(base + 1, last);
        o.color.a = mix(
            mix(textureLoad(picture, lo, 0).a, textureLoad(picture, vec2<i32>(hi.x,lo.y), 0).a, weight.x),
            mix(textureLoad(picture, vec2<i32>(lo.x,hi.y), 0).a, textureLoad(picture, hi, 0).a, weight.x),
            weight.y);
    }
    o.color.a *= v.opacity;
    if (o.color.a <= 0.0) { discard; }
    o.color = vec4<f32>(world_light(o.color.rgb, v.lighting.rgb * v.lighting.a) * v.tint, o.color.a);
    // Visibility is explicit. An unexplored anchor cannot exempt a whole building.
    if (v.fog_kind > 0.0) {
        o.color = fog_ground(o.color, v.fog_pos, v.position.xy);
    }
    var local = textureLoad(depth_picture, at, 0).r;
    if (v.vertical.z < 0.0) {
        // Match the terrain raster's integer world row even at fractional zoom.
        let row = (v.position.y - camera.size.y * 0.5) / camera.center_zoom.z + camera.center_zoom.y;
        local = floor(row) - v.vertical.y + 1.5;
    } else if (v.vertical.z > 0.5) {
        let row = v.vertical.x + f32(at.y);
        let own_bottom = v.vertical.x + f32(dims.y) - 1.0;
        let shared_bottom = v.vertical.y;
        local += (shared_bottom - floor((shared_bottom - row) / 3.0))
               - (own_bottom - floor((own_bottom - row) / 3.0));
    }
    o.depth = clamp(1.0 - (v.depth + local - camera.size.z) * camera.size.w, 0.0, 1.0);
    return o;
}
@fragment fn fs_main(v: Output) -> Fragment {
    return sample_sprite(v);
}
@fragment fn fs_darken(v: Output) -> Fragment {
    // A shadow is an observation of its receiving cell, even when its owner
    // remains authorized in unexplored terrain. Never mark the shroud itself.
    if (fog_uniform.options.x != 0u && v.fog_kind > 0.0 && fog_state(vec2<i32>(floor(v.fog_pos))) == 0u) { discard; }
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
struct OverlayInstance {
    rect: [f32; 4],
    uv: [f32; 4],
}

/// One world sprite; screen bounds and anchor are precomputed on the CPU.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WorldInstance {
    rect: [f32; 4],
    anchor: [f32; 2],
    fog: [f32; 3],
    depth_opacity: [f32; 2],
    tint: [f32; 3],
    lighting: [f32; 4],
    vertical: [f32; 3],
}

struct Prepared {
    index: usize,
    material: usize,
    transparent: bool,
    writes_depth: bool,
    layer: u16,
    order: f32,
    facing_order: i8,
}

struct Batch {
    material: usize,
    range: std::ops::Range<u32>,
    transparent: bool,
    writes_depth: bool,
}

pub(super) struct Sprites {
    layout: wgpu::BindGroupLayout,
    opaque: wgpu::RenderPipeline,
    opaque_mobile: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    darken: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    materials: Materials,
    #[cfg(feature = "app")]
    voxels: voxel::Cache,
    overlay_cache: Materials,
    buffer: wgpu::Buffer,
    capacity: u64,
    world_instances: Vec<WorldInstance>,
    #[cfg(test)]
    world_upload_bytes: usize,
    batches: Vec<Batch>,
    terrain_batches: usize,
    overlay_buffer: wgpu::Buffer,
    overlay_capacity: u64,
    prepared: Vec<Prepared>,
    overlay_instances: Vec<OverlayInstance>,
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

    /// Read the completed preparation result; no counters are added to the hot loop.
    pub(super) fn admission_counts(&self) -> (usize, usize, usize) {
        let (mut opaque, mut transparent) = (0, 0);
        for batch in &self.batches {
            let count = (batch.range.end - batch.range.start) as usize;
            if batch.transparent {
                transparent += count;
            } else {
                opaque += count;
            }
        }
        (opaque, transparent, self.materials.entries.len())
    }

    #[cfg(test)]
    pub(super) fn world_upload_bytes(&self) -> usize {
        self.world_upload_bytes
    }

    pub(super) fn new(
        device: &wgpu::Device,
        camera: &wgpu::BindGroupLayout,
        fog: &wgpu::BindGroupLayout,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite layout"),
            bind_group_layouts: &[Some(camera), Some(&layout), Some(fog)],
            immediate_size: 0,
        });
        let shader_source = SHADER
            .replace("__HALF_WIDTH__", &format!("{:?}", crate::HALF_WIDTH))
            .replace("__HALF_HEIGHT__", &format!("{:?}", crate::HALF_HEIGHT));
        let shader_source = if format.is_srgb() {
            shader_source
        } else {
            shader_source.replace("0.21404114", "0.5")
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite shader"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{shader_source}{}{}",
                    super::fog::SHADER,
                    super::light::SHADER
                )
                .into(),
            ),
        });
        let overlay_attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let world_attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Float32x3, 3 => Float32x2, 4 => Float32x3, 5 => Float32x4, 6 => Float32x3];
        let pipeline = |write, compare, darken, overlay, replace| {
            let vertex_layout = if overlay {
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<OverlayInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &overlay_attributes,
                }
            } else {
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &world_attributes,
                }
            };
            let blend = if darken {
                wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::Src,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }
            } else {
                wgpu::BlendState::ALPHA_BLENDING
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sprite"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if overlay { "vs_overlay" } else { "vs_instance" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex_layout)],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if darken { "fs_darken" } else { "fs_main" }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: if replace { None } else { Some(blend) },
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(depth_state(write, compare)),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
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
            opaque: pipeline(true, wgpu::CompareFunction::LessEqual, false, false, false),
            opaque_mobile: pipeline(false, wgpu::CompareFunction::LessEqual, false, false, true),
            transparent: pipeline(false, wgpu::CompareFunction::LessEqual, false, false, false),
            darken: pipeline(false, wgpu::CompareFunction::LessEqual, true, false, false),
            overlay: pipeline(false, wgpu::CompareFunction::Always, false, true, false),
            materials: Materials::default(),
            #[cfg(feature = "app")]
            voxels: voxel::Cache::default(),
            overlay_cache: Materials::default(),
            buffer,
            capacity,
            world_instances: Vec::new(),
            #[cfg(test)]
            world_upload_bytes: 0,
            batches: Vec::new(),
            terrain_batches: 0,
            overlay_buffer,
            overlay_capacity: capacity,
            prepared: Vec::new(),
            overlay_instances: Vec::new(),
            warned_world_limit: false,
            warned_world_material: false,
            warned_overlay_limit: false,
            warned_overlay_material: false,
        }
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
        let max = device.limits().max_texture_dimension_2d;
        let loaded = scene.instances.iter().try_for_each(|item| {
            if item.frame.width > max || item.frame.height > max {
                return Err("sprite texture exceeds device dimension limit".into());
            }
            next.prepare(item, |frame| {
                Self::material(device, queue, &self.layout, frame)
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
        depth_stride: f32,
    ) -> Result<(), Box<dyn Error>> {
        // Preserve the historical 384-byte-per-sprite admission limit on constrained devices.
        let max_instances = (device.limits().max_buffer_size / 384) as usize;
        let instance_count = scene.instances.len().min(max_instances);
        if instance_count < scene.instances.len() && !self.warned_world_limit {
            eprintln!(
                "world sprites exceeded the GPU buffer limit; remaining sprites were omitted"
            );
            self.warned_world_limit = true;
        } else if instance_count == scene.instances.len() {
            self.warned_world_limit = false;
        }
        super::buffer_limit::bytes_for::<[u8; 384]>(
            instance_count,
            device.limits().max_buffer_size,
        )?;
        self.batches.clear();
        self.terrain_batches = 0;
        self.world_instances.clear();
        self.world_instances.reserve(instance_count);
        self.prepared.clear();
        self.prepared.reserve(instance_count);
        let references = crate::sprite::depth::References::new(scene);
        let layout = &self.layout;
        let mut material_failure = false;
        self.materials.begin_frame(
            scene
                .instances
                .iter()
                .take(instance_count)
                .filter(|item| item.opacity > 0.0)
                .map(|item| &item.frame),
        );
        let max = device.limits().max_texture_dimension_2d;
        for (index, item) in scene.instances.iter().take(instance_count).enumerate() {
            let prepared = if item.frame.width > max || item.frame.height > max {
                Err("sprite texture exceeds device dimension limit".into())
            } else {
                self.materials.prepare(item, |frame| {
                    Self::upload(device, queue, layout, frame, |_frame, _color, _depth| {
                        #[cfg(feature = "app")]
                        if let Some(image) = _frame.voxel_request() {
                            return self.voxels.enqueue(device, queue, image, _color, _depth);
                        }
                        false
                    })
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
            let writes = !transparent && item.frame.writes_depth();
            let sort_key = if writes {
                item.frame.sort_adjust()
            } else {
                references.sort_key(item, mode)
            };
            self.prepared.push(Prepared {
                index,
                material: key,
                transparent,
                writes_depth: writes,
                // Terrain decals precede depth writers, then painters. Compute
                // this prefix once per sprite, not once per sort comparison.
                layer: u16::from_be_bytes([
                    if item.frame.terrain_darken() {
                        0
                    } else if writes {
                        1
                    } else {
                        2
                    },
                    item.band as u8,
                ]),
                order: sort_key,
                facing_order: item.frame.facing_order,
            });
        }
        if !material_failure {
            self.warned_world_material = false;
        }
        // Original index makes this a total order, including equal-depth attachments.
        self.prepared.sort_unstable_by(|a, b| {
            a.layer
                .cmp(&b.layer)
                .then_with(|| a.order.total_cmp(&b.order))
                .then_with(|| a.facing_order.cmp(&b.facing_order))
                .then_with(|| a.index.cmp(&b.index))
        });
        for &Prepared {
            index,
            material: key,
            transparent,
            writes_depth,
            ..
        } in &self.prepared
        {
            let item = &scene.instances[index];
            let position = crate::project(item.position[0], item.position[1], item.position[2]);
            let min = [
                position[0] + item.frame.offset_x as f32,
                position[1] + item.frame.offset_y as f32,
            ];
            let max = [
                min[0] + item.frame.width as f32,
                min[1] + item.frame.height as f32,
            ];
            let kind = if item.ignore_fog { 0.0 } else { 1.0 };
            let start = self.world_instances.len() as u32;
            self.world_instances.push(WorldInstance {
                rect: [min[0], min[1], max[0], max[1]],
                anchor: position,
                fog: [item.position[0], item.position[1], kind],
                depth_opacity: [
                    mode.at(item.position)
                        + item.depth_offset
                        + item.band as u8 as f32 * depth_stride,
                    item.opacity,
                ],
                tint: if item.frame.unlit { [1.; 3] } else { item.tint },
                lighting: if item.frame.unlit {
                    [1.; 4]
                } else {
                    item.lighting
                },
                vertical: if item.frame.projected_shadow() {
                    [0., position[1], -1.]
                } else {
                    [
                        item.frame.offset_y as f32,
                        references.bottom(item),
                        if item.frame.vertical_depth() {
                            1.0
                        } else {
                            0.0
                        },
                    ]
                },
            });
            if let Some(last) = self.batches.last_mut().filter(|last| {
                last.material == key
                    && last.transparent == transparent
                    && last.writes_depth == writes_depth
                    && last.range.end == start
            }) {
                last.range.end = self.world_instances.len() as u32;
            } else {
                self.batches.push(Batch {
                    material: key,
                    range: start..self.world_instances.len() as u32,
                    transparent,
                    writes_depth,
                });
            }
        }
        self.terrain_batches = self.batches.partition_point(|batch| {
            self.materials.entries[&batch.material]
                .frame
                .terrain_darken()
        });
        let data = bytemuck::cast_slice(&self.world_instances);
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
        #[cfg(test)]
        {
            self.world_upload_bytes = data.len();
        }
        if !data.is_empty() {
            queue.write_buffer(&self.buffer, 0, data);
        }
        Ok(())
    }

    #[cfg(feature = "app")]
    pub(super) fn warm_voxels(&self, device: &wgpu::Device) {
        self.voxels.warm(device);
    }

    #[cfg(feature = "app")]
    pub(super) fn encode_voxels(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        self.voxels.encode(queue, encoder);
    }

    fn material(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        frame: Arc<SpriteFrame>,
    ) -> Material {
        Self::upload(device, queue, layout, frame, |_, _, _| false)
    }
    fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        frame: Arc<SpriteFrame>,
        generate: impl FnOnce(&SpriteFrame, &wgpu::Texture, &wgpu::Texture) -> bool,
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
        if !generate(&frame, &color, &depth) {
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
            upload(&color, frame.rgba());
            let local: Vec<f32> = frame
                .depth()
                .iter()
                .map(|&z| if z.is_finite() { z } else { 0.0 })
                .collect();
            upload(&depth, bytemuck::cast_slice(&local));
        }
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
            } else if !batch.writes_depth && !batch.transparent {
                &self.opaque_mobile
            } else if !batch.writes_depth {
                &self.transparent
            } else {
                &self.opaque
            });
            pass.set_bind_group(1, &material.bind_group, &[]);
            pass.draw(0..6, batch.range.clone());
        }
    }
}

#[cfg(test)]
mod tests;
