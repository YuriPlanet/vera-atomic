// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached world-space terrain and dynamically ordered colored geometry.
mod lighting;
#[cfg(feature = "window")]
mod limit;
mod markers;
mod terrain_geometry;
pub use markers::{UNOWNED_RGB, marker_offsets, marker_opacity, marker_rgb};
#[cfg(feature = "window")]
pub(crate) mod wave;
use crate::terrain::TerrainIndex;
use crate::{Camera, HALF_HEIGHT, HALF_WIDTH, entity_xy, project_cell, project_entity};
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
    pub light_corners: [u32; 4],
    pub ramp_corners: u32,
}

pub struct TerrainTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub depth: Vec<u8>,
    pub indices: Vec<u16>,
    pub palette: Vec<u8>,
}

fn vertex(world: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex {
        position: world,
        color,
        depth: 0.0,
    }
}

#[cfg(feature = "window")]
pub(crate) use lighting::linear_rgba;

pub(crate) fn polygon(out: &mut Vec<Vertex>, points: &[[f32; 2]], color: [f32; 4]) {
    for i in 1..points.len() - 1 {
        for p in [points[0], points[i], points[i + 1]] {
            out.push(vertex(p, color));
        }
    }
}

pub(crate) fn line(out: &mut Vec<Vertex>, a: [f32; 2], b: [f32; 2], width: f32, color: [f32; 4]) {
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

/// Clip the parameter interval before walking a long dashed segment.
/// Distances and direction use the caller's screen or world coordinates.
#[cfg(feature = "window")]
pub(crate) fn clip_distances(
    a: [f32; 2],
    unit: [f32; 2],
    length: f32,
    lo: [f32; 2],
    hi: [f32; 2],
    margin: f32,
) -> Option<(f32, f32)> {
    let (mut first, mut last) = (0f32, length);
    for axis in 0..2 {
        let l = lo[axis] - margin - a[axis];
        let h = hi[axis] + margin - a[axis];
        if unit[axis] == 0. {
            if l > 0. || h < 0. {
                return None;
            }
            continue;
        }
        let (l, h) = (l / unit[axis], h / unit[axis]);
        first = first.max(l.min(h));
        last = last.min(l.max(h));
    }
    (first < last).then_some((first, last))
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
    light_centers: HashMap<(i32, i32), [f32; 4]>,
    bounds: Vec<([f32; 2], [f32; 2])>,
    depth_range: [f32; 2],
    #[cfg(feature = "window")]
    fog_coordinates: Vec<[f32; 4]>,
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
    #[cfg(feature = "window")]
    Backdrop {
        rect: [u32; 4],
        sigma: u16,
    },
    Terrain(Range<u32>),
    SurfaceEffect(Range<u32>),
    #[cfg(feature = "window")]
    WorldSurfaceEffect(Range<u32>),
    Dynamic(Range<u32>),
    Effect(Range<u32>),
    #[cfg(feature = "window")]
    WorldEffect(Range<u32>),
    Texture(Range<usize>),
}

/// Screen overlay quad in projected coordinates, with normalized texture coordinates.
#[derive(Clone)]
pub struct OverlayTexture {
    pub frame: std::sync::Arc<crate::sprite::SpriteFrame>,
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}
/// World-pixel intensity stamp. 127 is neutral and zero is black.
#[cfg(feature = "window")]
pub(crate) const MAX_LIGHT_STAMPS: usize = 512;

#[cfg(feature = "window")]
#[derive(Clone)]
pub(crate) struct LightStamp {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub indices: std::sync::Arc<[u8]>,
    pub color: [u8; 3],
}

pub struct Geometry<'a> {
    pub vertices: Vec<Vertex>,
    pub commands: Vec<Draw>,
    pub textures: Vec<OverlayTexture>,
    pub sprites: &'a crate::sprite::SpriteScene,
    pub depth_range: [f32; 2],
    pub(crate) depth_mode: crate::sprite::DepthMode,
    highest_band: crate::sprite::DisplayBand,
    pub(crate) world_clip: Option<([f32; 4], usize)>,
    pub vxl_fxaa: bool,
    pub(crate) fog: Option<FogRender>,
    #[cfg(feature = "window")]
    pub(crate) light_stamps: Vec<LightStamp>,
    #[cfg(feature = "window")]
    pub dropped_stamps: usize,
    #[cfg(feature = "window")]
    pub(crate) fog_markers: Vec<[f32; 3]>,
    #[cfg(feature = "window")]
    pub(crate) world_effect_vertices: usize,
    #[cfg(feature = "window")]
    pub(crate) waves: Vec<wave::Sample>,
    #[cfg(feature = "window")]
    pub dropped_waves: usize,
}

