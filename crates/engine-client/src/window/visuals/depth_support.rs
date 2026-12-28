// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Minimum mobile-sprite lift over locally continuous slope artwork.
use crate::{
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::VisualConfig,
};
use engine_render_proto::{Handle, Layer, RenderFramePacket};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Weak},
};

// Bounded presentation cache, discarded with the map and its terrain index.
const MAX_CACHE_ENTRIES: usize = 32_768;
type Key = (usize, [i32; 2], u32, usize);
type Shape = Vec<(i32, i32, i32, u32)>;
struct Region {
    cells: Vec<(i32, i32)>,
    shape: usize,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<Key, (Weak<SpriteFrame>, f32)>,
    regions: HashMap<(i32, i32), Region>,
    shapes: HashMap<Shape, usize>,
    /// Interval queries actually made in this observation; not a work limit.
    interval_queries: usize,
    hits: usize,
    misses: usize,
}

fn shared_edge(terrain: &TerrainIndex, a: (i32, i32), b: (i32, i32)) -> bool {
    if !terrain.contains_cell(a.0, a.1) || !terrain.contains_cell(b.0, b.1) {
        return false;
    }
    let delta = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    let direction = match delta {
        (1, 0) => 0,
        (0, 1) => 1,
        (-1, 0) => 2,
        (0, -1) => 3,
        _ => return false,
    };
    engine_map::matching_edge(
        (
            terrain.height(a.0, a.1),
            terrain.ramp(a.0, a.1).unwrap_or(0),
        ),
        (
            terrain.height(b.0, b.1),
            terrain.ramp(b.0, b.1).unwrap_or(0),
        ),
        direction,
    )
}

fn continuous_region(terrain: &TerrainIndex, x: i32, y: i32) -> Vec<(i32, i32)> {
    let mut seen = [false; 25];
    let mut queue = [0_usize; 25];
    seen[12] = true;
    queue[0] = 12;
    let mut count = 1;
    let mut cursor = 0;
    while cursor < count {
        let index = queue[cursor];
        cursor += 1;
        let dx = (index % 5) as i32 - 2;
        let dy = (index / 5) as i32 - 2;
        let a = (x.saturating_add(dx), y.saturating_add(dy));
        for (step_x, step_y) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = dx + step_x;
            let ny = dy + step_y;
            if !(-2..=2).contains(&nx) || !(-2..=2).contains(&ny) {
                continue;
            }
            let next = ((ny + 2) * 5 + nx + 2) as usize;
            if seen[next] {
                continue;
            }
            let b = (x.saturating_add(nx), y.saturating_add(ny));
            if (i32::from(terrain.height(b.0, b.1)) - i32::from(terrain.height(x, y))).abs() <= 1
                && shared_edge(terrain, a, b)
            {
                seen[next] = true;
                queue[count] = next;
                count += 1;
            }
        }
    }
    queue[..count]
        .iter()
        .map(|index| {
            (
                x.saturating_add((index % 5) as i32 - 2),
                y.saturating_add((index / 5) as i32 - 2),
            )
        })
        .collect()
}

fn on_slope(terrain: &TerrainIndex, x: i32, y: i32) -> bool {
    (-1_i32..=1).any(|dy| {
        (-1_i32..=1).any(|dx| {
            terrain
                .ramp(x.saturating_add(dx), y.saturating_add(dy))
                .is_some_and(|ramp| ramp != 0)
        })
    })
}

/// Only terrain within one level of the support may lift the sprite. Other
/// terrain (including high cliffs) remains in the ordinary GPU depth test.
fn calculate(
    item: &SpriteInstance,
    reference: f32,
    terrain: &TerrainIndex,
    region: &[(i32, i32)],
) -> (f32, usize) {
    let anchor =
        crate::project(item.position[0], item.position[1], item.position[2]).map(f32::floor);
    let min = [
        anchor[0] + item.frame.offset_x as f32 - 2.0,
        anchor[1] + item.frame.offset_y as f32 - 2.0,
    ];
    let max = [
        min[0] + item.frame.width as f32 + 4.0,
        min[1] + item.frame.height as f32 + 4.0,
    ];
    let candidates: Vec<_> = region
        .iter()
        .copied()
        .filter(|&(x, y)| {
            terrain
                .artwork_bounds_on_cell(x, y)
                .is_some_and(|(lo, hi)| {
                    lo[0] < max[0] && hi[0] > min[0] && lo[1] < max[1] && hi[1] > min[1]
                })
        })
        .collect();
    let mut required = f32::NEG_INFINITY;
    let mut interval_queries = 0_usize;
    for (row, span) in item.frame.support_rows().iter().enumerate() {
        let Some((start, end, depth)) = *span else {
            continue;
        };
        let row_y = anchor[1] + item.frame.offset_y as f32 + row as f32;
        let left = anchor[0] + item.frame.offset_x as f32 + start as f32 - 1.0;
        let right = anchor[0] + item.frame.offset_x as f32 + end as f32 + 2.0;
        let local = depth + crate::sprite::depth::correction(item, row, reference);
        for &(cell_x, cell_y) in &candidates {
            // Cover all subpixel positions sharing this integer projected anchor.
            for sample_y in [row_y - 1.0, row_y, row_y + 1.0, row_y + 2.0] {
                interval_queries = interval_queries
                    .checked_add(1)
                    .expect("slope support interval count overflow");
                if let Some(depth) =
                    terrain.depth_on_cell_row(cell_x, cell_y, sample_y, left, right)
                {
                    required = required.max(depth - local);
                }
            }
        }
    }
    (required, interval_queries)
}

