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

impl StaticGeometry {
    fn relight_one(
        &mut self,
        terrain: &TerrainPacket,
        profile: Lighting,
        lights: &LightGrid,
        draw: usize,
    ) {
        let cell = &terrain.cells[self.keys[draw].2];
        let sample = lights.sample(
            profile,
            [cell.x as f32 + 0.5, cell.y as f32 + 0.5],
            cell.height,
        );
        let start = draw * 6;
        if !self.texture_vertices.is_empty() {
            let light = [
                sample.tint[0],
                sample.tint[1],
                sample.tint[2],
                sample.intensity,
            ];
            for vertex in &mut self.texture_vertices[start..start + 6] {
                vertex.lighting = light;
            }
        } else {
            let base = self.unlit_colors[draw];
            let color = [
                base[0] * sample.tint[0] * sample.intensity,
                base[1] * sample.tint[1] * sample.intensity,
                base[2] * sample.tint[2] * sample.intensity,
                base[3],
            ];
            for vertex in &mut self.vertices[start..start + 6] {
                vertex.color = color;
            }
        }
    }

    /// Initial map-wide lighting setup; later changes use `relight_regions`.
    pub fn relight(&mut self, terrain: &TerrainPacket, profile: Lighting, lights: &LightGrid) {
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
        let mut dirty = HashSet::new();
        for &[x0, y0, x1, y1] in regions {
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
