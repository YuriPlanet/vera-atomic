// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! wgpu presentation of cached terrain and ordered entity geometry.
mod offscreen;
mod terrain;
use crate::{
    Camera,
    geometry::{CacheStats, Draw, Geometry, StaticGeometry, Vertex},
};
pub use offscreen::render_offscreen;
use std::{error::Error, sync::Arc};
use wgpu::util::DeviceExt;
use winit::{event_loop::OwnedDisplayHandle, window::Window};

const SHADER: &str = r#"
struct Camera { center_zoom: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct Input { @location(0) position: vec2<f32>, @location(1) color: vec4<f32> };
struct Output { @builtin(position) position: vec4<f32>, @location(0) color: vec4<f32> };
@vertex fn vs_main(v: Input) -> Output {
    var o: Output;
    let p = (v.position - camera.center_zoom.xy) * camera.center_zoom.z;
    o.position = vec4<f32>(p.x * 2.0 / camera.size.x, -p.y * 2.0 / camera.size.y, 0.0, 1.0);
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
    buffer: wgpu::Buffer,
    capacity: u64,
    terrain_buffer: wgpu::Buffer,
    terrain_texture: Option<terrain::TexturedTerrain>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
}

impl Gpu {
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
        let terrain_texture =
            terrain::TexturedTerrain::new(&device, &queue, &camera_layout, config.format, terrain)?;
        let terrain_bytes = if terrain_texture.is_some() {
            &[][..]
        } else {
            bytemuck::cast_slice(terrain.vertices())
        };
        let terrain_buffer = if terrain_bytes.is_empty() {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain"),
                size: 4,
                usage: wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            })
        } else {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain"),
                contents: terrain_bytes,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        if terrain.terrain_vertex_count() != 0 {
            stats.uploaded();
        }
        let pipeline = colored_pipeline(&device, &camera_layout, config.format);
        let capacity = 256;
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
            buffer,
            capacity,
            terrain_buffer,
            terrain_texture,
            camera_buffer,
            camera_bind_group,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn render(&mut self, camera: &Camera, geometry: &Geometry) -> Result<(), Box<dyn Error>> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface = self.instance.create_surface(self.window.clone())?;
                self.surface.configure(&self.device, &self.config);
                return Ok(());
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
            0.0,
            0.0,
        ];
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&uniform));
        let bytes = bytemuck::cast_slice(&geometry.vertices);
        if bytes.len() as u64 > self.capacity {
            self.capacity = (bytes.len() as u64).next_power_of_two();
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
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw_geometry(
                &mut pass,
                geometry,
                &self.pipeline,
                &self.camera_bind_group,
                &self.terrain_buffer,
                self.terrain_texture.as_ref(),
                &self.buffer,
            );
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        Ok(())
    }
}

fn draw_geometry(
    pass: &mut wgpu::RenderPass<'_>,
    geometry: &Geometry,
    pipeline: &wgpu::RenderPipeline,
    camera: &wgpu::BindGroup,
    terrain_buffer: &wgpu::Buffer,
    terrain_texture: Option<&terrain::TexturedTerrain>,
    dynamic_buffer: &wgpu::Buffer,
) {
    pass.set_bind_group(0, camera, &[]);
    for command in &geometry.commands {
        match command {
            Draw::Terrain(range) => {
                if let Some(terrain) = terrain_texture {
                    pass.set_pipeline(&terrain.pipeline);
                    pass.set_bind_group(1, &terrain.bind_group, &[]);
                    pass.set_vertex_buffer(0, terrain.buffer.slice(..));
                } else {
                    pass.set_pipeline(pipeline);
                    pass.set_vertex_buffer(0, terrain_buffer.slice(..));
                }
                pass.draw(range.clone(), 0..1);
            }
            Draw::Dynamic(range) => {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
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
            visibility: wgpu::ShaderStages::VERTEX,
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

fn colored_pipeline(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("colored geometry"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(camera_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("colored geometry"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
            })],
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
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}
