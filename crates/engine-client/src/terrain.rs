// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map-lifetime height and projected picking indices.
use crate::{Camera, HALF_HEIGHT, HALF_WIDTH, project_cell};
use engine_render_proto::{Cell, TerrainPacket};
use std::collections::HashMap;
const CHUNK: f32 = 128.0;
struct IndexedCell {
    height: i16,
    walkable: bool,
}
pub struct TerrainIndex {
    heights: HashMap<(i32, i32), IndexedCell>,
    chunks: HashMap<(i32, i32), Vec<usize>>,
    cells: Vec<Cell>,
}
impl TerrainIndex {
    pub fn new(terrain: &TerrainPacket) -> Self {
        let mut heights: HashMap<_, IndexedCell> = HashMap::with_capacity(terrain.cells.len());
        let mut chunks: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, c) in terrain.cells.iter().enumerate() {
            heights
                .entry((c.x, c.y))
                .and_modify(|cell| {
                    cell.height = c.height;
                    cell.walkable |= !c.blocked;
                })
                .or_insert(IndexedCell {
                    height: c.height,
                    walkable: !c.blocked,
                });
            let p = project_cell(c.x, c.y, c.height);
            let lo = [
                ((p[0] - HALF_WIDTH) / CHUNK).floor() as i32,
                ((p[1] - HALF_HEIGHT) / CHUNK).floor() as i32,
            ];
            let hi = [
                ((p[0] + HALF_WIDTH) / CHUNK).floor() as i32,
                ((p[1] + HALF_HEIGHT) / CHUNK).floor() as i32,
            ];
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    chunks.entry((x, y)).or_default().push(i);
                }
            }
        }
        Self {
            heights,
            chunks,
            cells: terrain.cells.clone(),
        }
    }
    pub fn height(&self, x: i32, y: i32) -> i16 {
        self.heights.get(&(x, y)).map_or(0, |cell| cell.height)
    }
    fn pick(&self, camera: &Camera, screen: [f32; 2]) -> Option<&Cell> {
        let p = camera.world(screen);
        let key = ((p[0] / CHUNK).floor() as i32, (p[1] / CHUNK).floor() as i32);
        self.chunks
            .get(&key)?
            .iter()
            .map(|&i| &self.cells[i])
            .filter(|c| {
                let center = project_cell(c.x, c.y, c.height);
                (p[0] - center[0]).abs() / HALF_WIDTH + (p[1] - center[1]).abs() / HALF_HEIGHT
                    <= 1.0
            })
            .max_by_key(|c| (i64::from(c.x) + i64::from(c.y), c.x, c.y))
    }
    pub fn pick_cell(&self, camera: &Camera, screen: [f32; 2]) -> Option<(i32, i32)> {
        self.pick(camera, screen).map(|c| (c.x, c.y))
    }
    pub fn pick_walkable(&self, camera: &Camera, screen: [f32; 2]) -> Option<(i32, i32)> {
        let cell = self.pick_cell(camera, screen)?;
        self.heights.get(&cell)?.walkable.then_some(cell)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::Cell;

    #[test]
    fn walkability_checks_the_picked_coordinate_with_duplicate_records() {
        let cell = Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        };
        let terrain = TerrainPacket {
            cells: vec![
                cell,
                Cell {
                    blocked: true,
                    ..cell
                },
            ],
        };
        let camera = Camera::fit(&terrain, [800.0, 600.0]);
        let center = camera.screen(project_cell(0, 0, 0));
        assert_eq!(
            TerrainIndex::new(&terrain).pick_walkable(&camera, center),
            Some((0, 0))
        );
    }

    #[test]
    fn indexed_pick_matches_scan_on_slopes_and_negative_coordinates() {
        let cells: Vec<_> = (-12..=12)
            .flat_map(|y| {
                (-12..=12).map(move |x| Cell {
                    x,
                    y,
                    height: ((x * 3 + y * 7).rem_euclid(9) - 4) as i16,
                    blocked: (x + y).rem_euclid(3) == 0,
                })
            })
            .collect();
        let terrain = TerrainPacket { cells };
        let index = TerrainIndex::new(&terrain);
        let camera = Camera {
            center: [-100.0, 77.0],
            zoom: 1.7,
            size: [1200.0, 800.0],
        };
        for x in (-600..=600).step_by(13) {
            for y in (-600..=600).step_by(11) {
                let world = [x as f32, y as f32];
                let p = camera.world(camera.screen(world));
                let expected = terrain
                    .cells
                    .iter()
                    .filter(|c| {
                        let center = project_cell(c.x, c.y, c.height);
                        (p[0] - center[0]).abs() / HALF_WIDTH
                            + (p[1] - center[1]).abs() / HALF_HEIGHT
                            <= 1.0
                    })
                    .max_by_key(|c| (i64::from(c.x) + i64::from(c.y), c.x, c.y));
                assert_eq!(
                    index.pick_cell(&camera, camera.screen(world)),
                    expected.map(|c| (c.x, c.y))
                );
                assert_eq!(
                    index.pick_walkable(&camera, camera.screen(world)),
                    expected.filter(|c| !c.blocked).map(|c| (c.x, c.y))
                );
            }
        }
    }
    #[test]
    fn blocked_foreground_cannot_click_through() {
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
                    y: 1,
                    height: 2,
                    blocked: true,
                },
            ],
        };
        let index = TerrainIndex::new(&terrain);
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let p = camera.screen(project_cell(0, 0, 0));
        assert_eq!(index.pick_cell(&camera, p), Some((1, 1)));
        assert_eq!(index.pick_walkable(&camera, p), None);
    }
}
