// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! wgpu presentation of cached terrain and ordered entity geometry.
mod buffer_limit;
mod draw;
mod fog;
mod fxaa;
mod light;
mod offscreen;
#[cfg(test)]
pub(crate) use offscreen::TestRenderer;
#[cfg(test)]
mod scissor_tests;
mod sprite;
mod terrain;
#[cfg(feature = "app")]
pub(crate) use terrain::ShorePhase;
pub(crate) use terrain::TerrainPhase;
mod wave;
use crate::{
    Camera,
    geometry::{CacheStats, Draw, Geometry, StaticGeometry, Vertex},
};
#[cfg(test)]
use draw::scissor;
use draw::{DrawResources, draw_geometry};
#[cfg(test)]
pub(crate) use offscreen::profile_offscreen_cycle;
#[cfg(test)]
pub(crate) use offscreen::profile_offscreen_fog_changes;
#[cfg(feature = "app")]
pub(crate) use offscreen::render_offscreen_cycle;
pub use offscreen::{
    OffscreenDrawCalls, OffscreenProfile, OffscreenSpriteCounts, profile_offscreen,
    render_offscreen,
};
use std::{error::Error, sync::Arc};
use wgpu::util::DeviceExt;
use winit::{event_loop::OwnedDisplayHandle, window::Window};

const SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct Input { @location(0) position: vec2<f32>, @location(1) color: vec4<f32>, @location(2) depth: f32 };
struct Output { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32> };
@vertex fn vs_main(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    let z = clamp(1.0 - (v.depth - camera.size.z) * camera.size.w, 0.0, 1.0);
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, z, 1.0);
    o.color = v.color; return o;
}
fn shade(v:Output)->vec4<f32>{return v.color;}
fn world_tag(v:Output)->f32{return 0.;}
"#;

pub struct Gpu {
    instance: wgpu::Instance,
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: fxaa::Pipeline,
    marker_pipeline: fxaa::Pipeline,
    ground_pipeline: fxaa::Pipeline,
    effect_pipeline: fxaa::Pipeline,
    fog_effect_pipeline: fxaa::Pipeline,
    buffer: wgpu::Buffer,
    capacity: u64,
    terrain_buffer: wgpu::Buffer,
    terrain_fog_buffer: wgpu::Buffer,
    marker_buffer: wgpu::Buffer,
    marker_capacity: u64,
    fog: fog::FogGpu,
    terrain_texture: Option<terrain::TexturedTerrain>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    camera_layout: wgpu::BindGroupLayout,
    refraction: Option<wave::Cache>,
    depth_view: wgpu::TextureView,
    sprites: sprite::Sprites,
    warned_dynamic_limit: bool,
}

impl Gpu {
    /// Update only a tiny uniform; terrain atlas and geometry stay resident.
    #[cfg(feature = "app")]
    pub(crate) fn update_terrain_animation(&self, cycle: Option<TerrainPhase>) {
        if let Some(terrain) = &self.terrain_texture {
            terrain.set_cycle(&self.queue, cycle);
        }
    }
    #[cfg(feature = "app")]
    pub(crate) fn terrain_cycle(&self) -> Option<TerrainPhase> {
        self.terrain_texture
            .as_ref()
            .and_then(terrain::TexturedTerrain::cycle)
    }
    /// Re-upload the existing terrain vertex buffer after lighting inputs change.
    pub fn update_terrain_lighting(
        &self,
        terrain: &StaticGeometry,
        ranges: &[std::ops::Range<usize>],
    ) {
        if let Some(texture) = &self.terrain_texture {
            for range in ranges {
                let bytes = bytemuck::cast_slice(&terrain.texture_vertices()[range.clone()]);
                self.queue.write_buffer(
                    &texture.buffer,
                    (range.start * std::mem::size_of::<crate::geometry::TextureVertex>()) as u64,
                    bytes,
                );
            }
        } else {
            for range in ranges {
                let bytes = bytemuck::cast_slice(&terrain.vertices()[range.clone()]);
                self.queue.write_buffer(
                    &self.terrain_buffer,
                    (range.start * std::mem::size_of::<Vertex>()) as u64,
                    bytes,
                );
            }
        }
    }
    /// Whether the most recently submitted frame omitted primitives due to device limits.
    pub fn presentation_degraded(&self) -> bool {
        self.warned_dynamic_limit || self.sprites.degraded()
    }

