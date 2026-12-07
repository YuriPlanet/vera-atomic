// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached world-space terrain and dynamically ordered colored geometry.
mod lighting;
#[cfg(feature = "window")]
mod limit;
use crate::terrain::TerrainIndex;
use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH, entity_xy, facing_direction, project_cell, project_entity,
};
#[cfg(feature = "window")]
use bytemuck::{Pod, Zeroable};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket, terrain_art::TerrainArt};
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "window", derive(Pod, Zeroable))]
pub struct Vertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
    pub depth: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "window", derive(Pod, Zeroable))]
pub struct TextureVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub depth: f32,
    pub lighting: [f32; 4],
}

pub struct TerrainTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub depth: Vec<u8>,
}

fn vertex(world: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex {
        position: world,
        color,
        depth: 0.0,
    }
}

fn polygon(out: &mut Vec<Vertex>, points: &[[f32; 2]], color: [f32; 4]) {
    for i in 1..points.len() - 1 {
        for p in [points[0], points[i], points[i + 1]] {
            out.push(vertex(p, color));
        }
    }
}

fn line(out: &mut Vec<Vertex>, a: [f32; 2], b: [f32; 2], width: f32, color: [f32; 4]) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]).max(0.001);
    let n = [-d[1] / length * width / 2.0, d[0] / length * width / 2.0];
    polygon(
        out,
        &[
            [a[0] + n[0], a[1] + n[1]],
            [b[0] + n[0], b[1] + n[1]],
            [b[0] - n[0], b[1] - n[1]],
            [a[0] - n[0], a[1] - n[1]],
        ],
        color,
    );
}

fn visible(camera: &Camera, p: [f32; 2], radius: f32) -> bool {
    let p = camera.screen(p);
    let r = radius * camera.zoom;
    p[0] >= -r && p[0] <= camera.size[0] + r && p[1] >= -r && p[1] <= camera.size[1] + r
}

/// Counts work over one scene, including any recreated cache or GPU.
#[derive(Clone, Default)]
pub struct CacheStats(Arc<CacheCounts>);
#[derive(Default)]
struct CacheCounts {
    builds: AtomicUsize,
    uploads: AtomicUsize,
}
impl CacheStats {
    pub fn builds(&self) -> usize {
        self.0.builds.load(Ordering::Relaxed)
    }
    pub fn uploads(&self) -> usize {
        self.0.uploads.load(Ordering::Relaxed)
    }
    #[cfg(feature = "window")]
    pub(crate) fn uploaded(&self) {
        self.0.uploads.fetch_add(1, Ordering::Relaxed);
    }
}
/// Immutable projected terrain geometry, sorted by the original painter key.
pub struct StaticGeometry {
    vertices: Vec<Vertex>,
    unlit_colors: Vec<[f32; 4]>,
    texture_vertices: Vec<TextureVertex>,
    texture: Option<TerrainTexture>,
    keys: Vec<(i64, u8, usize)>,
    light_buckets: HashMap<(i32, i32), Vec<usize>>,
    bounds: Vec<([f32; 2], [f32; 2])>,
    depth_range: [f32; 2],
}

/// Procedural grid colors, independent of gameplay rule types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridMaterial {
    #[default]
    Default,
    Water,
    Beach,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Draw {
    Terrain(Range<u32>),
    SurfaceEffect(Range<u32>),
    Dynamic(Range<u32>),
    Effect(Range<u32>),
    Texture(usize),
}

/// Screen overlay quad in projected coordinates, with normalized texture coordinates.
#[derive(Clone)]
pub struct OverlayTexture {
    pub frame: std::sync::Arc<crate::sprite::SpriteFrame>,
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}
pub struct Geometry<'a> {
    pub vertices: Vec<Vertex>,
    pub commands: Vec<Draw>,
    pub textures: Vec<OverlayTexture>,
    pub sprites: &'a crate::sprite::SpriteScene,
    pub depth_range: [f32; 2],
    pub(crate) depth_mode: crate::sprite::DepthMode,
    pub(crate) world_clip: Option<([f32; 4], usize)>,
}

