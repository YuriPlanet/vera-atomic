// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Render the normal ordered GPU pipeline to an image for offline verification.
use super::*;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "app"))]
mod cameo_tests;
#[cfg(test)]
mod lighting_tests;

/// Actual draw calls in the prepared geometry and sprite batches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OffscreenDrawCalls {
    pub terrain: usize,
    pub opaque_sprites: usize,
    pub transparent_sprites: usize,
    pub effects: usize,
    /// `Draw::Dynamic` includes overlays and other dynamic colored geometry.
    pub dynamic: usize,
    pub textures: usize,
}

/// A repeated offscreen render on one adapter, device and upload cache.
pub struct OffscreenProfile {
    pub adapter_name: String,
    pub backend: String,
    /// CPU wall time through completion of each GPU submission, not GPU timestamps.
    pub frame_times: Vec<Duration>,
    pub draw_calls: OffscreenDrawCalls,
    /// Counts from the actual prepared sprite batches after the final sample.
    pub sprite_counts: OffscreenSpriteCounts,
    /// Tightly packed top-to-bottom RGBA8, read back after the measured frames.
    pub rgba: Vec<u8>,
}

/// Prepared instances and resident world materials, independent of draw call counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OffscreenSpriteCounts {
    pub requested: usize,
    pub opaque: usize,
    pub transparent: usize,
    /// Requested instances omitted for any reason, including zero opacity.
    pub omitted: usize,
    pub materials: usize,
}

/// Render the given scene once and return tightly packed, top-to-bottom RGBA8 pixels.
/// The camera size must be an integral, nonzero resolution up to 4096 pixels per axis.
pub async fn render_offscreen(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(render_profile(
        camera,
        terrain,
        geometry,
        1,
        false,
        1.0,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    )
    .await?
    .rgba)
}

/// Warm once, then measure repeated frames on the same GPU resources.
/// Samples include dynamic uploads, sprite preparation, encoding, submission and
/// completion; they exclude resource creation, scene construction and readback.
pub async fn profile_offscreen(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    samples: usize,
) -> Result<OffscreenProfile, Box<dyn Error>> {
    if !(1..=10_000).contains(&samples) {
        return Err("offscreen samples must be in 1..=10000".into());
    }
    render_profile(
        camera,
        terrain,
        geometry,
        samples,
        true,
        1.0,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    )
    .await
}

