// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Update only terrain vertices within changed point-light bounds.
use super::StaticGeometry;
use crate::lighting::{LightGrid, Lighting};
use engine_render_proto::TerrainPacket;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

pub(super) fn buckets(
    terrain: &TerrainPacket,
    keys: &[(i64, u8, usize)],
) -> HashMap<(i32, i32), Vec<usize>> {
    let mut result: HashMap<_, Vec<_>> = HashMap::new();
    for (draw, &(_, _, index)) in keys.iter().enumerate() {
        let cell = &terrain.cells[index];
        result
            .entry((cell.x.div_euclid(16), cell.y.div_euclid(16)))
            .or_default()
            .push(draw);
    }
    result
}

#[cfg(test)]
mod tests;

// The centre cache belongs to the current terrain. Computing all centres before
// writing corners makes an incremental edit independent of cell/draw order.
type Centers = HashMap<(i32, i32), [f32; 4]>;

fn pack_rgb(rgb: [f32; 3]) -> u32 {
    let [r, g, b] = rgb.map(|value| (value.clamp(0., 4.) * 255.).round() as u32);
    // Bit 31 marks interpolated lighting, including an all-black light field.
    0x8000_0000 | (b << 20) | (g << 10) | r
}

fn center_light(
    cell: &engine_render_proto::Cell,
    profile: Lighting,
    lights: &LightGrid,
) -> [f32; 4] {
    let sample = lights.sample(
        profile,
        [cell.x as f32 + 0.5, cell.y as f32 + 0.5],
        cell.height,
    );
    [
        sample.tint[0],
        sample.tint[1],
        sample.tint[2],
        sample.intensity,
    ]
}

fn corner(centers: &Centers, x: i64, y: i64) -> [f32; 3] {
    let mut channels = [0.; 3];
    let mut count = 0;
    for y in [y - 1, y] {
        for x in [x - 1, x] {
            let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) else {
                continue;
            };
            if let Some(light) = centers.get(&(x, y)) {
                for i in 0..3 {
                    channels[i] += light[i] * light[3];
                }
                count += 1;
            }
        }
    }
    channels.map(|v| v / count.max(1) as f32)
}

impl StaticGeometry {
    fn relight_one(
        &mut self,
        terrain: &TerrainPacket,
        profile: Lighting,
        lights: &LightGrid,
        draw: usize,
    ) {
        let cell = &terrain.cells[self.keys[draw].2];
        let light = if lights.smooth_terrain {
            self.light_centers[&(cell.x, cell.y)]
        } else {
            center_light(cell, profile, lights)
        };
        let corners = if lights.smooth_terrain {
            let (x, y) = (i64::from(cell.x), i64::from(cell.y));
            [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)]
                .map(|(x, y)| corner(&self.light_centers, x, y))
        } else {
            [[
                light[0] * light[3],
                light[1] * light[3],
                light[2] * light[3],
            ]; 4]
        };
        let start = draw * 6;
        if !self.texture_vertices.is_empty() {
            let packed = if lights.smooth_terrain {
                corners.map(pack_rgb)
            } else {
                [0; 4]
            };
            for vertex in &mut self.texture_vertices[start..start + 6] {
                vertex.lighting = light;
                vertex.light_corners = packed;
            }
        } else {
            let base = self.unlit_colors[draw];
            for (vertex, i) in self.vertices[start..start + 6]
                .iter_mut()
                .zip([0, 1, 2, 0, 2, 3])
            {
                let [r, g, b] = corners[i];
                vertex.color = [base[0] * r, base[1] * g, base[2] * b, base[3]];
            }
        }
    }

    /// Initial map-wide lighting setup; later changes use 'relight_regions'.
    pub fn relight(&mut self, terrain: &TerrainPacket, profile: Lighting, lights: &LightGrid) {
        self.light_centers.clear();
        if lights.smooth_terrain {
            self.light_centers.reserve(terrain.cells.len());
            for cell in &terrain.cells {
                self.light_centers
                    .insert((cell.x, cell.y), center_light(cell, profile, lights));
            }
        }
        for draw in 0..self.keys.len() {
            self.relight_one(terrain, profile, lights, draw);
        }
    }

    /// Bounds are inclusive cell coordinates. Return coalesced GPU vertex ranges.
    pub fn relight_regions(
        &mut self,
        terrain: &TerrainPacket,
        profile: Lighting,
        lights: &LightGrid,
        regions: &[[i32; 4]],
    ) -> Vec<Range<usize>> {
        if lights.smooth_terrain == self.light_centers.is_empty() && !self.keys.is_empty() {
            self.relight(terrain, profile, lights);
            return std::iter::once(0..self.terrain_vertex_count()).collect();
        }
        let mut dirty = HashSet::new();
        for &[x0, y0, x1, y1] in regions {
            let halo = i32::from(lights.smooth_terrain);
            let (x0, y0, x1, y1) = (
                x0.saturating_sub(halo),
                y0.saturating_sub(halo),
                x1.saturating_add(halo),
                y1.saturating_add(halo),
            );
            for y in y0.div_euclid(16)..=y1.div_euclid(16) {
                for x in x0.div_euclid(16)..=x1.div_euclid(16) {
                    if let Some(cells) = self.light_buckets.get(&(x, y)) {
                        for &draw in cells {
                            let cell = &terrain.cells[self.keys[draw].2];
                            if (x0..=x1).contains(&cell.x) && (y0..=y1).contains(&cell.y) {
                                dirty.insert(draw);
                            }
                        }
                    }
                }
            }
        }
        let mut dirty: Vec<_> = dirty.into_iter().collect();
        dirty.sort_unstable();
        if lights.smooth_terrain {
            for &draw in &dirty {
                let cell = &terrain.cells[self.keys[draw].2];
                self.light_centers
                    .insert((cell.x, cell.y), center_light(cell, profile, lights));
            }
        }
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for draw in dirty {
            self.relight_one(terrain, profile, lights, draw);
            let start = draw * 6;
            if let Some(last) = ranges.last_mut().filter(|last| last.end == start) {
                last.end += 6;
            } else {
                ranges.push(start..start + 6);
            }
        }
        ranges
    }
}

#[cfg(feature = "window")]
pub(crate) fn linear_rgba(rgb: [u8; 3]) -> [f32; 4] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|v| {
            let c = v as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let [r, g, b] = rgb.map(|channel| table[channel as usize]);
    [r, g, b, 1.]
}