/// Shared per-frame upper bound for authored world effect geometry.
#[cfg(feature = "window")]
pub(crate) const MAX_WORLD_EFFECT_VERTICES: usize = 65_532;

/// Presentation-only observer grid and visual parameters.
#[derive(Clone)]
pub struct FogRender {
    pub smooth_edges: bool,
    pub view: engine_render_proto::fog::FogView,
    pub shroud_color: [u8; 3],
    pub fog_opacity: f32,
    #[cfg(feature = "app")]
    pub shroud_mask: Option<Arc<crate::visuals::FogMask>>,
    #[cfg(feature = "app")]
    pub fog_mask: Option<Arc<crate::visuals::FogMask>>,
}

impl FogRender {
    pub fn new(
        view: engine_render_proto::fog::FogView,
        shroud_color: [u8; 3],
        fog_opacity: f32,
    ) -> Self {
        Self {
            smooth_edges: false,
            view,
            shroud_color,
            fog_opacity,
            #[cfg(feature = "app")]
            shroud_mask: None,
            #[cfg(feature = "app")]
            fog_mask: None,
        }
    }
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
            highest_band: Default::default(),
            world_clip: None,
            vxl_fxaa: true,
            fog: None,
            #[cfg(feature = "window")]
            light_stamps: Vec::new(),
            #[cfg(feature = "window")]
            dropped_stamps: 0,
            #[cfg(feature = "window")]
            fog_markers: Vec::new(),
            #[cfg(feature = "window")]
            world_effect_vertices: 0,
            #[cfg(feature = "window")]
            waves: Vec::new(),
            #[cfg(feature = "window")]
            dropped_waves: 0,
        }
    }

    #[cfg(feature = "window")]
    pub(crate) fn stamp(&mut self, stamp: LightStamp) {
        if self.light_stamps.len() < MAX_LIGHT_STAMPS {
            self.light_stamps.push(stamp);
        } else {
            self.dropped_stamps += 1;
        }
    }

    /// Attach an observer-local grid to world draws. HUD draws remain unaffected.
    pub fn set_fog(&mut self, fog: Option<FogRender>) {
        self.fog = fog;
    }

    /// The scene's view-depth baseline; world projection still uses absolute z.
    pub fn depth_at(&self, position: [f32; 3]) -> f32 {
        self.depth_mode.at(position)
    }
    /// Pack only occupied display bands above the ground interval. One
    /// depth unit of padding at each end keeps adjacent bands disjoint.
    #[cfg(feature = "window")]
    pub(crate) fn depth_stride(&self) -> f32 {
        (self.depth_range[1] - self.depth_range[0] + 2.0).max(1.0)
    }

    #[cfg(feature = "window")]
    pub(crate) fn camera_uniform(&self, camera: &Camera) -> [f32; 8] {
        let intervals = 1. + f32::from(self.highest_band.interval());
        [
            camera.center[0],
            camera.center[1],
            camera.zoom,
            0.,
            camera.size[0],
            camera.size[1],
            self.depth_range[0] - 1.,
            1. / (self.depth_stride() * intervals),
        ]
    }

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
        // A contiguous run shares the material. Never merge across the scissor boundary.
        if !self
            .world_clip
            .is_some_and(|(_, end)| end == self.commands.len())
            && let Some(Draw::Texture(run)) = self.commands.last_mut()
            && run.end == index
            && std::sync::Arc::ptr_eq(&self.textures[run.start].frame, &texture.frame)
        {
            run.end += 1;
        } else {
            self.commands.push(Draw::Texture(index..index + 1));
        }
        self.textures.push(texture);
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

    /// Append a world effect with per-vertex world coordinates for fog sampling.
    #[cfg(feature = "window")]
    pub(crate) fn world_effect_remaining(&self) -> usize {
        MAX_WORLD_EFFECT_VERTICES.saturating_sub(self.world_effect_vertices)
    }

    #[cfg(feature = "window")]
    pub(crate) fn append_world_effect(&mut self, vertices: &[Vertex], fog: &[[f32; 2]]) {
        self.world_triangles(vertices, fog, Draw::WorldEffect, false);
    }
    #[cfg(feature = "window")]
    pub(crate) fn append_emission(&mut self, vertices: &[Vertex], fog: &[[f32; 2]]) {
        self.world_triangles(vertices, fog, Draw::WorldEffect, true);
    }
    #[cfg(feature = "window")]
    pub(crate) fn append_world_surface_effect(&mut self, vertices: &[Vertex], fog: &[[f32; 2]]) {
        self.world_triangles(vertices, fog, Draw::WorldSurfaceEffect, false);
    }
    #[cfg(feature = "window")]
    pub(crate) fn needs_markers(&self) -> bool {
        self.fog.is_some() || self.world_effect_vertices > 0
    }
    #[cfg(feature = "window")]
    fn world_triangles(
        &mut self,
        vertices: &[Vertex],
        fog: &[[f32; 2]],
        draw: fn(std::ops::Range<u32>) -> Draw,
        emission: bool,
    ) {
        if vertices.is_empty()
            || vertices.len() > self.world_effect_remaining()
            || vertices.len() != fog.len()
            || vertices.iter().any(|v| !v.depth.is_finite())
            || fog.iter().flatten().any(|v| !v.is_finite())
        {
            return;
        }
        let start = self.vertices.len();
        self.append_depth_vertices(vertices.iter().copied(), draw);
        self.world_effect_vertices += vertices.len();
        self.fog_markers.resize(start, [0.0; 3]);
        // Marker shader uses 2 for normal coverage, 3 for additive light.
        let blend = if emission { 3. } else { 2. };
        self.fog_markers
            .extend(fog.iter().map(|p| [p[0], p[1], blend]));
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
        #[cfg(feature = "window")]
        (Some(Draw::WorldEffect(a)), Draw::WorldEffect(b))
        | (Some(Draw::WorldSurfaceEffect(a)), Draw::WorldSurfaceEffect(b))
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
    #[cfg(feature = "window")]
    let mut marker_ranges = Vec::new();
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
        let [r, g, b] = marker_rgb(entity.identity.display_house());
        let color = [r, g, b, marker_opacity(entity, visual_alpha)];
        #[cfg(feature = "window")]
        let marker_start = vertices.len();
        polygon(
            &mut vertices,
            &marker_offsets(entity.facing).map(|offset| [p[0] + offset[0], p[1] + offset[1]]),
            color,
        );
        #[cfg(feature = "window")]
        if frame.fog.is_some() {
            marker_ranges.push((marker_start..vertices.len(), entity_xy(entity)));
        }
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
                1.0 / camera.zoom,
                [1.0; 4],
            );
        }
    }
    if overlay_start < vertices.len() as u32 {
        push_draw(
            &mut commands,
            Draw::Dynamic(overlay_start..vertices.len() as u32),
        );
    }
    #[cfg(feature = "window")]
    let mut fog_markers = if frame.fog.is_some() {
        vec![[0.0; 3]; vertices.len()]
    } else {
        Vec::new()
    };
    #[cfg(feature = "window")]
    for (range, position) in marker_ranges {
        fog_markers[range].fill([position[0], position[1], 1.0]);
    }
    Geometry {
        vertices,
        commands,
        textures: Vec::new(),
        world_clip: None,
        vxl_fxaa: true,
        fog: None,
        #[cfg(feature = "window")]
        light_stamps: Vec::new(),
        #[cfg(feature = "window")]
        dropped_stamps: 0,
        #[cfg(feature = "window")]
        fog_markers,
        #[cfg(feature = "window")]
        world_effect_vertices: 0,
        #[cfg(feature = "window")]
        waves: Vec::new(),
        #[cfg(feature = "window")]
        dropped_waves: 0,
        sprites,
        depth_range: terrain.depth_range,
        highest_band: Default::default(),
        depth_mode: if terrain.texture.is_some() {
            crate::sprite::DepthMode::Art
        } else {
            crate::sprite::DepthMode::Placeholder
        },
    }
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
    let empty = BTreeSet::new();
    build_with_sprites_and_hidden(
        camera,
        index,
        terrain,
        (scene.0, scene.1, scene.2, &empty),
        selected,
        drag,
        patrol,
    )
}

