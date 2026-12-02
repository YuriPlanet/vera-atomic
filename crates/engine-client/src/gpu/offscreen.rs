// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Render the normal ordered GPU pipeline to an image for offline verification.
use super::*;

/// Render the given scene once and return tightly packed, top-to-bottom RGBA8 pixels.
/// The camera size must be an integral, nonzero resolution up to 4096 pixels per axis.
pub async fn render_offscreen(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry,
) -> Result<Vec<u8>, Box<dyn Error>> {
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
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (camera_buffer, camera_layout, camera_bind_group) = camera_bindings(&device);
    let pipeline = colored_pipeline(&device, &camera_layout, format);
    let textured = terrain::TexturedTerrain::new(&device, &queue, &camera_layout, format, terrain)?;
    let static_data = if textured.is_some() {
        &[][..]
    } else {
        bytemuck::cast_slice(terrain.vertices())
    };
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
        0.0,
        0.0,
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
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen readback"),
        size: u64::from(padded_row_bytes) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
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
            &pipeline,
            &camera_bind_group,
            &static_buffer,
            textured.as_ref(),
            &dynamic_buffer,
        );
    }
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
    Ok(pixels)
}

fn vertex_buffer(device: &wgpu::Device, data: &[u8], label: &str) -> wgpu::Buffer {
    if data.is_empty() {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 4,
            usage: wgpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        })
    } else {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: data,
            usage: wgpu::BufferUsages::VERTEX,
        })
    }
}