    pub async fn new(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        terrain: &StaticGeometry,
        stats: &CacheStats,
    ) -> Result<Self, Box<dyn Error>> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(display),
        ));
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        let (device, queue) = adapter.request_device(&device_descriptor()).await?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface has no supported format")?;
        surface.configure(&device, &config);
        let (camera_buffer, camera_layout, camera_bind_group) = camera_bindings(&device);
        let fog = fog::FogGpu::new(&device, &queue, config.format);
        let terrain_texture = terrain::TexturedTerrain::new(
            &device,
            &queue,
            &camera_layout,
            &fog.layout,
            config.format,
            terrain,
        )?;
        let terrain_fog_buffer = fog_coordinate_buffer(&device, terrain);
        let terrain_bytes = if terrain_texture.is_some() {
            &[][..]
        } else {
            bytemuck::cast_slice(terrain.vertices())
        };
        buffer_limit::capacity(
            terrain_bytes.len() as u64,
            0,
            device.limits().max_buffer_size,
        )?;
        let terrain_buffer = if terrain_bytes.is_empty() {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain"),
                size: 4,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        } else {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain"),
                contents: terrain_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            })
        };
        if terrain.terrain_vertex_count() != 0 {
            stats.uploaded();
        }
        let pipeline = colored_pipeline(
            &device,
            &camera_layout,
            config.format,
            false,
            wgpu::CompareFunction::Always,
            None,
            false,
        );
        let ground_pipeline = colored_pipeline(
            &device,
            &camera_layout,
            config.format,
            true,
            wgpu::CompareFunction::LessEqual,
            Some(&fog.layout),
            false,
        );
        let effect_pipeline = colored_pipeline(
            &device,
            &camera_layout,
            config.format,
            false,
            wgpu::CompareFunction::LessEqual,
            None,
            false,
        );
        let marker_pipeline = colored_pipeline(
            &device,
            &camera_layout,
            config.format,
            false,
            wgpu::CompareFunction::Always,
            Some(&fog.layout),
            true,
        );
        let fog_effect_pipeline = colored_pipeline(
            &device,
            &camera_layout,
            config.format,
            false,
            wgpu::CompareFunction::LessEqual,
            Some(&fog.layout),
            true,
        );
        let depth_view = depth_view(&device, config.width, config.height);
        let sprites = sprite::Sprites::new(&device, &camera_layout, &fog.layout, config.format);
        #[cfg(feature = "app")]
        sprites.warm_voxels(&device);
        let capacity = 256;
        let marker_capacity = 256;
        let marker_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dynamic fog coordinates"),
            size: marker_capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("geometry"),
            size: capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            marker_pipeline,
            ground_pipeline,
            effect_pipeline,
            fog_effect_pipeline,
            buffer,
            capacity,
            terrain_buffer,
            terrain_fog_buffer,
            marker_buffer,
            marker_capacity,
            fog,
            terrain_texture,
            camera_buffer,
            camera_layout,
            refraction: None,
            camera_bind_group,
            depth_view,
            sprites,
            warned_dynamic_limit: false,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = depth_view(&self.device, width, height);
    }

    pub fn replace_sprite_materials(
        &mut self,
        scene: &crate::sprite::SpriteScene,
    ) -> Result<(), Box<dyn Error>> {
        self.sprites
            .replace_materials(&self.device, &self.queue, scene)
    }

    pub fn render(&mut self, camera: &Camera, geometry: &Geometry) -> Result<(), Box<dyn Error>> {
        self.render_presented(camera, geometry).map(|_| ())
    }

    /// Reports whether this geometry reached the surface.
    pub fn render_presented(
        &mut self,
        camera: &Camera,
        geometry: &Geometry,
    ) -> Result<bool, Box<dyn Error>> {
        let max_vertices =
            (self.device.limits().max_buffer_size / std::mem::size_of::<Vertex>() as u64) as usize;
        let limited;
        let geometry = if geometry.vertices.len() > max_vertices {
            let (bounded, truncated) = geometry.bounded_vertices(max_vertices);
            if truncated && !self.warned_dynamic_limit {
                eprintln!(
                    "world geometry exceeded the GPU buffer limit; retained HUD and bounded world triangles"
                );
                self.warned_dynamic_limit = true;
            }
            limited = bounded;
            &limited
        } else {
            self.warned_dynamic_limit = false;
            geometry
        };
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("surface validation failed".into());
            }
        };
        let uniform = geometry.camera_uniform(camera);
        self.fog.update(
            &self.device,
            &self.queue,
            geometry.fog.as_ref(),
            &geometry.light_stamps,
            self.terrain_texture.as_ref().map(|_| camera),
        )?;
        if geometry.needs_markers() {
            let coordinates = marker_coordinates(geometry);
            let bytes = bytemuck::cast_slice(&coordinates);
            if bytes.len() as u64 > self.marker_capacity {
                self.marker_capacity = buffer_limit::capacity(
                    bytes.len() as u64,
                    self.marker_capacity,
                    self.device.limits().max_buffer_size,
                )?;
                self.marker_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("dynamic fog coordinates"),
                    size: self.marker_capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if !bytes.is_empty() {
                self.queue.write_buffer(&self.marker_buffer, 0, bytes);
            }
        }
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&uniform));
        let bytes = bytemuck::cast_slice(&geometry.vertices);
        if bytes.len() as u64 > self.capacity {
            self.capacity = buffer_limit::capacity(
                bytes.len() as u64,
                self.capacity,
                self.device.limits().max_buffer_size,
            )?;
            self.buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("geometry"),
                size: self.capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.buffer, 0, bytes);
        }
        self.sprites.prepare(
            &self.device,
            &self.queue,
            geometry.sprites,
            geometry.depth_mode,
            geometry.depth_stride(),
        )?;
        self.sprites
            .prepare_overlays(&self.device, &self.queue, geometry)?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        #[cfg(feature = "app")]
        self.sprites.encode_voxels(&self.queue, &mut encoder);
        {
            draw_geometry(
                &mut encoder,
                wave::Target {
                    device: &self.device,
                    queue: &self.queue,
                    format: self.config.format,
                    view: &view,
                    depth: &self.depth_view,
                    clear: wgpu::Color::BLACK,
                    camera_layout: &self.camera_layout,
                    fog_layout: &self.fog.layout,
                    cache: &mut self.refraction,
                },
                geometry,
                DrawResources {
                    pipeline: &self.pipeline,
                    marker_pipeline: &self.marker_pipeline,
                    marker_buffer: &self.marker_buffer,
                    ground_pipeline: &self.ground_pipeline,
                    effect_pipeline: &self.effect_pipeline,
                    fog_effect_pipeline: &self.fog_effect_pipeline,
                    camera: &self.camera_bind_group,
                    terrain_buffer: &self.terrain_buffer,
                    terrain_fog_buffer: &self.terrain_fog_buffer,
                    fog: &self.fog.bind,
                    projection: &mut self.fog.projection,
                    terrain_texture: self.terrain_texture.as_ref(),
                    dynamic_buffer: &self.buffer,
                    sprites: &self.sprites,
                    extent: [self.config.width, self.config.height],
                },
            );
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        Ok(true)
    }
}

