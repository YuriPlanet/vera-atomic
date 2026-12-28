// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Render the normal ordered GPU pipeline to an image for offline verification.
use super::*;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "app"))]
mod cameo_tests;
#[cfg(test)]
mod depth_tests;
#[cfg(test)]
mod lighting_tests;

/// Actual draw calls in the prepared geometry and sprite batches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OffscreenDrawCalls {
    pub terrain: usize,
    /// Projected terrain visibility and the two separable filter passes.
    pub fog_projection: usize,
    pub opaque_sprites: usize,
    pub transparent_sprites: usize,
    pub effects: usize,
    /// Full-screen VXL edge resolve, only when admitted world batches contain a voxel.
    pub vxl_fxaa: usize,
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
    /// CPU wall time spent preparing and enqueueing each fog update.
    #[cfg(test)]
    pub(crate) fog_update_times: Vec<Duration>,
    /// Opt-in CPU wall segments; submit and wait are not GPU timestamp queries.
    #[cfg(test)]
    pub(crate) segments: Vec<OffscreenSegments>,
    /// World sprite bytes actually submitted by the final preparation.
    #[cfg(test)]
    pub(crate) world_upload_bytes: usize,
    pub draw_calls: OffscreenDrawCalls,
    /// Counts from the actual prepared sprite batches after the final sample.
    pub sprite_counts: OffscreenSpriteCounts,
    /// Tightly packed top-to-bottom RGBA8, read back after the measured frames.
    pub rgba: Vec<u8>,
}

#[cfg(test)]
#[derive(Clone, Copy, Default)]
pub(crate) struct OffscreenSegments {
    pub fog: Duration,
    pub dynamic_upload: Duration,
    pub sprite_prepare: Duration,
    pub encode: Duration,
    pub submit: Duration,
    pub wait: Duration,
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
/// Integral, nonzero dimensions. Width is device-limited, height is at most
/// 4096, and the target cannot exceed the original 4096 × 4096 pixel budget.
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
        ProfileStyle::STANDARD,
    )
    .await?
    .rgba)
}

#[cfg(feature = "app")]
pub(crate) async fn render_offscreen_cycle(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    cycle: Option<TerrainPhase>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(render_profile(
        camera,
        terrain,
        geometry,
        1,
        false,
        1.0,
        ProfileStyle {
            cycle,
            ..ProfileStyle::STANDARD
        },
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
    render_profile(
        camera,
        terrain,
        geometry,
        samples,
        true,
        1.0,
        ProfileStyle::STANDARD,
    )
    .await
}

#[cfg(test)]
pub(crate) async fn profile_offscreen_cycle(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    samples: usize,
    enabled: bool,
) -> Result<OffscreenProfile, Box<dyn Error>> {
    render_profile(
        camera,
        terrain,
        geometry,
        samples,
        true,
        1.0,
        ProfileStyle {
            cycle: enabled.then_some(TerrainPhase::rotating(240, 246, 0)),
            cycle_step: enabled,
            ..ProfileStyle::STANDARD
        },
    )
    .await
}

/// Benchmark repeated full-size fog texture updates on the same device.
#[cfg(test)]
pub(crate) async fn profile_offscreen_fog_changes(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    alternate: &crate::geometry::FogRender,
    samples: usize,
) -> Result<OffscreenProfile, Box<dyn Error>> {
    if geometry.fog.is_none() {
        return Err("fog profiling requires a fog view".into());
    }
    render_profile(
        camera,
        terrain,
        geometry,
        samples,
        true,
        1.0,
        ProfileStyle {
            alternate_fog: Some(alternate),
            ..ProfileStyle::STANDARD
        },
    )
    .await
}

struct ProfileStyle<'a> {
    #[cfg(test)]
    context: Option<&'a Context>,
    format: wgpu::TextureFormat,
    alternate_fog: Option<&'a crate::geometry::FogRender>,
    cycle: Option<TerrainPhase>,
    cycle_step: bool,
}

impl ProfileStyle<'_> {
    const STANDARD: Self = Self {
        #[cfg(test)]
        context: None,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        alternate_fog: None,
        cycle: None,
        cycle_step: false,
    };
}

type Context = (wgpu::AdapterInfo, wgpu::Device, wgpu::Queue);

async fn request_context() -> Result<Context, Box<dyn Error>> {
    request_context_with(device_descriptor()).await
}