/// Build the current frame with authored sprites while also suppressing
/// fallback markers for hidden entities such as pending blueprints.
pub fn build_with_sprites_and_hidden<'a>(
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    scene: (
        &RenderFramePacket,
        &[Option<i64>],
        &'a crate::sprite::SpriteScene,
        &BTreeSet<Handle>,
    ),
    selected: &BTreeSet<Handle>,
    drag: Option<([f32; 2], [f32; 2])>,
    patrol: &[(i32, i32)],
) -> Geometry<'a> {
    let (frame, alpha, sprites, hidden) = scene;
    let sprite_handles: BTreeSet<_> = sprites
        .instances
        .iter()
        .map(|sprite| sprite.entity)
        .chain(hidden.iter().copied())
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
    let depth_references = crate::sprite::depth::References::new(sprites);
    for instance in &sprites.instances {
        geometry.highest_band = geometry.highest_band.max(instance.band);
        let base = geometry.depth_at(instance.position) + instance.depth_offset;
        let range = instance.frame.depth_range();
        let correction =
            crate::sprite::depth::correction_range(instance, depth_references.bottom(instance));
        geometry.depth_range[0] = geometry.depth_range[0].min(base + range[0] + correction[0]);
        geometry.depth_range[1] = geometry.depth_range[1].max(base + range[1] + correction[1]);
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
