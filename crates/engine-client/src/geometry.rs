// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached world-space terrain and dynamically ordered colored geometry.
use crate::terrain::TerrainIndex;
use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH, entity_xy, facing_direction, project_cell, project_entity,
};
#[cfg(feature = "window")]
use bytemuck::{Pod, Zeroable};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket, terrain_art::TerrainArt};
use std::{
    collections::BTreeSet,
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
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "window", derive(Pod, Zeroable))]
pub struct TextureVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

pub struct TerrainTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn vertex(world: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex {
        position: world,
        color,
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
    texture_vertices: Vec<TextureVertex>,
    texture: Option<TerrainTexture>,
    keys: Vec<(i64, u8, usize)>,
    bounds: Vec<([f32; 2], [f32; 2])>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Draw {
    Terrain(Range<u32>),
    Dynamic(Range<u32>),
}
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    pub commands: Vec<Draw>,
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
                },
                TextureVertex {
                    position: [max[0], min[1]],
                    uv: [uv_max[0], uv_min[1]],
                },
                TextureVertex {
                    position: max,
                    uv: uv_max,
                },
                TextureVertex {
                    position: [min[0], max[1]],
                    uv: [uv_min[0], uv_max[1]],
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
            texture_vertices: vertices,
            texture: Some(TerrainTexture {
                width: atlas.width,
                height: atlas.height,
                rgba: atlas.rgba,
            }),
            keys,
            bounds,
        })
    }

    pub fn new(terrain: &TerrainPacket, stats: &CacheStats) -> Self {
        stats.0.builds.fetch_add(1, Ordering::Relaxed);
        let keys = terrain_keys(terrain);
        let mut vertices = Vec::with_capacity(keys.len() * 6);
        for &(_, _, i) in &keys {
            let c = &terrain.cells[i];
            let p = project_cell(c.x, c.y, c.height);
            let shade = (f32::from(c.height) * 0.025).clamp(-0.15, 0.2);
            let color = if c.blocked {
                [0.35 + shade, 0.27 + shade, 0.22 + shade, 1.0]
            } else {
                [0.24 + shade, 0.41 + shade, 0.28 + shade, 1.0]
            };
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
        Self {
            vertices,
            texture_vertices: Vec::new(),
            texture: None,
            keys,
            bounds,
        }
    }
}
fn push_draw(commands: &mut Vec<Draw>, draw: Draw) {
    match (commands.last_mut(), &draw) {
        (Some(Draw::Terrain(a)), Draw::Terrain(b)) | (Some(Draw::Dynamic(a)), Draw::Dynamic(b))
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
) -> Geometry {
    let (frame, visual_alpha) = scene;
    let mut objects = Vec::with_capacity(frame.entities.len());
    for (i, entity) in frame.entities.iter().enumerate() {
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
        // Spread the 32 player slots evenly around the hue wheel.
        let hue = (entity.house % 32) as f32 / 32.0 * 6.0;
        let mid = 0.25 + 0.65 * (1.0 - (hue % 2.0 - 1.0).abs());
        let mut color = match hue as u32 {
            0 => [0.9, mid, 0.25, 1.0],
            1 => [mid, 0.9, 0.25, 1.0],
            2 => [0.25, 0.9, mid, 1.0],
            3 => [0.25, mid, 0.9, 1.0],
            4 => [mid, 0.25, 0.9, 1.0],
            _ => [0.9, 0.25, mid, 1.0],
        };
        let alpha = visual_alpha
            .get(entity.template_id as usize)
            .copied()
            .flatten()
            .unwrap_or(if entity.blueprint_pending {
                1_i64 << 31
            } else {
                1_i64 << 32
            });
        color[3] = (alpha.clamp(0, 1_i64 << 32) as f64 / (1_u64 << 32) as f64) as f32;
        let dir = facing_direction(entity.facing);
        let side = [-dir[1], dir[0]];
        polygon(
            &mut vertices,
            &[
                [p[0] + dir[0] * 10.0, p[1] + dir[1] * 10.0 - 4.0],
                [
                    p[0] - dir[0] * 7.0 + side[0] * 6.0,
                    p[1] - dir[1] * 7.0 + side[1] * 6.0 - 4.0,
                ],
                [
                    p[0] - dir[0] * 7.0 - side[0] * 6.0,
                    p[1] - dir[1] * 7.0 - side[1] * 6.0 - 4.0,
                ],
            ],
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
    Geometry { vertices, commands }
}
#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{Cell, Entity, Layer, terrain_art::TileImage};

    #[test]
    fn artwork_atlas_has_guard_and_uses_decoded_offsets_at_cell_height() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 2,
                blocked: false,
            }],
        };
        let tile = TileImage {
            width: 2,
            height: 3,
            offset_x: -3,
            offset_y: -12,
            rgba: vec![123; 2 * 3 * 4],
        };
        let art = TerrainArt {
            tiles: vec![tile],
            cells: vec![0],
        };
        let stats = CacheStats::default();
        let cached = StaticGeometry::with_art(&terrain, &art, &stats).unwrap();
        let texture = cached.texture().unwrap();
        assert_eq!((texture.width, texture.height), (4096, 5));
        assert_eq!(&texture.rgba[..4], &[0, 0, 0, 0]);
        let pixel = (texture.width as usize + 1) * 4;
        assert_eq!(&texture.rgba[pixel..pixel + 4], &[123; 4]);
        let vertices = cached.texture_vertices();
        assert_eq!(vertices.len(), 6);
        assert_eq!(cached.terrain_vertex_count(), 6);
        assert!(cached.vertices().is_empty());
        let p = project_cell(0, 0, 2);
        assert_eq!(
            vertices[0].position,
            [p[0] - 30.0 - 3.0, p[1] - 15.0 - 12.0]
        );
        assert_eq!(
            vertices[2].position,
            [vertices[0].position[0] + 2.0, vertices[0].position[1] + 3.0]
        );
        assert_eq!(vertices[0].uv, [1.0 / 4096.0, 1.0 / 5.0]);
        assert_eq!(stats.builds(), 1);
    }

    #[test]
    fn artwork_culling_uses_expanded_image_bounds() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 6,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let art = TerrainArt {
            tiles: vec![TileImage {
                width: 60,
                height: 30,
                offset_x: -160,
                offset_y: -90,
                rgba: vec![255; 60 * 30 * 4],
            }],
            cells: vec![0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let cached = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0, 20.0],
        };
        let geometry = build(
            &camera,
            &index,
            &cached,
            (&RenderFramePacket::default(), &[]),
            &BTreeSet::new(),
            None,
            &[],
        );
        assert_eq!(geometry.commands, vec![Draw::Terrain(0..6)]);
        assert_eq!(
            index.pick_cell(&camera, camera.screen([0.5, 0.5])),
            Some((6, 0))
        );
    }

    #[test]
    fn invalid_artwork_is_rejected_before_static_geometry_is_built() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let stats = CacheStats::default();
        assert!(StaticGeometry::with_art(&terrain, &TerrainArt::default(), &stats).is_err());
        assert_eq!(stats.builds(), 0);
    }

    #[test]
    fn rules_control_alpha_without_affecting_selection() {
        let terrain = TerrainPacket::default();
        let index = TerrainIndex::new(&terrain);
        let cached = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let mut entity = Entity {
            handle: Handle(1),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            appearance: None,
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let visual_alpha = [None, Some(1_i64 << 31), Some(1_i64 << 30)];
        for (template_id, pending, expected) in [
            (0, false, 1.0),
            (0, true, 0.5),
            (0, false, 1.0),
            (1, false, 0.5),
            (2, true, 0.25),
            (2, false, 0.25),
        ] {
            entity.template_id = template_id;
            entity.blueprint_pending = pending;
            let frame = RenderFramePacket {
                frame: 0,
                entities: vec![entity],
                ..Default::default()
            };
            let geometry = build(
                &camera,
                &index,
                &cached,
                (&frame, &visual_alpha),
                &BTreeSet::new(),
                None,
                &[],
            );
            assert_eq!(geometry.vertices.len(), 3);
            assert!(
                geometry
                    .vertices
                    .iter()
                    .all(|vertex| vertex.color[3] == expected)
            );
            let center = camera.screen(project_entity(&entity));
            assert_eq!(
                crate::select(&camera, &frame.entities, center, center),
                BTreeSet::from([entity.handle])
            );
        }
    }

    #[test]
    fn static_geometry_survives_view_frame_selection_and_keeps_depth_ties() {
        let terrain = TerrainPacket {
            cells: vec![
                Cell {
                    x: 0,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 1,
                    y: 0,
                    height: 2,
                    blocked: false,
                },
            ],
        };
        let index = TerrainIndex::new(&terrain);
        let stats = CacheStats::default();
        let cached = StaticGeometry::new(&terrain, &stats);
        assert_eq!(cached.vertices().len(), cached.terrain_vertex_count());
        assert!(cached.texture_vertices().is_empty());
        assert_eq!(stats.builds(), 1);
        let initial = cached.vertices.clone();
        let handle = Handle(17);
        let mut frame = RenderFramePacket {
            frame: 0,
            entities: vec![Entity {
                handle,
                x: 1_i64 << 31,
                y: 1_i64 << 31,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: 0,
                house: 0,
                appearance: None,
                template_id: 0,
                blueprint_pending: true,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let mut camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let first = build(
            &camera,
            &index,
            &cached,
            (&frame, &[]),
            &BTreeSet::new(),
            None,
            &[],
        );
        assert!(first.vertices.iter().all(|v| v.color[3] == 0.5));
        assert_eq!(
            first.commands,
            vec![
                Draw::Terrain(0..6),
                Draw::Dynamic(0..3),
                Draw::Terrain(6..12)
            ]
        );
        camera.center = [10.0, -10.0];
        camera.zoom = 2.0;
        frame.frame += 1;
        let next = build(
            &camera,
            &index,
            &cached,
            (&frame, &[]),
            &BTreeSet::from([handle]),
            Some(([10.0, 10.0], [30.0, 30.0])),
            &[(0, 0)],
        );
        assert!(next.vertices[..24].iter().all(|v| v.color[3] == 1.0));
        assert!(next.vertices[24..27].iter().all(|v| v.color[3] == 0.5));
        assert_eq!(next.commands[0], Draw::Terrain(0..6));
        assert_eq!(next.commands[1], Draw::Dynamic(0..27));
        assert_eq!(next.commands[2], Draw::Terrain(6..12));
        assert_eq!(cached.vertices, initial);
        assert_eq!(stats.builds(), 1);
        assert_eq!(stats.uploads(), 0);
        let _rebuilt = StaticGeometry::new(&terrain, &stats);
        assert_eq!(stats.builds(), 2);
    }
    #[test]
    fn terrain_chunks_outside_view_are_not_submitted() {
        let terrain = TerrainPacket {
            cells: (0..512)
                .map(|x| Cell {
                    x,
                    y: 0,
                    height: 0,
                    blocked: false,
                })
                .collect(),
        };
        let index = TerrainIndex::new(&terrain);
        let cached = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: project_cell(0, 0, 0),
            zoom: 1.0,
            size: [100.0, 100.0],
        };
        let result = build(
            &camera,
            &index,
            &cached,
            (&RenderFramePacket::default(), &[]),
            &BTreeSet::new(),
            None,
            &[],
        );
        assert_eq!(result.commands, vec![Draw::Terrain(0..128 * 6)]);
    }

    #[test]
    fn absolute_entity_z_moves_selected_markers_and_controls_culling() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 7,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&terrain);
        let cached = StaticGeometry::new(&terrain, &CacheStats::default());
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [100.0, 100.0],
        };
        let ground = Entity {
            handle: Handle(1),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            appearance: None,
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        };
        let mut air = ground;
        air.handle = Handle(2);
        air.z = 2_i64 << 32;
        air.layer = Layer::Air;
        let frame = RenderFramePacket {
            frame: 0,
            entities: vec![ground, air],
            ..Default::default()
        };
        let result = build(
            &camera,
            &index,
            &cached,
            (&frame, &[]),
            &BTreeSet::from([ground.handle, air.handle]),
            None,
            &[],
        );
        assert_eq!(result.vertices.len(), 54);
        for (low, high) in result.vertices[..27].iter().zip(&result.vertices[27..]) {
            assert_eq!(high.position[0], low.position[0]);
            assert!(
                (high.position[1] - (low.position[1] - 2.0 * crate::HEIGHT_STEP * 32.0 / 13.0))
                    .abs()
                    < 0.0001
            );
            assert_eq!(high.color, low.color);
        }
        // Center is beyond the culling margin only for the elevated unit.
        air.z = 20_i64 << 32;
        let clipped = build(
            &camera,
            &index,
            &cached,
            (
                &RenderFramePacket {
                    frame: 0,
                    entities: vec![ground, air],
                    ..Default::default()
                },
                &[],
            ),
            &BTreeSet::from([ground.handle, air.handle]),
            None,
            &[],
        );
        assert_eq!(clipped.vertices.len(), 27);
        assert_eq!(clipped.vertices, result.vertices[..27]);
    }
}
