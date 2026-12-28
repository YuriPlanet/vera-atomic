// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered world and HUD draw submission.
use super::*;

pub(super) struct DrawResources<'a> {
    pub(super) pipeline: &'a fxaa::Pipeline,
    pub(super) marker_pipeline: &'a fxaa::Pipeline,
    pub(super) marker_buffer: &'a wgpu::Buffer,
    pub(super) ground_pipeline: &'a fxaa::Pipeline,
    pub(super) effect_pipeline: &'a fxaa::Pipeline,
    pub(super) fog_effect_pipeline: &'a fxaa::Pipeline,
    pub(super) camera: &'a wgpu::BindGroup,
    pub(super) terrain_buffer: &'a wgpu::Buffer,
    pub(super) terrain_fog_buffer: &'a wgpu::Buffer,
    pub(super) fog: &'a wgpu::BindGroup,
    pub(super) projection: &'a mut fog::projection::Projection,
    pub(super) terrain_texture: Option<&'a terrain::TexturedTerrain>,
    pub(super) dynamic_buffer: &'a wgpu::Buffer,
    pub(super) sprites: &'a sprite::Sprites,
    pub(super) extent: [u32; 2],
}

pub(super) fn scissor(rect: [f32; 4], extent: [u32; 2]) -> Option<[u32; 4]> {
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

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    mask: Option<&wgpu::TextureView>,
    depth: &wgpu::TextureView,
    clear: wgpu::Color,
    load: wgpu::LoadOp<f32>,
) -> wgpu::RenderPass<'e> {
    let attachment = |view, clear| wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: wgpu::StoreOp::Store,
        },
    };
    let colors = [
        Some(attachment(view, clear)),
        mask.map(|v| attachment(v, wgpu::Color::TRANSPARENT)),
    ];
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("world and overlays"),
        color_attachments: &colors[..1 + usize::from(mask.is_some())],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

pub(super) fn backdrop(geometry: &Geometry) -> Option<(usize, [u32; 4], u16)> {
    // The HUD has one pointer. Only its topmost tooltip captures the ordered
    // background, so neither the text nor the pointer is included in the blur.
    let (_, start) = geometry.world_clip?;
    geometry
        .commands
        .get(start..)?
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, c)| match *c {
            Draw::Backdrop { rect, sigma } => Some((i, rect, sigma)),
            _ => None,
        })
}