async fn render_profile(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    samples: usize,
    warm: bool,
    clear_alpha: f64,
    format: wgpu::TextureFormat,
) -> Result<OffscreenProfile, Box<dyn Error>> {
    let [width, height] = camera.size;
    if !width.is_finite()
        || !height.is_finite()
        || !(1.0..=4096.0).contains(&width)
        || !(1.0..=4096.0).contains(&height)
        || width.fract() != 0.0
        || height.fract() != 0.0
    {
        return Err("offscreen camera must have an integral size from 1 to 4096".into());
    }
    let width = width as u32;
    let height = height as u32;
    let instance = wgpu::Instance::default();
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await?;
    let adapter_info = adapter.get_info();
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await?;
    let (camera_buffer, camera_layout, camera_bind_group) = camera_bindings(&device);
    let pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::Always,
    );
    let ground_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        true,
        wgpu::CompareFunction::LessEqual,
    );
    let effect_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::LessEqual,
    );
    let scene_depth = depth_view(&device, width, height);
    let textured = terrain::TexturedTerrain::new(&device, &queue, &camera_layout, format, terrain)?;
    let mut sprites = sprite::Sprites::new(&device, &camera_layout, format);
    sprites.prepare(&device, &queue, geometry.sprites, geometry.depth_mode)?;
    sprites.prepare_overlays(&device, &queue, &geometry.textures)?;
    let static_data = if textured.is_some() {
        &[][..]
    } else {
        bytemuck::cast_slice(terrain.vertices())
    };
    super::buffer_limit::capacity(static_data.len() as u64, 0, device.limits().max_buffer_size)?;
    super::buffer_limit::bytes_for::<Vertex>(
        geometry.vertices.len(),
        device.limits().max_buffer_size,
    )?;
    let static_buffer = vertex_buffer(&device, static_data, "offscreen terrain");
    let dynamic_buffer = vertex_buffer(
        &device,
        bytemuck::cast_slice(&geometry.vertices),
        "offscreen dynamic geometry",
    );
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
    queue.write_buffer(&camera_buffer, 0, bytemuck::cast_slice(&uniform));
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen color"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let row_bytes = width * 4;
    let padded_row_bytes =
        row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    super::buffer_limit::capacity(
        u64::from(padded_row_bytes) * u64::from(height),
        0,
        device.limits().max_buffer_size,
    )?;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen readback"),
        size: u64::from(padded_row_bytes) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut frame_times = Vec::with_capacity(samples);
    for frame in 0..samples + usize::from(warm) {
        let started = Instant::now();
        queue.write_buffer(&camera_buffer, 0, bytemuck::cast_slice(&uniform));
        let dynamic_data = bytemuck::cast_slice(&geometry.vertices);
        if !dynamic_data.is_empty() {
            queue.write_buffer(&dynamic_buffer, 0, dynamic_data);
        }
        sprites.prepare(&device, &queue, geometry.sprites, geometry.depth_mode)?;
        sprites.prepare_overlays(&device, &queue, &geometry.textures)?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen frame"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.035,
                            g: 0.045,
                            b: 0.055,
                            a: clear_alpha,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &scene_depth,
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
                    pipeline: &pipeline,
                    ground_pipeline: &ground_pipeline,
                    effect_pipeline: &effect_pipeline,
                    camera: &camera_bind_group,
                    terrain_buffer: &static_buffer,
                    terrain_texture: textured.as_ref(),
                    dynamic_buffer: &dynamic_buffer,
                    sprites: &sprites,
                    extent: [width, height],
                },
            );
        }
        let submission = queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(30)),
        })?;
        if !warm || frame != 0 {
            frame_times.push(started.elapsed());
        }
    }
    let (opaque_sprites, transparent_sprites) = sprites.draw_counts();
    let (opaque, transparent, materials) = sprites.admission_counts();
    let requested = geometry.sprites.instances.len();
    let sprite_counts = OffscreenSpriteCounts {
        requested,
        opaque,
        transparent,
        omitted: requested.saturating_sub(opaque + transparent),
        materials,
    };
    let mut draw_calls = OffscreenDrawCalls {
        opaque_sprites,
        transparent_sprites,
        ..Default::default()
    };
    for command in &geometry.commands {
        match command {
            Draw::Terrain(_) => draw_calls.terrain += 1,
            Draw::Effect(_) | Draw::SurfaceEffect(_) => draw_calls.effects += 1,
            Draw::Dynamic(_) => draw_calls.dynamic += 1,
            Draw::Texture(_) => draw_calls.textures += 1,
        }
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("offscreen readback"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row_bytes),
                rows_per_image: Some(height),
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(30)),
    })?;
    receiver.recv()??;
    let mapped = readback.slice(..).get_mapped_range()?;
    let mut pixels = Vec::with_capacity(row_bytes as usize * height as usize);
    for row in mapped.chunks_exact(padded_row_bytes as usize) {
        pixels.extend_from_slice(&row[..row_bytes as usize]);
    }
    drop(mapped);
    readback.unmap();
    Ok(OffscreenProfile {
        adapter_name: adapter_info.name,
        backend: format!("{:?}", adapter_info.backend),
        frame_times,
        draw_calls,
        sprite_counts,
        rgba: pixels,
    })
}

fn vertex_buffer(device: &wgpu::Device, data: &[u8], label: &str) -> wgpu::Buffer {
    if data.is_empty() {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 4,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    } else {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: data,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod animation_tests;

#[cfg(test)]
mod darken_tests;
