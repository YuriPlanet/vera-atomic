// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cached static terrain mesh construction.
use super::*;

// Leave room for eight paired filter samples, one bilinear interpolation
// and the sub-cell alignment of the projected observer mask.
pub(crate) const FOG_GUARD: u32 = 10;
pub(crate) fn fog_steps(camera: &Camera, limit: u32) -> [f32; 2] {
    let normal = [4.0f32, 2.0];
    let capacity = (limit - 2 * FOG_GUARD) as f32;
    std::array::from_fn(|i| normal[i].max((camera.size[i] / camera.zoom / capacity).ceil()))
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
    #[cfg(feature = "window")]
    pub(crate) fn fog_coordinates(&self) -> &[[f32; 4]] {
        &self.fog_coordinates
    }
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
            let ramp_corners = tile.ramp.map_or(0, |r| u32::from_le_bytes(r.half_levels));
            let corners = [
                TextureVertex {
                    position: min,
                    uv: uv_min,
                    depth,
                    lighting: [1.0; 4],
                    light_corners: [0; 4],
                    ramp_corners,
                },
                TextureVertex {
                    position: [max[0], min[1]],
                    uv: [uv_max[0], uv_min[1]],
                    depth,
                    lighting: [1.0; 4],
                    light_corners: [0; 4],
                    ramp_corners,
                },
                TextureVertex {
                    position: max,
                    uv: uv_max,
                    depth,
                    lighting: [1.0; 4],
                    light_corners: [0; 4],
                    ramp_corners,
                },
                TextureVertex {
                    position: [min[0], max[1]],
                    uv: [uv_min[0], uv_max[1]],
                    depth,
                    lighting: [1.0; 4],
                    light_corners: [0; 4],
                    ramp_corners,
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
        #[cfg(feature = "window")]
        let fog_coordinates =
            terrain_fog_coordinates(terrain, &keys, vertices.iter().map(|v| v.position));
        stats.0.builds.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            vertices: Vec::new(),
            unlit_colors: Vec::new(),
            light_buckets: lighting::buckets(terrain, &keys),
            light_centers: Default::default(),
            texture_vertices: vertices,
            texture: Some(TerrainTexture {
                width: atlas.width,
                height: atlas.height,
                rgba: atlas.rgba,
                depth: atlas.depth,
                indices: atlas.indices,
                palette: atlas.palette,
            }),
            keys,
            bounds,
            depth_range: depth_range(terrain.cells.iter().map(crate::terrain_art::base_depth)),
            #[cfg(feature = "window")]
            fog_coordinates,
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
        #[cfg(feature = "window")]
        let fog_coordinates =
            terrain_fog_coordinates(terrain, &keys, vertices.iter().map(|v| v.position));
        Self {
            vertices,
            unlit_colors,
            light_buckets: lighting::buckets(terrain, &keys),
            light_centers: Default::default(),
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
            #[cfg(feature = "window")]
            fog_coordinates,
        }
    }
}

#[cfg(feature = "window")]
fn terrain_fog_coordinates(
    terrain: &TerrainPacket,
    keys: &[(i64, u8, usize)],
    positions: impl Iterator<Item = [f32; 2]>,
) -> Vec<[f32; 4]> {
    positions
        .enumerate()
        .map(|(i, position)| {
            let cell = &terrain.cells[keys[i / 6].2];
            let anchor = project_cell(cell.x, cell.y, cell.height);
            let dx = (position[0] - anchor[0]) / HALF_WIDTH;
            let dy = (position[1] - anchor[1]) / HALF_HEIGHT;
            [
                cell.x as f32 + 0.5 + (dx + dy) * 0.5,
                cell.y as f32 + 0.5 + (dy - dx) * 0.5,
                cell.x as f32 + 0.5,
                cell.y as f32 + 0.5,
            ]
        })
        .collect()
}

pub(super) fn draw_terrain(
    commands: &mut Vec<Draw>,
    terrain: &StaticGeometry,
    camera: &Camera,
    start: usize,
    end: usize,
) {
    if start >= end {
        return;
    }
    // Fog is attached after geometry assembly. Retain a narrow guard band
    // so a whole off-screen cliff chunk can still soften the viewport edge.
    let pad = if terrain.texture.is_some() {
        fog_steps(camera, 2048).map(|s| s * FOG_GUARD as f32)
    } else {
        [0.; 2]
    };
    let [x, y] = camera.world([0.0, 0.0]);
    let lo = [x - pad[0], y - pad[1]];
    let [x, y] = camera.world(camera.size);
    let hi = [x + pad[0], y + pad[1]];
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