pub(super) fn draw_geometry(
    encoder: &mut wgpu::CommandEncoder,
    mut target: wave::Target<'_>,
    geometry: &Geometry,
    resources: DrawResources<'_>,
) {
    let DrawResources {
        pipeline,
        marker_pipeline,
        marker_buffer,
        ground_pipeline,
        effect_pipeline,
        fog_effect_pipeline,
        camera,
        terrain_buffer,
        terrain_fog_buffer,
        fog,
        projection,
        terrain_texture,
        dynamic_buffer,
        sprites,
        extent,
    } = resources;

    let (clip, end) = geometry.world_clip.unwrap_or((
        [0.0, 0.0, extent[0] as f32, extent[1] as f32],
        geometry.commands.len(),
    ));
    let (world, overlay) = geometry.commands.split_at(end.min(geometry.commands.len()));
    let rect = scissor(clip, extent);
    if rect.is_some()
        && let Some(terrain) = terrain_texture
    {
        projection.encode(encoder, terrain, terrain_fog_buffer, world, camera, fog);
    }
    let blur = backdrop(geometry);
    let masked = geometry.vxl_fxaa && rect.is_some() && sprites.has_voxels();
    let capture = target.prepare(
        extent,
        rect,
        &geometry.waves,
        blur.map(|(_, rect, sigma)| (rect, sigma)),
        masked,
    );
    let cache = target.cache.as_ref();
    let hud_cache = cache.filter(|_| blur.is_some());
    let hud = usize::from(blur.is_some());
    let stages = usize::from(capture) + usize::from(masked) + hud;
    let layer = |n| (n != 0).then(|| cache.unwrap().layer(n));
    let output = |n| layer(n).map_or(target.view, |l| &l.view);
    let mask = |n| layer(n).filter(|_| masked).and_then(|l| l.mask.as_ref());
    let mut pass = begin(
        encoder,
        output(stages),
        mask(stages),
        target.depth,
        target.clear,
        wgpu::LoadOp::Clear(1.0),
    );
    pass.set_bind_group(0, camera, &[]);
    pass.set_bind_group(2, fog, &[]);
    if let Some([x, y, width, height]) = rect {
        pass.set_scissor_rect(x, y, width, height);
        for command in world {
            if let Draw::Terrain(range) = command {
                if let Some(terrain) = terrain_texture {
                    pass.set_pipeline(terrain.pipeline.get(masked));
                    pass.set_bind_group(1, &terrain.bind_group, &[]);
                    pass.set_vertex_buffer(0, terrain.buffer.slice(..));
                } else {
                    pass.set_pipeline(ground_pipeline.get(masked));
                    pass.set_vertex_buffer(0, terrain_buffer.slice(..));
                }
                pass.set_vertex_buffer(1, terrain_fog_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
        }
        for command in world {
            if let Draw::SurfaceEffect(range) = command {
                pass.set_pipeline(effect_pipeline.get(masked));
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            } else if let Draw::WorldSurfaceEffect(range) = command {
                if geometry.fog.is_some() {
                    pass.set_pipeline(fog_effect_pipeline.get(masked));
                    pass.set_vertex_buffer(1, marker_buffer.slice(..));
                    pass.set_bind_group(2, fog, &[]);
                } else {
                    pass.set_pipeline(effect_pipeline.get(masked));
                }
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
        }
        sprites.draw_ground(&mut pass, camera, masked);
        if let Some(cache) = cache.filter(|_| capture) {
            drop(pass);
            pass = begin(
                encoder,
                output(stages - 1),
                mask(stages - 1),
                target.depth,
                target.clear,
                wgpu::LoadOp::Load,
            );
            pass.set_bind_group(0, camera, &[]);
            pass.set_bind_group(2, fog, &[]);
            cache.draw(
                &mut pass,
                [x, y, width, height],
                geometry.waves.len(),
                masked,
                stages,
            );
        }
        let resources = DynamicResources {
            pipeline: pipeline.get(false),
            effect_pipeline: effect_pipeline.get(masked),
            fog_effect_pipeline: fog_effect_pipeline.get(masked),
            camera,
            dynamic_buffer,
            sprites,
            world_fog: geometry
                .needs_markers()
                .then_some((marker_pipeline.get(false), marker_buffer)),
            fog,
        };
        // Depth-tested world primitives and refraction cannot paint over
        // aircraft or foreground art. Screen markers and UI stay above both.
        draw_dynamic(
            &mut pass,
            &geometry.textures,
            world,
            resources,
            DynamicPass::Effects,
        );
        sprites.draw_upper(&mut pass, camera, masked);
        if masked {
            drop(pass);
            pass = begin(
                encoder,
                output(hud),
                None,
                target.depth,
                target.clear,
                wgpu::LoadOp::Load,
            );
            pass.set_bind_group(0, camera, &[]);
            pass.set_bind_group(2, fog, &[]);
            cache.unwrap().resolve(&mut pass, hud + 1);
            pass.set_scissor_rect(x, y, width, height);
        }
        draw_dynamic(
            &mut pass,
            &geometry.textures,
            world,
            resources,
            DynamicPass::Markers,
        );
    }
    pass.set_scissor_rect(0, 0, extent[0], extent[1]);
    let resources = DynamicResources {
        pipeline: pipeline.get(false),
        effect_pipeline: effect_pipeline.get(false),
        fog_effect_pipeline: fog_effect_pipeline.get(false),
        camera,
        dynamic_buffer,
        sprites,
        world_fog: None,
        fog,
    };
    let overlay = if let (Some(cache), Some((index, ..))) = (hud_cache, blur) {
        draw_dynamic(
            &mut pass,
            &geometry.textures,
            &overlay[..index],
            resources,
            DynamicPass::Overlay,
        );
        drop(pass);
        pass = begin(
            encoder,
            target.view,
            None,
            target.depth,
            target.clear,
            wgpu::LoadOp::Load,
        );
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(2, fog, &[]);
        cache.composite(&mut pass);
        &overlay[index + 1..]
    } else {
        overlay
    };
    draw_dynamic(
        &mut pass,
        &geometry.textures,
        overlay,
        resources,
        DynamicPass::Overlay,
    );
}

enum DynamicPass {
    Effects,
    Markers,
    Overlay,
}

#[derive(Clone, Copy)]
struct DynamicResources<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    effect_pipeline: &'a wgpu::RenderPipeline,
    fog_effect_pipeline: &'a wgpu::RenderPipeline,
    camera: &'a wgpu::BindGroup,
    dynamic_buffer: &'a wgpu::Buffer,
    sprites: &'a sprite::Sprites,
    world_fog: Option<(&'a wgpu::RenderPipeline, &'a wgpu::Buffer)>,
    fog: &'a wgpu::BindGroup,
}
fn draw_dynamic(
    pass: &mut wgpu::RenderPass<'_>,
    textures: &[crate::geometry::OverlayTexture],
    commands: &[Draw],
    resources: DynamicResources<'_>,
    stage: DynamicPass,
) {
    let DynamicResources {
        pipeline,
        effect_pipeline,
        fog_effect_pipeline,
        camera,
        dynamic_buffer,
        sprites,
        world_fog,
        fog,
    } = resources;
    for command in commands {
        let effect = matches!(command, Draw::Effect(_) | Draw::WorldEffect(_));
        match stage {
            DynamicPass::Effects if !effect => continue,
            DynamicPass::Markers if effect => continue,
            _ => {}
        }
        match command {
            Draw::Terrain(_) | Draw::SurfaceEffect(_) | Draw::WorldSurfaceEffect(_) => {}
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
            Draw::WorldEffect(range) => {
                if let Some((_, coordinates)) = world_fog {
                    pass.set_pipeline(fog_effect_pipeline);
                    pass.set_vertex_buffer(1, coordinates.slice(..));
                    pass.set_bind_group(2, fog, &[]);
                } else {
                    pass.set_pipeline(effect_pipeline);
                }
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
            Draw::Backdrop { .. } => {}
            Draw::Texture(run) => sprites.draw_overlay(pass, camera, textures, run.clone()),
        }
    }
}