impl<'a> Geometry<'a> {
    /// Empty placeholder-scene geometry, useful when composing overlays.
    pub fn empty(sprites: &'a crate::sprite::SpriteScene) -> Self {
        Self {
            vertices: Vec::new(),
            commands: Vec::new(),
            textures: Vec::new(),
            sprites,
            depth_range: [0.0, 1.0],
            depth_mode: crate::sprite::DepthMode::Placeholder,
            world_clip: None,
        }
    }

    /// The scene's view-depth baseline; world projection still uses absolute z.
    pub fn depth_at(&self, position: [f32; 3]) -> f32 {
        self.depth_mode.at(position)
    }
    /// Append already-projected triangles to the final, depth-independent overlay.
    pub fn append_overlay(&mut self, vertices: &[Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let start = self.vertices.len() as u32;
        self.vertices.extend_from_slice(vertices);
        self.append_command(Draw::Dynamic(start..self.vertices.len() as u32));
    }

    /// Freeze the world/HUD boundary and clip the former in physical pixels.
    /// Call once after all world geometry, before appending any HUD draws.
    pub fn set_world_clip(&mut self, rect: [f32; 4]) {
        self.world_clip = Some((rect, self.commands.len()));
    }

    fn append_command(&mut self, command: Draw) {
        if self
            .world_clip
            .is_some_and(|(_, boundary)| boundary == self.commands.len())
        {
            self.commands.push(command);
        } else {
            push_draw(&mut self.commands, command);
        }
    }

    /// Preserve ordering relative to colored overlay primitives.
    pub fn append_texture(&mut self, texture: OverlayTexture) {
        let index = self.textures.len();
        self.textures.push(texture);
        self.commands.push(Draw::Texture(index));
    }

    /// Append already-projected triangles to the depth-tested transparent stage.
    pub fn append_effect(&mut self, vertices: &[Vertex], depth: f32) {
        if !depth.is_finite() || vertices.is_empty() {
            return;
        }
        self.append_depth_vertices(
            vertices.iter().map(|vertex| Vertex { depth, ..*vertex }),
            Draw::Effect,
        );
    }

    /// Append a depth-tested surface effect whose vertices carry sampled depth.
    pub fn append_surface_effect(&mut self, vertices: &[Vertex]) {
        if !vertices.is_empty() && vertices.iter().all(|vertex| vertex.depth.is_finite()) {
            self.append_depth_vertices(vertices.iter().copied(), Draw::SurfaceEffect);
        }
    }

    fn append_depth_vertices(
        &mut self,
        vertices: impl IntoIterator<Item = Vertex>,
        pass: impl FnOnce(Range<u32>) -> Draw,
    ) {
        let start = self.vertices.len() as u32;
        for vertex in vertices {
            self.depth_range[0] = self.depth_range[0].min(vertex.depth);
            self.depth_range[1] = self.depth_range[1].max(vertex.depth);
            self.vertices.push(vertex);
        }
        self.append_command(pass(start..self.vertices.len() as u32));
    }
}

fn depth_range(depths: impl Iterator<Item = f32>) -> [f32; 2] {
    let mut range = [f32::INFINITY, f32::NEG_INFINITY];
    for z in depths {
        range[0] = range[0].min(z - 240.0);
        range[1] = range[1].max(z + 15.0);
    }
    if range[0].is_finite() {
        range
    } else {
        [0.0, 1.0]
    }
}

fn terrain_keys(terrain: &TerrainPacket) -> Vec<(i64, u8, usize)> {
    let mut keys: Vec<_> = terrain
        .cells
        .iter()
        .enumerate()
        .map(|(i, c)| ((i64::from(c.x) + i64::from(c.y) + 1) * 1024, 0, i))
        .collect();
    keys.sort_unstable();
    keys
}

impl StaticGeometry {
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    pub fn texture_vertices(&self) -> &[TextureVertex] {
        &self.texture_vertices
    }

