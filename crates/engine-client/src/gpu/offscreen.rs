// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Render the normal ordered GPU pipeline to an image for offline verification.
use super::*;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "app"))]
#[path = "offscreen/cameo_tests.rs"]
mod cameo_tests;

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
    /// Tightly packed top-to-bottom RGBA8, read back after the measured frames.
    pub rgba: Vec<u8>,
}

/// Render the given scene once and return tightly packed, top-to-bottom RGBA8 pixels.
/// The camera size must be an integral, nonzero resolution up to 4096 pixels per axis.
pub async fn render_offscreen(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(render_profile(camera, terrain, geometry, 1, false)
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
    render_profile(camera, terrain, geometry, samples, true).await
}

async fn render_profile(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    samples: usize,
    warm: bool,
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
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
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
                            a: 1.0,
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
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "app")]
    #[ignore = "requires a graphics adapter"]
    fn overlay_texture_respects_transparency_clip_and_vector_order() {
        use crate::{
            sidebar::SidebarDraw,
            sidebar_render::append_sidebar,
            sprite::{SpriteFrame, SpriteScene},
        };
        use engine_render_proto::TerrainPacket;
        let scene = SpriteScene::default();
        let mut geometry = Geometry::empty(&scene);
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [32.0, 32.0],
        };
        let image = Arc::new(SpriteFrame::new(
            2,
            1,
            0,
            0,
            vec![255, 0, 0, 255, 0, 0, 0, 0],
            vec![0.0; 2],
        ));
        append_sidebar(
            &mut geometry,
            &camera,
            &[
                SidebarDraw::Rect {
                    rect: [0.0, 0.0, 32.0, 32.0],
                    color: [0.0, 0.0, 1.0, 1.0],
                },
                SidebarDraw::Texture {
                    rect: [0.0, 0.0, 32.0, 16.0],
                    clip: [4.0, 0.0, 32.0, 16.0],
                    image,
                },
                SidebarDraw::Rect {
                    rect: [8.0, 4.0, 12.0, 8.0],
                    color: [0.0, 1.0, 0.0, 1.0],
                },
            ],
        );
        let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
        let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
        let pixel = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..(y * 32 + x + 1) * 4];
        assert_eq!(pixel(2, 2), [0, 0, 255, 255]);
        assert_eq!(pixel(6, 2), [255, 0, 0, 255]);
        assert_eq!(pixel(10, 5), [0, 255, 0, 255]);
        assert_eq!(pixel(24, 2), [0, 0, 255, 255]);
    }
    use crate::{
        geometry::{self, CacheStats},
        sprite::{SpriteFrame, SpriteInstance, SpriteScene},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{
        Cell, Handle, RenderFramePacket, TerrainPacket,
        terrain_art::{TerrainArt, TileImage},
    };
    use std::collections::BTreeSet;

    #[test]
    #[cfg(feature = "app")]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn sidebar_and_footprint_overlay_world_in_order() {
        use crate::sidebar::SidebarDraw;
        use crate::sidebar_render::{PreviewCell, append_footprint, append_sidebar};
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&terrain);
        let cached = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [80.0; 2],
        };
        let frame = RenderFramePacket::default();
        let mut geometry = geometry::build(
            &camera,
            &index,
            &cached,
            (&frame, &[]),
            &BTreeSet::new(),
            None,
            &[],
        );
        append_footprint(
            &mut geometry,
            &[PreviewCell {
                x: 0,
                y: 0,
                height: 0,
                valid: false,
            }],
        );
        append_sidebar(
            &mut geometry,
            &camera,
            &[SidebarDraw::Rect {
                rect: [35.0, 50.0, 45.0, 60.0],
                color: [0.0, 0.0, 1.0, 1.0],
            }],
        );
        let pixels = pollster::block_on(render_offscreen(&camera, &cached, &geometry)).unwrap();
        let profile =
            pollster::block_on(profile_offscreen(&camera, &cached, &geometry, 3)).unwrap();
        assert_eq!(profile.rgba, pixels);
        assert_eq!(profile.frame_times.len(), 3);
        assert!(!profile.adapter_name.is_empty());
        assert!(!profile.backend.is_empty());
        assert!(profile.draw_calls.terrain > 0);
        assert!(profile.draw_calls.dynamic > 0);
        assert!(pollster::block_on(profile_offscreen(&camera, &cached, &geometry, 0)).is_err());
        let at = |x: usize, y: usize| &pixels[(y * 80 + x) * 4..(y * 80 + x) * 4 + 4];
        assert_eq!(at(40, 55), [0, 0, 255, 255]);
        assert!(at(30, 55)[0] > at(30, 55)[1]);
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn terrain_sprite_and_alpha_obey_same_pixel_depth_for_pick_and_draw() {
        let mut terrain_depth = vec![29; 60 * 30];
        for row in terrain_depth.as_chunks_mut::<60>().0 {
            row[30..].fill(1);
        }
        let art = TerrainArt {
            cells: vec![0],
            tiles: vec![TileImage {
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
                rgba: [0, 255, 0, 255].repeat(60 * 30),
                depth: terrain_depth,
            }],
        };
        let mut rgba = [255, 0, 0, 255].repeat(60 * 30);
        let depth = vec![0.0; 60 * 30];
        for y in 0..30 {
            for x in 0..60 {
                if (20..25).contains(&x) {
                    rgba[(y * 60 + x) * 4 + 3] = 0;
                }
            }
        }
        for height in [0_i16, 1] {
            let terrain = TerrainPacket {
                cells: vec![Cell {
                    x: 0,
                    y: 0,
                    height,
                    blocked: false,
                }],
            };
            let scene = SpriteScene {
                instances: vec![SpriteInstance {
                    entity: Handle(17),
                    frame: Arc::new(SpriteFrame::new(
                        60,
                        30,
                        -30,
                        -15,
                        rgba.clone(),
                        depth.clone(),
                    )),
                    position: [0.5, 0.5, f32::from(height) * (13.0 / 32.0)],
                    opacity: 1.0,
                    tint: [1.0; 3],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                }],
            };
            let camera = Camera {
                center: [0.0, 15.0 - f32::from(height) * 15.0],
                zoom: 1.0,
                size: [120.0, 60.0],
            };
            let index = TerrainIndex::with_art(&terrain, &art).unwrap();
            let static_geometry =
                StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
            let frame = RenderFramePacket::default();
            let geometry = geometry::build_with_sprites(
                &camera,
                &index,
                &static_geometry,
                (&frame, &[], &scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            let pixels =
                pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap();
            let at = |x: usize, y: usize| &pixels[(y * 120 + x) * 4..(y * 120 + x) * 4 + 4];
            assert_eq!(at(35, 25), [255, 0, 0, 255]);
            assert_eq!(at(80, 25), [0, 255, 0, 255]);
            assert_eq!(at(52, 25), [0, 255, 0, 255]);
            assert_eq!(
                crate::sprite::pick(&camera, &index, &scene, [35.0, 25.0]),
                Some(Handle(17))
            );
            assert_eq!(
                crate::sprite::pick(&camera, &index, &scene, [80.0, 25.0]),
                None
            );
            assert_eq!(
                crate::sprite::pick(&camera, &index, &scene, [52.0, 25.0]),
                None
            );
        }
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn transparent_pick_matches_gpu_blend_order_and_depth_tests() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainPacket::default();
        let index = TerrainIndex::new(&terrain);
        let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
        let item =
            |id, position, offset_y, color: [u8; 3], alpha: [u8; 3], depth: [f32; 3], opacity| {
                let rgba = alpha
                    .into_iter()
                    .flat_map(|a| [color[0], color[1], color[2], a])
                    .collect();
                SpriteInstance {
                    entity: Handle(id),
                    frame: Arc::new(SpriteFrame::new(3, 1, 0, offset_y, rgba, depth.into())),
                    position,
                    opacity,
                    tint: [1.0; 3],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                }
            };
        let render = |scene: &SpriteScene| {
            let frame = RenderFramePacket::default();
            let geometry = geometry::build_with_sprites(
                &camera,
                &index,
                &static_geometry,
                (&frame, &[], scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap()
        };
        let mixed = SpriteScene {
            instances: vec![
                item(
                    1,
                    [0.0; 3],
                    0,
                    [0, 0, 255],
                    [128, 0, 128],
                    [0.0, 0.0, -1.0],
                    1.0,
                ),
                item(2, [0.0; 3], 0, [255, 0, 0], [255; 3], [0.0; 3], 1.0),
            ],
        };
        let pixels = render(&mixed);
        let frame = RenderFramePacket::default();
        let mixed_geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], &mixed),
            &BTreeSet::new(),
            None,
            &[],
        );
        let profile = pollster::block_on(profile_offscreen(
            &camera,
            &static_geometry,
            &mixed_geometry,
            2,
        ))
        .unwrap();
        assert_eq!(profile.rgba, pixels);
        assert_eq!(profile.draw_calls.opaque_sprites, 1);
        assert_eq!(profile.draw_calls.transparent_sprites, 1);
        let at = |x: usize| &pixels[(10 * 20 + x) * 4..(10 * 20 + x) * 4 + 4];
        assert!(at(10)[0] > 50 && at(10)[2] > 50);
        assert_eq!(at(11), [255, 0, 0, 255]);
        assert_eq!(at(12), [255, 0, 0, 255]);
        assert_eq!(
            crate::sprite::pick(&camera, &index, &mixed, [10.5, 10.5]),
            Some(Handle(1))
        );
        assert_eq!(
            crate::sprite::pick(&camera, &index, &mixed, [11.5, 10.5]),
            Some(Handle(2))
        );
        assert_eq!(
            crate::sprite::pick(&camera, &index, &mixed, [12.5, 10.5]),
            Some(Handle(2))
        );
        let transparent = SpriteScene {
            instances: vec![
                item(3, [0.0; 3], 0, [255, 0, 0], [255; 3], [100.0; 3], 0.5),
                item(
                    4,
                    [0.5, 0.5, 0.0],
                    -15,
                    [0, 0, 255],
                    [255; 3],
                    [0.0; 3],
                    0.5,
                ),
            ],
        };
        let pixels = render(&transparent);
        let pixel = &pixels[(10 * 20 + 10) * 4..(10 * 20 + 10) * 4 + 4];
        assert!(pixel[2] > pixel[0]);
        assert_eq!(
            crate::sprite::pick(&camera, &index, &transparent, [10.5, 10.5]),
            Some(Handle(4))
        );
        let mut red = item(5, [0.0; 3], 0, [255; 3], [255; 3], [0.0; 3], 1.0);
        red.tint = [1.0, 0.0, 0.0];
        let tinted = SpriteScene {
            instances: vec![red],
        };
        let pixels = render(&tinted);
        assert_eq!(
            &pixels[(10 * 20 + 10) * 4..(10 * 20 + 10) * 4 + 4],
            &[255, 0, 0, 255]
        );
        assert_eq!(
            crate::sprite::pick(&camera, &index, &tinted, [10.5, 10.5]),
            Some(Handle(5))
        );
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn surface_effect_is_composited_beneath_transparent_and_opaque_sprites() {
        use crate::geometry::Vertex;

        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
        let scene = SpriteScene {
            instances: [(1, 0, 0.5), (2, 2, 1.0)]
                .into_iter()
                .map(|(id, offset, opacity)| SpriteInstance {
                    entity: Handle(id),
                    position: [0.0; 3],
                    opacity,
                    tint: [1.0; 3],
                    primary: true,
                    pickable: true,
                    pick_through: false,
                    frame: Arc::new(SpriteFrame::new(
                        1,
                        1,
                        offset,
                        0,
                        vec![255, 0, 0, 255],
                        vec![0.0],
                    )),
                })
                .collect(),
        };
        let mut geometry = Geometry::empty(&scene);
        let corners = [[-1.0, -1.0], [4.0, -1.0], [4.0, 3.0], [-1.0, 3.0]];
        geometry.append_surface_effect(&[0, 1, 2, 0, 2, 3].map(|index| Vertex {
            position: corners[index],
            color: [0.0, 0.0, 1.0, 1.0],
            depth: -1.0,
        }));
        let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
        let pixel = |x: usize| pixels.as_chunks::<4>().0[10 * 20 + x];
        let blend = pixel(10);
        assert!(blend[0] > 50 && blend[2] > 50, "{blend:?}");
        assert_eq!(pixel(11), [0, 0, 255, 255]);
        assert_eq!(pixel(12), [255, 0, 0, 255]);
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn fractional_zoom_uses_the_same_tile_pixels_as_cpu_picking() {
        let terrain = TerrainPacket {
            cells: (-4..=4)
                .flat_map(|y| {
                    (-4..=4).map(move |x| Cell {
                        x,
                        y,
                        height: 0,
                        blocked: false,
                    })
                })
                .collect(),
        };
        let mut rgba = vec![0; 60 * 30 * 4];
        for y in 0..30 {
            let width = if y < 15 { 4 * (y + 1) } else { 4 * (29 - y) };
            for x in (60 - width) / 2..(60 + width) / 2 {
                rgba[(y * 60 + x) * 4..(y * 60 + x) * 4 + 4].copy_from_slice(&[192, 96, 32, 255]);
            }
        }
        let art = TerrainArt {
            cells: vec![0; terrain.cells.len()],
            tiles: vec![TileImage {
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
                rgba,
                depth: vec![15; 60 * 30],
            }],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let static_geometry =
            StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
        let camera = Camera {
            center: [0.25, 0.25],
            zoom: 1.5,
            size: [80.0; 2],
        };
        let geometry = geometry::build(
            &camera,
            &index,
            &static_geometry,
            (&RenderFramePacket::default(), &[]),
            &BTreeSet::new(),
            None,
            &[],
        );
        let pixels =
            pollster::block_on(render_offscreen(&camera, &static_geometry, &geometry)).unwrap();
        for y in 20..60 {
            for x in 20..60 {
                let screen = [x as f32 + 0.5, y as f32 + 0.5];
                assert!(
                    index.pick_cell(&camera, screen).is_some(),
                    "CPU gap at {x},{y}"
                );
                assert_eq!(
                    &pixels[(y * 80 + x) * 4..(y * 80 + x) * 4 + 4],
                    &[192, 96, 32, 255],
                    "GPU gap at {x},{y}"
                );
            }
        }
    }
}