async fn request_context_with(
    descriptor: wgpu::DeviceDescriptor<'static>,
) -> Result<Context, Box<dyn Error>> {
    let instance = wgpu::Instance::default();
    #[cfg(test)]
    let adapter = if std::env::var_os("VERA_M54_GPU_PROFILE").is_some()
        && std::env::var_os("WGPU_ADAPTER_NAME").is_some()
    {
        wgpu::util::initialize_adapter_from_env(&instance, None).await?
    } else {
        instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await?
    };
    #[cfg(not(test))]
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await?;
    let adapter_info = adapter.get_info();
    let (device, queue) = adapter.request_device(&descriptor).await?;
    Ok((adapter_info, device, queue))
}

fn offscreen_size([w, h]: [f32; 2], device_max: u32) -> Result<[u32; 2], &'static str> {
    const LIMIT: u32 = 4096;
    if !(1.0..=device_max as f32).contains(&w)
        || !(1.0..=device_max.min(LIMIT) as f32).contains(&h)
        || w.fract() != 0.0
        || h.fract() != 0.0
    {
        return Err("offscreen camera size must be integral and within device and height limits");
    }
    let size = [w as u32, h as u32];
    if u64::from(size[0]) * u64::from(size[1]) > u64::from(LIMIT).pow(2) {
        return Err("offscreen camera exceeds the 4096 × 4096 pixel budget");
    }
    Ok(size)
}