    pub fn texture(&self) -> Option<&TerrainTexture> {
        self.texture.as_ref()
    }

    /// Number of vertices addressed by terrain draw ranges in either path.
    pub fn terrain_vertex_count(&self) -> usize {
        self.keys.len() * 6
    }

    /// Pack one bounded map-lifetime atlas and retain the existing painter order.
    pub fn with_art(
        terrain: &TerrainPacket,
        art: &TerrainArt,
        stats: &CacheStats,
    ) -> Result<Self, crate::TerrainArtError> {
        crate::terrain_art::validate(terrain, art)?;
        let atlas = crate::terrain_art::pack(art)?;
        let keys = terrain_keys(terrain);
        let mut vertices = Vec::with_capacity(keys.len() * 6);
        for &(_, _, i) in &keys {
            let tile_index = art.cells[i] as usize;
            let tile = &art.tiles[tile_index];
            let (min, max) = crate::terrain_art::rect(&terrain.cells[i], tile);
            let [x, y] = atlas.origins[tile_index];
            let depth = crate::terrain_art::base_depth(&terrain.cells[i]);
            let uv_min = [
                x as f32 / atlas.width as f32,
                y as f32 / atlas.height as f32,
            ];
            let uv_max = [
                (x + tile.width) as f32 / atlas.width as f32,
                (y + tile.height) as f32 / atlas.height as f32,
            ];
            let corners = [
                TextureVertex {
                    position: min,
                    uv: uv_min,
                    depth,
                    lighting: [1.0; 4],
                },
                TextureVertex {
                    position: [max[0], min[1]],
                    uv: [uv_max[0], uv_min[1]],
                    depth,
                    lighting: [1.0; 4],
                },
                TextureVertex {
                    position: max,
                    uv: uv_max,
                    depth,
                    lighting: [1.0; 4],
                },
                TextureVertex {
                    position: [min[0], max[1]],
                    uv: [uv_min[0], uv_max[1]],
                    depth,
                    lighting: [1.0; 4],
                },
            ];
            vertices.extend_from_slice(&[
                corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
            ]);
        }
        let bounds = vertices
            .chunks(128 * 6)
            .map(|chunk| {
                let mut min = [f32::INFINITY; 2];
                let mut max = [f32::NEG_INFINITY; 2];
                for v in chunk {
                    for axis in 0..2 {
                        min[axis] = min[axis].min(v.position[axis]);
                        max[axis] = max[axis].max(v.position[axis]);
                    }
                }
                (min, max)
            })
            .collect();
        stats.0.builds.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            vertices: Vec::new(),
            unlit_colors: Vec::new(),
            light_buckets: lighting::buckets(terrain, &keys),
            texture_vertices: vertices,
            texture: Some(TerrainTexture {
                width: atlas.width,
                height: atlas.height,
                rgba: atlas.rgba,
                depth: atlas.depth,
            }),
            keys,
            bounds,
            depth_range: depth_range(terrain.cells.iter().map(crate::terrain_art::base_depth)),
        })
    }

    pub fn new(terrain: &TerrainPacket, stats: &CacheStats) -> Self {
        Self::with_grid_materials(terrain, stats, |_, _| GridMaterial::Default)
    }

    /// Build grid placeholder colors from immutable map materials at scene load.
    /// Missing materials use the ordinary placeholder color.
    pub fn with_grid_materials(
        terrain: &TerrainPacket,
        stats: &CacheStats,
        material: impl Fn(i32, i32) -> GridMaterial,
    ) -> Self {
        stats.0.builds.fetch_add(1, Ordering::Relaxed);
        let keys = terrain_keys(terrain);
        let mut vertices = Vec::with_capacity(keys.len() * 6);
        for &(_, _, i) in &keys {
            let c = &terrain.cells[i];
            let p = project_cell(c.x, c.y, c.height);
            let shade = (f32::from(c.height) * 0.025).clamp(-0.15, 0.2);
            let base = if c.blocked {
                [0.35, 0.27, 0.22]
            } else {
                match material(c.x, c.y) {
                    GridMaterial::Water => [0.16, 0.32, 0.48],
                    GridMaterial::Beach => [0.55, 0.48, 0.30],
                    GridMaterial::Default => [0.24, 0.41, 0.28],
                }
            };
            let color = [base[0] + shade, base[1] + shade, base[2] + shade, 1.0];
            let start = vertices.len();
            polygon(
                &mut vertices,
                &[
                    [p[0], p[1] - HALF_HEIGHT + 0.5],
                    [p[0] + HALF_WIDTH - 0.5, p[1]],
                    [p[0], p[1] + HALF_HEIGHT - 0.5],
                    [p[0] - HALF_WIDTH + 0.5, p[1]],
                ],
                color,
            );
            let depth = crate::terrain_art::placeholder_depth(c);
            for vertex in &mut vertices[start..] {
                vertex.depth = depth;
            }
        }
        let bounds = vertices
            .chunks(128 * 6)
            .map(|chunk| {
                let mut min = [f32::INFINITY; 2];
                let mut max = [f32::NEG_INFINITY; 2];
                for v in chunk {
                    for axis in 0..2 {
                        min[axis] = min[axis].min(v.position[axis]);
                        max[axis] = max[axis].max(v.position[axis]);
                    }
                }
                (min, max)
            })
            .collect();
        let unlit_colors = vertices
            .as_chunks::<6>()
            .0
            .iter()
            .map(|v| v[0].color)
            .collect();
        Self {
            vertices,
            unlit_colors,
            light_buckets: lighting::buckets(terrain, &keys),
            texture_vertices: Vec::new(),
            texture: None,
            keys,
            bounds,
            depth_range: depth_range(
                terrain
                    .cells
                    .iter()
                    .map(crate::terrain_art::placeholder_depth),
            ),
        }
    }
}
fn push_draw(commands: &mut Vec<Draw>, draw: Draw) {
    match (commands.last_mut(), &draw) {
        (Some(Draw::Terrain(a)), Draw::Terrain(b))
        | (Some(Draw::SurfaceEffect(a)), Draw::SurfaceEffect(b))
        | (Some(Draw::Dynamic(a)), Draw::Dynamic(b))
        | (Some(Draw::Effect(a)), Draw::Effect(b))
            if a.end == b.start =>
        {
            a.end = b.end
        }
        _ => commands.push(draw),
    }
}
fn draw_terrain(
    commands: &mut Vec<Draw>,
    terrain: &StaticGeometry,
    camera: &Camera,
    start: usize,
    end: usize,
) {
    if start >= end {
        return;
    }
    let lo = camera.world([0.0, 0.0]);
    let hi = camera.world(camera.size);
    let start_chunk = start / 128;
    let end_chunk = (end - 1) / 128;
    for (offset, &(min, max)) in terrain.bounds[start_chunk..=end_chunk].iter().enumerate() {
        if max[0] < lo[0] || max[1] < lo[1] || min[0] > hi[0] || min[1] > hi[1] {
            continue;
        }
        let chunk = start_chunk + offset;
        let a = start.max(chunk * 128);
        let b = end.min((chunk + 1) * 128);
        push_draw(commands, Draw::Terrain((a * 6) as u32..(b * 6) as u32));
    }
}
/// Build dynamic world-space geometry and merge its draw ranges with static terrain.
pub fn build(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    scene: (&RenderFramePacket, &[Option<i64>]),
    selected: &BTreeSet<Handle>,
    drag: Option<([f32; 2], [f32; 2])>,
    patrol: &[(i32, i32)],
) -> Geometry<'static> {
    static EMPTY: crate::sprite::SpriteScene = crate::sprite::SpriteScene {
        instances: Vec::new(),
    };
    build_inner(
        camera,
        index,
        terrain,
        (scene.0, scene.1, &EMPTY, None),
        selected,
        drag,
        patrol,
    )
}