// A shadow anchor converts Q32.32 XYZ to f32 independently. Resampling the
// ramp at the displayed XY can therefore put the same surface just below Z.
// Every ramp varies by at most one level per axis per cell. Bound both XY
// roundings and the Z conversion, without lifting an elevated bridge mask.
fn follows_ground([x, y, z]: [f32; 3], ground: f32) -> bool {
    const LEVEL: f32 = (engine_math::TERRAIN_LEVEL_Q32 as f64 / crate::Q32) as f32;
    let bound = f32::EPSILON * (LEVEL * (x.abs() + y.abs()).max(1.) + ground.abs().max(z.abs()));
    z - ground <= bound
}

impl Cache {
    /// Derive support only from connected TMP faces, never an unrelated cliff.
    pub(super) fn support_surface(&mut self, item: &mut SpriteInstance, terrain: &TerrainIndex) {
        if !item.frame.has_support() || terrain.depth_mode() != crate::sprite::DepthMode::Art {
            return;
        }
        let x = item.position[0].floor() as i32;
        let y = item.position[1].floor() as i32;
        item.depth_offset = if on_slope(terrain, x, y)
            && terrain
                .ground_height([item.position[0], item.position[1]])
                .is_none_or(|z| follows_ground(item.position, z))
        {
            self.lift(item, crate::sprite::depth::bottom(item), terrain, x, y)
        } else {
            0.0
        };
    }

    fn lift(
        &mut self,
        item: &SpriteInstance,
        reference: f32,
        terrain: &TerrainIndex,
        x: i32,
        y: i32,
    ) -> f32 {
        let anchor = crate::project(item.position[0], item.position[1], item.position[2]);
        let base = (item.position[0] + item.position[1]) * 15.0;
        let origin = crate::project_cell(x, y, terrain.height(x, y));
        let origin_base = (x as f32 + y as f32 + 1.0) * 15.0;
        if self.regions.len() >= MAX_CACHE_ENTRIES && !self.regions.contains_key(&(x, y)) {
            self.regions.clear();
        }
        if !self.regions.contains_key(&(x, y)) {
            let cells = continuous_region(terrain, x, y);
            let level = terrain.height(x, y);
            let mut signature: Shape = cells
                .iter()
                .filter_map(|&(cx, cy)| {
                    Some((
                        cx.saturating_sub(x),
                        cy.saturating_sub(y),
                        i32::from(terrain.height(cx, cy)) - i32::from(level),
                        terrain.artwork_tile_on_cell(cx, cy)?,
                    ))
                })
                .collect();
            signature.sort_unstable();
            if self.shapes.len() >= MAX_CACHE_ENTRIES && !self.shapes.contains_key(&signature) {
                self.shapes.clear();
                self.regions.clear();
                self.entries.clear();
            }
            let next = self.shapes.len();
            let shape = *self.shapes.entry(signature).or_insert(next);
            self.regions.insert((x, y), Region { cells, shape });
        }
        let region = &self.regions[&(x, y)];
        let key = (
            Arc::as_ptr(&item.frame) as usize,
            [
                (anchor[0] - origin[0]).floor() as i32,
                (anchor[1] - origin[1]).floor() as i32,
            ],
            reference.to_bits(),
            region.shape,
        );
        if let Some((_, value)) = self.entries.get(&key) {
            self.hits = self
                .hits
                .checked_add(1)
                .expect("slope support hit count overflow");
            return (*value + origin_base - base).max(0.0);
        }
        self.misses = self
            .misses
            .checked_add(1)
            .expect("slope support miss count overflow");
        let (value, interval_queries) = calculate(item, reference, terrain, &region.cells);
        let value = value - origin_base;
        self.interval_queries = self
            .interval_queries
            .checked_add(interval_queries)
            .expect("frame slope support interval count overflow");
        if self.entries.len() >= MAX_CACHE_ENTRIES {
            self.entries.clear();
        }
        self.entries
            .insert(key, (Arc::downgrade(&item.frame), value));
        (value + origin_base - base).max(0.0)
    }
}