async fn render_profile(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &Geometry<'_>,
    samples: usize,
    warm: bool,
    clear_alpha: f64,
    style: ProfileStyle<'_>,
) -> Result<OffscreenProfile, Box<dyn Error>> {
    if !(1..=10_000).contains(&samples) {
        return Err("offscreen samples must be in 1..=10000".into());
    }
    let format = style.format;
    // Reject malformed requests before adapter creation. A caller may also
    // supply a device with tighter limits than the default request.
    let max_side = device_descriptor().required_limits.max_texture_dimension_2d;
    let [width, height] = offscreen_size(camera.size, max_side)?;
    #[cfg(test)]
    let (adapter_info, device, queue) = match style.context {
        Some(c) => c.clone(),
        None => request_context().await?,
    };
    #[cfg(not(test))]
    let (adapter_info, device, queue) = request_context().await?;
    if width.max(height) > device.limits().max_texture_dimension_2d {
        return Err("offscreen camera exceeds the active device texture limit".into());
    }
    let (camera_buffer, camera_layout, camera_bind_group) = camera_bindings(&device);
    let mut fog = fog::FogGpu::new(&device, &queue, format);
    let pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::Always,
        None,
        false,
    );
    let ground_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        true,
        wgpu::CompareFunction::LessEqual,
        Some(&fog.layout),
        false,
    );
    let effect_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::LessEqual,
        None,
        false,
    );
    let marker_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::Always,
        Some(&fog.layout),
        true,
    );
    let fog_effect_pipeline = colored_pipeline(
        &device,
        &camera_layout,
        format,
        false,
        wgpu::CompareFunction::LessEqual,
        Some(&fog.layout),
        true,
    );
    let marker_coordinates = marker_coordinates(geometry);
    let marker_buffer = vertex_buffer(
        &device,
        bytemuck::cast_slice(&marker_coordinates),
        "offscreen fog coordinates",
    );
    let scene_depth = depth_view(&device, width, height);
    let textured = terrain::TexturedTerrain::new(
        &device,
        &queue,
        &camera_layout,
        &fog.layout,
        format,
        terrain,
    )?;
    if let Some(textured) = &textured {
        textured.set_cycle(&queue, style.cycle);
    }
    let terrain_fog_buffer = fog_coordinate_buffer(&device, terrain);
    let mut sprites = sprite::Sprites::new(&device, &camera_layout, &fog.layout, format);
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
    let uniform = geometry.camera_uniform(camera);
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
    #[cfg(test)]
    let diagnostic = std::env::var_os("VERA_M54_GPU_PROFILE").is_some();
    #[cfg(test)]
    let mut segments = Vec::with_capacity(if diagnostic { samples } else { 0 });
    #[cfg(test)]
    let mut fog_update_times = Vec::with_capacity(samples);
    let mut refraction = None;
    for frame in 0..samples + usize::from(warm) {
        let started = Instant::now();
        if style.cycle_step
            && let (Some(textured), Some(mut motion)) = (&textured, style.cycle)
        {
            if let Some((start, end, step)) = &mut motion.palette {
                let span = u32::from(*end) - u32::from(*start) + 1;
                *step = step.wrapping_add(frame as u32) % span;
            }
            if let Some(shore) = &mut motion.shore {
                let ms = (frame as u64 * 1000).div_ceil(15);
                shore.time_ms =
                    ((u64::from(shore.time_ms) + ms) % u64::from(shore.period_ms)) as u16;
            }
            textured.set_cycle(&queue, Some(motion));
        }
        #[cfg(test)]
        let mut segment = OffscreenSegments::default();
        #[cfg(test)]
        let mut mark = diagnostic.then(Instant::now);
        let current_fog = if frame % 2 == 1 {
            style.alternate_fog.or(geometry.fog.as_ref())
        } else {
            geometry.fog.as_ref()
        };
        #[cfg(test)]
        let fog_started = Instant::now();
        fog.update(
            &device,
            &queue,
            current_fog,
            &geometry.light_stamps,
            textured.as_ref().map(|_| camera),
        )?;
        #[cfg(test)]
        if let Some(start) = mark {
            segment.fog = start.elapsed();
            mark = Some(Instant::now());
        }
        #[cfg(test)]
        if frame >= usize::from(warm) {
            fog_update_times.push(fog_started.elapsed());
        }
        queue.write_buffer(&camera_buffer, 0, bytemuck::cast_slice(&uniform));
        let dynamic_data = bytemuck::cast_slice(&geometry.vertices);
        if !dynamic_data.is_empty() {
            queue.write_buffer(&dynamic_buffer, 0, dynamic_data);
        }
        #[cfg(test)]
        if let Some(start) = mark {
            segment.dynamic_upload = start.elapsed();
            mark = Some(Instant::now());
        }
        sprites.prepare(
            &device,
            &queue,
            geometry.sprites,
            geometry.depth_mode,
            geometry.depth_stride(),
        )?;
        sprites.prepare_overlays(&device, &queue, geometry)?;
        #[cfg(test)]
        if let Some(start) = mark {
            segment.sprite_prepare = start.elapsed();
            mark = Some(Instant::now());
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen frame"),
        });
        #[cfg(feature = "app")]
        sprites.encode_voxels(&queue, &mut encoder);
        {
            draw_geometry(
                &mut encoder,
                wave::Target {
                    device: &device,
                    queue: &queue,
                    format,
                    view: &view,
                    depth: &scene_depth,
                    clear: wgpu::Color {
                        a: clear_alpha,
                        ..wgpu::Color::BLACK
                    },
                    camera_layout: &camera_layout,
                    fog_layout: &fog.layout,
                    cache: &mut refraction,
                },
                geometry,
                DrawResources {
                    pipeline: &pipeline,
                    marker_pipeline: &marker_pipeline,
                    marker_buffer: &marker_buffer,
                    ground_pipeline: &ground_pipeline,
                    effect_pipeline: &effect_pipeline,
                    fog_effect_pipeline: &fog_effect_pipeline,
                    camera: &camera_bind_group,
                    terrain_buffer: &static_buffer,
                    terrain_fog_buffer: &terrain_fog_buffer,
                    fog: &fog.bind,
                    projection: &mut fog.projection,
                    terrain_texture: textured.as_ref(),
                    dynamic_buffer: &dynamic_buffer,
                    sprites: &sprites,
                    extent: [width, height],
                },
            );
        }
        let command = encoder.finish();
        #[cfg(test)]
        if let Some(start) = mark {
            segment.encode = start.elapsed();
            mark = Some(Instant::now());
        }
        let submission = queue.submit([command]);
        #[cfg(test)]
        if let Some(start) = mark {
            segment.submit = start.elapsed();
            mark = Some(Instant::now());
        }
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(30)),
        })?;
        #[cfg(test)]
        if let Some(start) = mark {
            segment.wait = start.elapsed();
        }
        if !warm || frame != 0 {
            frame_times.push(started.elapsed());
            #[cfg(test)]
            if diagnostic {
                segments.push(segment);
            }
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
        fog_projection: fog.projection.draw_calls,
        opaque_sprites,
        transparent_sprites,
        dynamic: usize::from(draw::backdrop(geometry).is_some()),
        vxl_fxaa: usize::from(
            geometry.vxl_fxaa
                && sprites.has_voxels()
                && geometry
                    .world_clip
                    .is_none_or(|(r, _)| draw::scissor(r, [width, height]).is_some()),
        ),
        effects: usize::from(
            !geometry.waves.is_empty()
                && geometry
                    .world_clip
                    .is_none_or(|(r, _)| draw::scissor(r, [width, height]).is_some()),
        ) * 2,
        ..Default::default()
    };
    for command in &geometry.commands {
        match command {
            Draw::Terrain(_) => draw_calls.terrain += 1,
            Draw::Effect(_)
            | Draw::SurfaceEffect(_)
            | Draw::WorldEffect(_)
            | Draw::WorldSurfaceEffect(_) => draw_calls.effects += 1,
            Draw::Dynamic(_) => draw_calls.dynamic += 1,
            Draw::Backdrop { .. } => {}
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
        #[cfg(test)]
        fog_update_times,
        #[cfg(test)]
        segments,
        #[cfg(test)]
        world_upload_bytes: sprites.world_upload_bytes(),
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

// One test owns the device, never the scene, materials, targets or readback.
#[cfg(test)]
pub(crate) struct TestRenderer(Context);

#[cfg(test)]
impl TestRenderer {
    pub(crate) fn new() -> Self {
        Self(pollster::block_on(request_context()).unwrap())
    }
    pub(crate) fn render(
        &self,
        camera: &Camera,
        terrain: &StaticGeometry,
        geometry: &Geometry,
    ) -> Vec<u8> {
        self.render_cycle(camera, terrain, geometry, None)
    }
    pub(crate) fn render_cycle(
        &self,
        camera: &Camera,
        terrain: &StaticGeometry,
        geometry: &Geometry,
        cycle: Option<TerrainPhase>,
    ) -> Vec<u8> {
        self.render_cycle_profile(camera, terrain, geometry, cycle)
            .rgba
    }
    pub(crate) fn render_cycle_profile(
        &self,
        camera: &Camera,
        terrain: &StaticGeometry,
        geometry: &Geometry,
        cycle: Option<TerrainPhase>,
    ) -> OffscreenProfile {
        let style = ProfileStyle {
            context: Some(&self.0),
            cycle,
            ..ProfileStyle::STANDARD
        };
        pollster::block_on(render_profile(
            camera, terrain, geometry, 1, false, 1., style,
        ))
        .unwrap()
    }
    pub(crate) fn sprites(
        &self,
        camera: &Camera,
        index: &crate::terrain::TerrainIndex,
        terrain: &StaticGeometry,
        sprites: &crate::sprite::SpriteScene,
    ) -> Vec<u8> {
        self.sprites_with_fxaa(camera, index, terrain, sprites, true)
    }

    // Exact depth/coverage checks compare source texels before edge filtering.
    pub(crate) fn sprites_with_fxaa(
        &self,
        camera: &Camera,
        index: &crate::terrain::TerrainIndex,
        terrain: &StaticGeometry,
        sprites: &crate::sprite::SpriteScene,
        enabled: bool,
    ) -> Vec<u8> {
        let frame = engine_render_proto::RenderFramePacket::default();
        let mut geometry = crate::geometry::build_with_sprites(
            camera,
            index,
            terrain,
            (&frame, &[], sprites),
            &Default::default(),
            None,
            &[],
        );
        geometry.vxl_fxaa = enabled;
        self.render(camera, terrain, &geometry)
    }
}

#[cfg(all(test, feature = "app"))]
mod capacity_tests;

#[cfg(all(test, feature = "app"))]
impl OffscreenProfile {
    // One result from the same submit and readback as the pixel witness.
    // Remaining sprite omissions may include invalid materials or device limits.
    pub(crate) fn scene_refusals(&self, geometry: &Geometry<'_>) -> [(&'static str, usize); 5] {
        let (world, beams) = geometry.effect_refusals();
        let mut omitted = self.sprite_counts.omitted;
        if omitted != 0 {
            let invisible = geometry
                .sprites
                .instances
                .iter()
                .filter(|item| item.opacity <= 0.)
                .count();
            omitted = omitted.saturating_sub(invisible);
        }
        [
            ("WorldEffectLimit", world),
            ("BeamLimit", beams),
            ("WaveLimit", geometry.dropped_waves),
            ("LightStampLimit", geometry.dropped_stamps),
            ("WorldSpriteOmitted", omitted),
        ]
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod animation_tests;

#[cfg(test)]
mod darken_tests;

#[cfg(all(test, feature = "app"))]
mod display_tests;
#[cfg(test)]
mod fog_tests;
#[cfg(test)]
mod fxaa_tests;
#[cfg(test)]
mod smooth_tests;

#[cfg(test)]
mod water_tests;