fn build_inner<'a>(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    scene: (
        &RenderFramePacket,
        &[Option<i64>],
        &'a crate::sprite::SpriteScene,
        Option<&BTreeSet<Handle>>,
    ),
    selected: &BTreeSet<Handle>,
    drag: Option<([f32; 2], [f32; 2])>,
    patrol: &[(i32, i32)],
) -> Geometry<'a> {
    let (frame, visual_alpha, sprites, excluded) = scene;
    let mut objects = Vec::with_capacity(frame.entities.len());
    for (i, entity) in frame.entities.iter().enumerate() {
        if excluded.is_some_and(|handles| handles.contains(&entity.handle)) {
            continue;
        }
        let [x, y] = entity_xy(entity);
        if visible(camera, project_entity(entity), 50.0) {
            objects.push((((x + y) * 1024.0) as i64, 1_u8, i));
        }
    }
    objects.sort_unstable();
    let mut vertices = Vec::with_capacity(objects.len() * 9);
    let mut commands = Vec::new();
    let mut terrain_cursor = 0;
    for key in objects {
        let next = terrain.keys.partition_point(|k| *k < key);
        draw_terrain(&mut commands, terrain, camera, terrain_cursor, next);
        terrain_cursor = next;
        let start = vertices.len() as u32;
        let i = key.2;
        let entity = &frame.entities[i];
        let p = project_entity(entity);
        if selected.contains(&entity.handle) {
            let diamond = [
                [p[0], p[1] - 10.0],
                [p[0] + 17.0, p[1]],
                [p[0], p[1] + 10.0],
                [p[0] - 17.0, p[1]],
            ];
            for j in 0..4 {
                line(
                    &mut vertices,
                    diamond[j],
                    diamond[(j + 1) % 4],
                    2.0 / camera.zoom,
                    [1.0, 1.0, 0.2, 1.0],
                );
            }
        }
        let [r, g, b] = marker_rgb(entity.house);
        let color = [r, g, b, marker_opacity(entity, visual_alpha)];
        polygon(
            &mut vertices,
            &marker_offsets(entity.facing).map(|offset| [p[0] + offset[0], p[1] + offset[1]]),
            color,
        );
        push_draw(&mut commands, Draw::Dynamic(start..vertices.len() as u32));
    }
    draw_terrain(
        &mut commands,
        terrain,
        camera,
        terrain_cursor,
        terrain.keys.len(),
    );
    let overlay_start = vertices.len() as u32;
    let path: Vec<_> = patrol
        .iter()
        .map(|&(x, y)| project_cell(x, y, index.height(x, y)))
        .collect();
    for segment in path.windows(2) {
        line(
            &mut vertices,
            segment[0],
            segment[1],
            2.0 / camera.zoom,
            [1.0, 0.8, 0.1, 1.0],
        );
    }
    for p in path {
        polygon(
            &mut vertices,
            &[
                [p[0], p[1] - 4.0 / camera.zoom],
                [p[0] + 4.0 / camera.zoom, p[1]],
                [p[0], p[1] + 4.0 / camera.zoom],
                [p[0] - 4.0 / camera.zoom, p[1]],
            ],
            [1.0, 0.8, 0.1, 1.0],
        );
    }
    if let Some((a, b)) = drag {
        let a = camera.world(a);
        let b = camera.world(b);
        let corners = [a, [b[0], a[1]], b, [a[0], b[1]]];
        for j in 0..4 {
            line(
                &mut vertices,
                corners[j],
                corners[(j + 1) % 4],
                1.5 / camera.zoom,
                [0.9, 1.0, 0.4, 1.0],
            );
        }
    }
    if overlay_start < vertices.len() as u32 {
        push_draw(
            &mut commands,
            Draw::Dynamic(overlay_start..vertices.len() as u32),
        );
    }
    Geometry {
        vertices,
        commands,
        textures: Vec::new(),
        world_clip: None,
        sprites,
        depth_range: terrain.depth_range,
        depth_mode: if terrain.texture.is_some() {
            crate::sprite::DepthMode::Art
        } else {
            crate::sprite::DepthMode::Placeholder
        },
    }
}