pub(super) fn apply(
    cache: &mut Cache,
    sprites: &mut SpriteScene,
    frame: &RenderFramePacket,
    config: &VisualConfig,
    terrain: &TerrainIndex,
    only: Option<&HashSet<Handle>>,
) {
    if terrain.depth_mode() != crate::sprite::DepthMode::Art {
        return;
    }
    cache.interval_queries = 0;
    cache.hits = 0;
    cache.misses = 0;
    let eligible: HashMap<Handle, _> = frame
        .entities
        .iter()
        .filter(|entity| {
            only.is_none_or(|handles| handles.contains(&entity.handle))
                && entity.layer == Layer::Ground
                && entity.surface_id == 0
                && config
                    .definition(entity.template_id)
                    .is_some_and(|def| !def.writes_depth)
                && on_slope(terrain, (entity.x >> 32) as i32, (entity.y >> 32) as i32)
        })
        .map(|entity| {
            (
                entity.handle,
                ((entity.x >> 32) as i32, (entity.y >> 32) as i32),
            )
        })
        .collect();
    // Shadows follow the displayed receiver, independently of hull depth or flight altitude.
    for mask in sprites.instances.iter_mut().filter(|item| {
        item.frame.darken()
            && item.frame.has_support()
            && only.is_none_or(|ids| ids.contains(&item.entity))
    }) {
        cache.support_surface(mask, terrain);
    }
    if eligible.is_empty() {
        return;
    }
    let references = crate::sprite::depth::References::new(sprites);
    let mut lifts: HashMap<Handle, f32> = HashMap::new();
    for item in &sprites.instances {
        let Some(&(x, y)) = eligible.get(&item.entity) else {
            continue;
        };
        if item.frame.darken()
            || item.frame.independent_depth
            || item.band != crate::sprite::DisplayBand::Ground
            || item.frame.writes_depth()
        {
            continue;
        }
        let reference = if item.primary {
            crate::sprite::depth::bottom(item)
        } else {
            references.bottom(item)
        };
        let lift = cache.lift(item, reference, terrain, x, y);
        lifts
            .entry(item.entity)
            .and_modify(|value| *value = value.max(lift))
            .or_insert(lift);
    }
    for item in &mut sprites.instances {
        if !item.frame.darken()
            && !item.frame.independent_depth
            && let Some(lift) = lifts.get(&item.entity)
        {
            item.depth_offset += lift;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{
        Cell, TerrainPacket,
        terrain_art::{TerrainArt, TileImage},
    };

    #[test]
    fn ground_receivers_survive_coordinate_rounding_but_decks_stay_separate() {
        let q = |v: f64| (v * crate::Q32) as i64;
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let mut rounded_above = false;
        for ramp in 0..=20 {
            let z_at = |x, y| {
                let sample = engine_map::sample_ramp(0, ramp, x, y, level).unwrap();
                (sample.height as f64 / crate::Q32) as f32
            };
            for (cx, cy) in [(0., 1.), (178., 97.), (-512., -176.)] {
                for (u, v) in [(0.5, 0.05_f32), (0.19, 0.69), (0.73, 0.95), (0.25, 0.5)] {
                    let (x, y) = (cx + u, cy + v);
                    let z = z_at(q(f64::from(u)), q(f64::from(v)));
                    let ground = z_at(q(f64::from(x - cx)), q(f64::from(y - cy)));
                    rounded_above |= z > ground;
                    assert!(follows_ground([x, y, z], ground), "ramp {ramp} at {x},{y}");
                    let deck = z + (level as f64 / crate::Q32) as f32;
                    assert!(!follows_ground([x, y, deck], ground));
                }
            }
        }
        assert!(rounded_above, "exercise loss of low bits in the XY anchor");
    }

    #[test]
    fn support_region_uses_continuous_edges_and_rejects_disconnected_steps() {
        let terrain = TerrainPacket {
            cells: vec![
                Cell {
                    x: 0,
                    y: 0,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 0,
                    y: 1,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 0,
                    y: 2,
                    height: 1,
                    blocked: false,
                },
                Cell {
                    x: 1,
                    y: 0,
                    height: 1,
                    blocked: false,
                },
            ],
        };
        let tile = |ramp: Option<u8>| TileImage {
            indices: None,
            ramp: ramp.map(crate::app::retail::tile_ramp),
            width: 1,
            height: 1,
            offset_x: 0,
            offset_y: 0,
            rgba: vec![255; 4],
            depth: vec![15],
        };
        let art = TerrainArt {
            palette: None,
            tiles: vec![tile(Some(0)), tile(Some(2))],
            cells: vec![0, 1, 0, 0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let region = continuous_region(&index, 0, 1);
        assert!(region.contains(&(0, 0)));
        assert!(region.contains(&(0, 1)));
        assert!(region.contains(&(0, 2)));
        assert!(!region.contains(&(1, 0)));
    }
}

#[cfg(test)]
mod scale_tests;
