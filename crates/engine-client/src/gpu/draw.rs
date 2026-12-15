// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered world and HUD draw submission.
use super::*;

pub(super) struct DrawResources<'a> {
    pub(super) pipeline: &'a wgpu::RenderPipeline,
    pub(super) marker_pipeline: &'a wgpu::RenderPipeline,
    pub(super) marker_buffer: &'a wgpu::Buffer,
    pub(super) ground_pipeline: &'a wgpu::RenderPipeline,
    pub(super) effect_pipeline: &'a wgpu::RenderPipeline,
    pub(super) fog_effect_pipeline: &'a wgpu::RenderPipeline,
    pub(super) camera: &'a wgpu::BindGroup,
    pub(super) terrain_buffer: &'a wgpu::Buffer,
    pub(super) terrain_fog_buffer: &'a wgpu::Buffer,
    pub(super) fog: &'a wgpu::BindGroup,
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

pub(super) fn draw_geometry(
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
        fog_effect_pipeline,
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
            } else if let Draw::WorldSurfaceEffect(range) = command {
                if geometry.fog.is_some() {
                    pass.set_pipeline(fog_effect_pipeline);
                    pass.set_vertex_buffer(1, marker_buffer.slice(..));
                    pass.set_bind_group(2, fog, &[]);
                } else {
                    pass.set_pipeline(effect_pipeline);
                }
                pass.set_vertex_buffer(0, dynamic_buffer.slice(..));
                pass.draw(range.clone(), 0..1);
            }
        }
        sprites.draw_terrain_shadows(pass, camera);
        sprites.draw(pass, camera);
        draw_dynamic(
            pass,
            &geometry.textures,
            world,
            DynamicResources {
                pipeline,
                effect_pipeline,
                fog_effect_pipeline,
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
        &geometry.textures,
        overlay,
        DynamicResources {
            pipeline,
            effect_pipeline,
            fog_effect_pipeline,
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
            Draw::Texture(run) => sprites.draw_overlay(pass, camera, textures, run.clone()),
        }
    }
}