/// World-pixel offsets of the client marker from the projected entity anchor.
pub fn marker_offsets(facing: u16) -> [[f32; 2]; 3] {
    let [x, y] = facing_direction(facing);
    let [sx, sy] = [-y, x];
    [
        [x * 10.0, y * 10.0 - 4.0],
        [-x * 7.0 + sx * 6.0, -y * 7.0 + sy * 6.0 - 4.0],
        [-x * 7.0 - sx * 6.0, -y * 7.0 - sy * 6.0 - 4.0],
    ]
}

/// Spread the 32 player slots evenly around the hue wheel.
pub fn marker_rgb(house: u32) -> [f32; 3] {
    let hue = (house % 32) as f32 / 32.0 * 6.0;
    let mid = 0.25 + 0.65 * (1.0 - (hue % 2.0 - 1.0).abs());
    match hue as u32 {
        0 => [0.9, mid, 0.25],
        1 => [mid, 0.9, 0.25],
        2 => [0.25, 0.9, mid],
        3 => [0.25, mid, 0.9],
        4 => [mid, 0.25, 0.9],
        _ => [0.9, 0.25, mid],
    }
}

pub fn marker_opacity(entity: &engine_render_proto::Entity, visual_alpha: &[Option<i64>]) -> f32 {
    let alpha = visual_alpha
        .get(entity.template_id as usize)
        .copied()
        .flatten()
        .unwrap_or(if entity.blueprint_pending {
            1_i64 << 31
        } else {
            1_i64 << 32
        });
    (alpha.clamp(0, 1_i64 << 32) as f64 / (1_u64 << 32) as f64) as f32
}