fn camera_bindings(
    device: &wgpu::Device,
) -> (wgpu::Buffer, wgpu::BindGroupLayout, wgpu::BindGroup) {
    let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera uniform"),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera"),
        layout: &camera_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: camera_buffer.as_entire_binding(),
        }],
    });
    (camera_buffer, camera_layout, camera_bind_group)
}

fn depth_state(write: bool, compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth32Float,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

fn depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("scene depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

const COLOR_OUTPUT: &str = r#"
struct TaggedColor{ @location(0) color:vec4<f32>, @location(1) tag:f32, };
@fragment fn fs_main(v:Output)->@location(0) vec4<f32>{return shade(v);}
@fragment fn fs_masked(v:Output)->TaggedColor{
    let color=shade(v);
    if(color.a<=0. && all(color.rgb==vec3<f32>(0.))){discard;}
    return TaggedColor(color,world_tag(v));
}
"#;

fn colored_pipeline(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    write_depth: bool,
    compare: wgpu::CompareFunction,
    fog_layout: Option<&wgpu::BindGroupLayout>,
    marker: bool,
) -> fxaa::Pipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("colored geometry"),
        source: wgpu::ShaderSource::Wgsl(if fog_layout.is_some() {
            format!(
                "{}{}{}{COLOR_OUTPUT}",
                if marker {
                    fog::MARKER_SHADER
                } else {
                    fog::GROUND_SHADER
                },
                fog::SHADER,
                light::SHADER
            )
            .into()
        } else {
            format!("{SHADER}{COLOR_OUTPUT}").into()
        }),
    });
    let empty_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("unused colored group"),
        entries: &[],
    });
    let bindings = if let Some(fog) = fog_layout {
        vec![Some(camera_layout), Some(&empty_layout), Some(fog)]
    } else {
        vec![Some(camera_layout)]
    };
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &bindings,
        immediate_size: 0,
    });
    let vertex_attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Float32];
    let fog_attributes = if marker {
        wgpu::vertex_attr_array![3 => Float32x3]
    } else {
        wgpu::vertex_attr_array![3 => Float32x2]
    };
    let mut vertex_layouts = vec![Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &vertex_attributes,
    })];
    if fog_layout.is_some() {
        vertex_layouts.push(Some(wgpu::VertexBufferLayout {
            array_stride: if marker { 12 } else { 16 },
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &fog_attributes,
        }));
    }
    fxaa::Pipeline::new(compare != wgpu::CompareFunction::Always, |masked| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("colored geometry"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &vertex_layouts,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if masked { "fs_masked" } else { "fs_main" }),
                compilation_options: Default::default(),
                targets: &fxaa::targets(
                    wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(if marker {
                            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING
                        } else {
                            wgpu::BlendState::ALPHA_BLENDING
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    },
                    masked,
                ),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(write_depth, compare)),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    })
}

fn fog_coordinate_buffer(device: &wgpu::Device, terrain: &StaticGeometry) -> wgpu::Buffer {
    let bytes = bytemuck::cast_slice(terrain.fog_coordinates());
    if bytes.is_empty() {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain fog coordinates"),
            size: 16,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        })
    } else {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain fog coordinates"),
            contents: bytes,
            usage: wgpu::BufferUsages::VERTEX,
        })
    }
}

fn marker_coordinates(geometry: &Geometry<'_>) -> Vec<[f32; 3]> {
    let mut coordinates = vec![[0.0; 3]; geometry.vertices.len()];
    let len = coordinates.len().min(geometry.fog_markers.len());
    coordinates[..len].copy_from_slice(&geometry.fog_markers[..len]);
    coordinates
}

fn device_descriptor() -> wgpu::DeviceDescriptor<'static> {
    // The VXL working set is bounded, while new small colour/depth pairs
    // arrive incrementally. Prefer smaller device allocations to avoid
    // stalls when the sprite cache crosses a heap boundary during play.
    wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }
}
