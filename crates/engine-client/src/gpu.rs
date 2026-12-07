// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! wgpu presentation of cached terrain and ordered entity geometry.
mod buffer_limit;
mod fog;
mod offscreen;
#[cfg(test)]
mod scissor_tests;
mod sprite;
mod terrain;
use crate::{
    Camera,
    geometry::{CacheStats, Draw, Geometry, StaticGeometry, Vertex},
};
#[cfg(test)]
pub(crate) use offscreen::profile_offscreen_fog_changes;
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
@fragment fn fs_main(v: Output) -> @location(0) vec4<f32> { return v.color; }
"#;

pub struct Gpu {
    instance: wgpu::Instance,
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    marker_pipeline: wgpu::RenderPipeline,
    ground_pipeline: wgpu::RenderPipeline,
    effect_pipeline: wgpu::RenderPipeline,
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
    depth_view: wgpu::TextureView,
    sprites: sprite::Sprites,
    warned_dynamic_limit: bool,
}

impl Gpu {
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
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await?;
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
        let depth_view = depth_view(&device, config.width, config.height);
        let sprites = sprite::Sprites::new(&device, &camera_layout, &fog.layout, config.format);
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
            buffer,
            capacity,
            terrain_buffer,
            terrain_fog_buffer,
            marker_buffer,
            marker_capacity,
            fog,
            terrain_texture,
            camera_buffer,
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
        let uniform = [
            camera.center[0],
            camera.center[1],
            camera.zoom,
            0.0,
            camera.size[0],
            camera.size[1],
            geometry.depth_range[0] - 1.0,
            1.0 / (geometry.depth_range[1] - geometry.depth_range[0] + 2.0).max(1.0),
        ];
        self.fog
            .update(&self.device, &self.queue, geometry.fog.as_ref())?;
        if geometry.fog.is_some() {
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
        )?;
        self.sprites
            .prepare_overlays(&self.device, &self.queue, &geometry.textures)?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.035,
                            g: 0.045,
                            b: 0.055,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw_geometry(
                &mut pass,
                geometry,
                DrawResources {
                    pipeline: &self.pipeline,
                    marker_pipeline: &self.marker_pipeline,
                    marker_buffer: &self.marker_buffer,
                    ground_pipeline: &self.ground_pipeline,
                    effect_pipeline: &self.effect_pipeline,
                    camera: &self.camera_bind_group,
                    terrain_buffer: &self.terrain_buffer,
                    terrain_fog_buffer: &self.terrain_fog_buffer,
                    fog: &self.fog.bind,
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

struct DrawResources<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    marker_pipeline: &'a wgpu::RenderPipeline,
    marker_buffer: &'a wgpu::Buffer,
    ground_pipeline: &'a wgpu::RenderPipeline,
    effect_pipeline: &'a wgpu::RenderPipeline,
    camera: &'a wgpu::BindGroup,
    terrain_buffer: &'a wgpu::Buffer,
    terrain_fog_buffer: &'a wgpu::Buffer,
    fog: &'a wgpu::BindGroup,
    terrain_texture: Option<&'a terrain::TexturedTerrain>,
    dynamic_buffer: &'a wgpu::Buffer,
    sprites: &'a sprite::Sprites,
    extent: [u32; 2],
}

fn scissor(rect: [f32; 4], extent: [u32; 2]) -> Option<[u32; 4]> {
    if rect.iter().any(|value| !value.is_finite()) || extent.contains(&0) {
        return None;
    }
    let x0 = rect[0].ceil().clamp(0.0, extent[0] as f32) as u32;
    let y0 = rect[1].ceil().clamp(0.0, extent[1] as f32) as u32;
    let x1 = rect[2].floor().clamp(0.0, extent[0] as f32) as u32;
    let y1 = rect[3].floor().clamp(0.0, extent[1] as f32) as u32;
    if x0 >= x1 || y0 >= y1 {
        None
    } else {
        Some([x0, y0, x1 - x0, y1 - y0])
    }
}

fn draw_geometry(
    pass: &mut wgpu::RenderPass<'_>,
    geometry: &Geometry,
    resources: DrawResources<'_>,
) {
    let DrawResources {
        pipeline,
        marker_pipeline,
        marker_buffer,
        ground_pipeline,
        effect_pipeline,
        camera,
        terrain_buffer,
        terrain_fog_buffer,
        fog,
        terrain_texture,
        dynamic_buffer,
        sprites,
        extent,
    } = resources;
    pass.set_bind_group(0, camera, &[]);
    pass.set_bind_group(2, fog, &[]);
    let (clip, end) = geometry.world_clip.unwrap_or((
        [0.0, 0.0, extent[0] as f32, extent[1] as f32],
        geometry.commands.len(),
    ));
    let (world, overlay) = geometry.commands.split_at(end.min(geometry.commands.len()));
    if let Some([x, y, width, height]) = scissor(clip, extent) {
        pass.set_scissor_rect(x, y, width, height);
        for command in world {
            if let Draw::Terrain(range) = command {
                if let Some(terrain) = terrain_texture {
                    pass.set_pipeline(&terrain.pipeline);
                    pass.set_bind_group(1, &terrain.bind_group, &[]);
                    pass.set_vertex_buffer(0, terrain.buffer.slice(..));
                } else {
                    pass.set_pipeline(ground_pipeline);
                    pass.set_vertex_buffer(0, terrain_buffer.slice(..));
                }
                pass.set_vertex_buffer(1, terrain_fog_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
        }
        for command in world {
            if let Draw::SurfaceEffect(range) = command {
                pass.set_pipeline(effect_pipeline);
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
        }
        sprites.draw_terrain_shadows(pass, camera);
        sprites.draw(pass, camera);
        draw_dynamic(
            pass,
            world,
            DynamicResources {
                pipeline,
                effect_pipeline,
                camera,
                dynamic_buffer,
                sprites,
                world_fog: geometry
                    .fog
                    .as_ref()
                    .map(|_| (marker_pipeline, marker_buffer)),
                fog,
            },
        );
    }
    pass.set_scissor_rect(0, 0, extent[0], extent[1]);
    draw_dynamic(
        pass,
        overlay,
        DynamicResources {
            pipeline,
            effect_pipeline,
            camera,
            dynamic_buffer,
            sprites,
            world_fog: None,
            fog,
        },
    );
}

struct DynamicResources<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    effect_pipeline: &'a wgpu::RenderPipeline,
    camera: &'a wgpu::BindGroup,
    dynamic_buffer: &'a wgpu::Buffer,
    sprites: &'a sprite::Sprites,
    world_fog: Option<(&'a wgpu::RenderPipeline, &'a wgpu::Buffer)>,
    fog: &'a wgpu::BindGroup,
}
fn draw_dynamic(
    pass: &mut wgpu::RenderPass<'_>,
    commands: &[Draw],
    resources: DynamicResources<'_>,
) {
    let DynamicResources {
        pipeline,
        effect_pipeline,
        camera,
        dynamic_buffer,
        sprites,
        world_fog,
        fog,
    } = resources;
    for command in commands {
        match command {
            Draw::Terrain(_) | Draw::SurfaceEffect(_) => {}
            Draw::Dynamic(range) => {
                if let Some((fog_pipeline, coordinates)) = world_fog {
                    pass.set_pipeline(fog_pipeline);
                    pass.set_vertex_buffer(1, coordinates.slice(..));
                    pass.set_bind_group(2, fog, &[]);
                } else {
                    pass.set_pipeline(pipeline);
                }
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
            Draw::Effect(range) => {
                pass.set_pipeline(effect_pipeline);
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
            Draw::Texture(index) => sprites.draw_overlay(pass, camera, *index),
        }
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

fn colored_pipeline(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    write_depth: bool,
    compare: wgpu::CompareFunction,
    fog_layout: Option<&wgpu::BindGroupLayout>,
    marker: bool,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("colored geometry"),
        source: wgpu::ShaderSource::Wgsl(if fog_layout.is_some() {
            format!(
                "{}{}",
                if marker {
                    fog::MARKER_SHADER
                } else {
                    fog::GROUND_SHADER
                },
                fog::SHADER
            )
            .into()
        } else {
            SHADER.into()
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
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(depth_state(write_depth, compare)),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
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