/// Build the current frame using authored sprite frames instead of placeholders.
pub fn build_with_sprites<'a>(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    scene: (
        &RenderFramePacket,
        &[Option<i64>],
        &'a crate::sprite::SpriteScene,
    ),
    selected: &BTreeSet<Handle>,
    drag: Option<([f32; 2], [f32; 2])>,
    patrol: &[(i32, i32)],
) -> Geometry<'a> {
    let (frame, alpha, sprites) = scene;
    let sprite_handles: BTreeSet<_> = sprites
        .instances
        .iter()
        .map(|sprite| sprite.entity)
        .collect();
    let mut geometry = build_inner(
        camera,
        index,
        terrain,
        (frame, alpha, sprites, Some(&sprite_handles)),
        selected,
        drag,
        patrol,
    );
    for instance in &sprites.instances {
        let base = geometry.depth_at(instance.position);
        let range = instance.frame.depth_range();
        geometry.depth_range[0] = geometry.depth_range[0].min(base + range[0]);
        geometry.depth_range[1] = geometry.depth_range[1].max(base + range[1]);
        if instance.primary && selected.contains(&instance.entity) {
            let p = crate::project(
                instance.position[0],
                instance.position[1],
                instance.position[2],
            );
            let corners = [
                [p[0], p[1] - 10.0],
                [p[0] + 17.0, p[1]],
                [p[0], p[1] + 10.0],
                [p[0] - 17.0, p[1]],
            ];
            let mut outline = Vec::new();
            for j in 0..4 {
                line(
                    &mut outline,
                    corners[j],
                    corners[(j + 1) % 4],
                    2.0 / camera.zoom,
                    [1.0, 1.0, 0.2, 1.0],
                );
            }
            geometry.append_depth_vertices(
                outline.into_iter().map(|vertex| Vertex {
                    depth: base + vertex.position[1] - p[1] + 1.5,
                    ..vertex
                }),
                Draw::Effect,
            );
        }
    }
    geometry
}
#[cfg(test)]
mod tests;
