// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map-lifetime height and projected picking indices.
use crate::{Camera, HALF_HEIGHT, HALF_WIDTH, project_cell};
use engine_render_proto::{Cell, TerrainPacket, terrain_art::TerrainArt};
use std::collections::HashMap;
const CHUNK: f32 = 128.0;
struct IndexedCell {
    index: usize,
    height: i16,
    walkable: bool,
    all_walkable: bool,
    ramp: Option<u8>,
}
pub struct TerrainIndex {
    heights: HashMap<(i32, i32), IndexedCell>,
    cell_bounds: Option<((i32, i32), (i32, i32))>,
    chunks: HashMap<(i32, i32), Vec<usize>>,
    cells: Vec<Cell>,
    artwork: Option<Artwork>,
}
struct Mask {
    width: u32,
    height: u32,
    alpha: Vec<u8>,
    depth: Vec<u8>,
}
struct Artwork {
    masks: Vec<Mask>,
    tiles: Vec<u32>,
    bounds: Vec<([f32; 2], [f32; 2])>,
}
impl TerrainIndex {
    pub fn new(terrain: &TerrainPacket) -> Self {
        Self::build(terrain, None)
    }

    /// Build picking coverage from the same tile bounds and alpha used for drawing.
    pub fn with_art(
        terrain: &TerrainPacket,
        art: &TerrainArt,
    ) -> Result<Self, crate::TerrainArtError> {
        crate::terrain_art::validate(terrain, art)?;
        Ok(Self::build(terrain, Some(art)))
    }

    fn build(terrain: &TerrainPacket, art: Option<&TerrainArt>) -> Self {
        let mut heights: HashMap<_, IndexedCell> = HashMap::with_capacity(terrain.cells.len());
        let mut chunks: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let mut bounds = Vec::with_capacity(terrain.cells.len());
        for (i, c) in terrain.cells.iter().enumerate() {
            heights
                .entry((c.x, c.y))
                .and_modify(|cell| {
                    cell.index = i;
                    cell.height = c.height;
                    cell.ramp = art.and_then(|art| art.tiles[art.cells[i] as usize].ramp);
                    cell.walkable |= !c.blocked;
                    cell.all_walkable &= !c.blocked;
                })
                .or_insert(IndexedCell {
                    index: i,
                    height: c.height,
                    walkable: !c.blocked,
                    all_walkable: !c.blocked,
                    ramp: art.and_then(|art| art.tiles[art.cells[i] as usize].ramp),
                });
            let p = project_cell(c.x, c.y, c.height);
            let (min, max) = art.map_or_else(
                || {
                    (
                        [p[0] - HALF_WIDTH, p[1] - HALF_HEIGHT],
                        [p[0] + HALF_WIDTH, p[1] + HALF_HEIGHT],
                    )
                },
                |art| crate::terrain_art::rect(c, &art.tiles[art.cells[i] as usize]),
            );
            bounds.push((min, max));
            let lo = [
                (min[0] / CHUNK).floor() as i32,
                (min[1] / CHUNK).floor() as i32,
            ];
            let hi = [
                (max[0] / CHUNK).floor() as i32,
                (max[1] / CHUNK).floor() as i32,
            ];
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    chunks.entry((x, y)).or_default().push(i);
                }
            }
        }
        let cell_bounds: Option<((i32, i32), (i32, i32))> =
            terrain.cells.iter().fold(None, |bounds, cell| {
                Some(match bounds {
                    None => ((cell.x, cell.y), (cell.x, cell.y)),
                    Some(((min_x, min_y), (max_x, max_y))) => (
                        (min_x.min(cell.x), min_y.min(cell.y)),
                        (max_x.max(cell.x), max_y.max(cell.y)),
                    ),
                })
            });
        Self {
            heights,
            cell_bounds,
            chunks,
            cells: terrain.cells.clone(),
            artwork: art.map(|art| Artwork {
                masks: art
                    .tiles
                    .iter()
                    .map(|tile| Mask {
                        width: tile.width,
                        height: tile.height,
                        alpha: tile
                            .rgba
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|pixel| pixel[3])
                            .collect(),
                        depth: tile.depth.clone(),
                    })
                    .collect(),
                tiles: art.cells.clone(),
                bounds,
            }),
        }
    }
    pub fn cell_bounds(&self) -> Option<((i32, i32), (i32, i32))> {
        self.cell_bounds
    }

    pub fn contains_cell(&self, x: i32, y: i32) -> bool {
        self.heights.contains_key(&(x, y))
    }

    pub fn height(&self, x: i32, y: i32) -> i16 {
        self.heights.get(&(x, y)).map_or(0, |cell| cell.height)
    }

    /// Optional source ramp type of the selected visual cell.
    pub fn ramp(&self, x: i32, y: i32) -> Option<u8> {
        self.heights.get(&(x, y)).and_then(|cell| cell.ramp)
    }

    /// Whether a previously picked coordinate permits the current ground input path.
    pub fn is_walkable_cell(&self, x: i32, y: i32) -> bool {
        // A point may have been picked through any of several overlapping art
        // records. Conservatively exclude ground units if any record blocks it.
        self.heights
            .get(&(x, y))
            .is_some_and(|cell| cell.all_walkable)
    }

    /// Sample the same visible pixel depth as picking on one known terrain cell.
    pub fn depth_on_cell(&self, x: i32, y: i32, projected: [f32; 2]) -> Option<f32> {
        if !projected.into_iter().all(f32::is_finite) {
            return None;
        }
        let index = self.heights.get(&(x, y))?.index;
        self.pixel_depth(index, projected)
    }

    fn pixel_depth(&self, index: usize, point: [f32; 2]) -> Option<f32> {
        let cell = &self.cells[index];
        if let Some(art) = &self.artwork {
            let (min, max) = art.bounds[index];
            if point[0] < min[0] || point[1] < min[1] || point[0] >= max[0] || point[1] >= max[1] {
                return None;
            }
            let mask = &art.masks[art.tiles[index] as usize];
            let x = (point[0] - min[0]).floor() as usize;
            let y = (point[1] - min[1]).floor() as usize;
            if x >= mask.width as usize || y >= mask.height as usize {
                return None;
            }
            let pixel = y * mask.width as usize + x;
            // TMP depth increases away from the viewer. The flat centre is byte 15.
            let base = crate::terrain_art::base_depth(cell);
            return (mask.alpha[pixel] != 0)
                .then_some(base + HALF_HEIGHT - f32::from(mask.depth[pixel]));
        }
        let center = project_cell(cell.x, cell.y, cell.height);
        ((point[0] - center[0]).abs() / HALF_WIDTH + (point[1] - center[1]).abs() / HALF_HEIGHT
            <= 1.0)
            .then_some(crate::terrain_art::placeholder_depth(cell))
    }
    pub(crate) fn depth_mode(&self) -> crate::sprite::DepthMode {
        if self.artwork.is_some() {
            crate::sprite::DepthMode::Art
        } else {
            crate::sprite::DepthMode::Placeholder
        }
    }
    fn pick_with_depth(&self, camera: &Camera, screen: [f32; 2]) -> Option<(&Cell, f32)> {
        let p = camera.world(screen);
        let key = ((p[0] / CHUNK).floor() as i32, (p[1] / CHUNK).floor() as i32);
        self.chunks
            .get(&key)?
            .iter()
            .copied()
            .filter_map(|index| self.pixel_depth(index, p).map(|depth| (index, depth)))
            .max_by(|&(a, da), &(b, db)| {
                da.total_cmp(&db).then_with(|| {
                    let key = |i: usize| {
                        let c = &self.cells[i];
                        if self.artwork.is_some() {
                            (i64::from(c.x) + i64::from(c.y), 0, 0, i)
                        } else {
                            (i64::from(c.x) + i64::from(c.y), c.x, c.y, i)
                        }
                    };
                    key(a).cmp(&key(b))
                })
            })
            .map(|(i, depth)| (&self.cells[i], depth))
    }
    pub fn visible_depth(&self, camera: &Camera, screen: [f32; 2]) -> Option<f32> {
        self.pick_with_depth(camera, screen).map(|(_, depth)| depth)
    }
    pub fn pick_cell(&self, camera: &Camera, screen: [f32; 2]) -> Option<(i32, i32)> {
        self.pick_with_depth(camera, screen)
            .map(|(c, _)| (c.x, c.y))
    }
    pub fn pick_walkable(&self, camera: &Camera, screen: [f32; 2]) -> Option<(i32, i32)> {
        let (cell, walkable) = self.pick_movement_cell(camera, screen)?;
        walkable.then_some(cell)
    }

    /// Return the visible terrain cell and walkability from the same depth hit.
    pub(crate) fn pick_movement_cell(
        &self,
        camera: &Camera,
        screen: [f32; 2],
    ) -> Option<((i32, i32), bool)> {
        let (cell, _) = self.pick_with_depth(camera, screen)?;
        let walkable = if self.artwork.is_some() {
            !cell.blocked
        } else {
            self.heights.get(&(cell.x, cell.y))?.walkable
        };
        Some(((cell.x, cell.y), walkable))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{Cell, terrain_art::TileImage};

    fn tile(width: u32, height: u32, offset_x: i32, offset_y: i32, alpha: &[u8]) -> TileImage {
        let rgba = alpha.iter().flat_map(|&a| [30, 60, 90, a]).collect();
        TileImage {
            indices: Vec::new(),
            ramp: None,
            width,
            height,
            offset_x,
            offset_y,
            rgba,
            depth: vec![0; (width * height) as usize],
        }
    }

    #[test]
    fn tmp_depth_uses_the_unelevated_cell_centre_and_larger_bytes_are_farther() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 3,
                blocked: false,
            }],
        };
        let mut image = tile(3, 1, 0, 0, &[255; 3]);
        image.depth = vec![1, 15, 29];
        let art = TerrainArt {
            palette: None,
            tiles: vec![image],
            cells: vec![0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [100.0; 2],
        };
        let min = crate::terrain_art::rect(&terrain.cells[0], &art.tiles[0]).0;
        let base = crate::sprite::world_depth([0.5, 0.5, 0.0]);
        for (x, delta) in [14.0, 0.0, -14.0].into_iter().enumerate() {
            let point = camera.screen([min[0] + x as f32 + 0.5, min[1] + 0.5]);
            assert_eq!(index.visible_depth(&camera, point), Some(base + delta));
        }
    }

    #[test]
    fn artwork_pick_uses_alpha_height_offset_and_painter_order() {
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
        let mut front = vec![255; 16];
        front[0] = 0;
        let art = TerrainArt {
            palette: None,
            tiles: vec![tile(4, 4, 0, -10, &[255; 16]), tile(4, 4, 0, -10, &front)],
            cells: vec![0, 1],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let camera = Camera {
            center: [20.0, -10.0],
            zoom: 2.0,
            size: [800.0, 600.0],
        };
        let min = crate::terrain_art::rect(&terrain.cells[0], &art.tiles[0]).0;
        let transparent = camera.screen([min[0] + 0.5, min[1] + 0.5]);
        let opaque = camera.screen([min[0] + 1.5, min[1] + 0.5]);
        assert_eq!(index.pick_cell(&camera, transparent), Some((0, 0)));
        assert_eq!(index.pick_walkable(&camera, transparent), Some((0, 0)));
        assert_eq!(index.pick_cell(&camera, opaque), Some((1, 1)));
        assert_eq!(index.pick_walkable(&camera, opaque), None);
        assert_eq!(
            index.pick_cell(&camera, camera.screen([min[0] + 4.0, min[1] + 0.5])),
            None
        );
    }

    #[test]
    fn artwork_ties_follow_draw_index_and_overhang_is_indexed() {
        let terrain = TerrainPacket {
            cells: vec![
                Cell {
                    x: 1,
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
            ],
        };
        let art = TerrainArt {
            palette: None,
            tiles: vec![tile(64, 32, 0, 0, &[255; 64 * 32])],
            cells: vec![0, 0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        assert_eq!(
            index.pick_cell(&camera, camera.screen([1.5, 16.5])),
            Some((0, 1))
        );

        let one = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let overhang = TerrainArt {
            palette: None,
            tiles: vec![tile(2, 2, 0, -150, &[255; 4])],
            cells: vec![0],
        };
        let index = TerrainIndex::with_art(&one, &overhang).unwrap();
        let min = crate::terrain_art::rect(&one.cells[0], &overhang.tiles[0]).0;
        assert_eq!(
            index.pick_cell(&camera, camera.screen([min[0] + 0.5, min[1] + 0.5])),
            Some((0, 0))
        );
    }

    #[test]
    fn artwork_validation_rejects_inconsistent_inputs() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        assert!(matches!(
            TerrainIndex::with_art(&terrain, &TerrainArt::default()),
            Err(crate::TerrainArtError::CellCount { .. })
        ));
        let missing = TerrainArt {
            palette: None,
            tiles: vec![],
            cells: vec![0],
        };
        assert!(matches!(
            TerrainIndex::with_art(&terrain, &missing),
            Err(crate::TerrainArtError::MissingImage { .. })
        ));
        let bad = TerrainArt {
            palette: None,
            tiles: vec![tile(2, 2, 0, 0, &[255; 3])],
            cells: vec![0],
        };
        assert!(matches!(
            TerrainIndex::with_art(&terrain, &bad),
            Err(crate::TerrainArtError::InvalidImage { .. })
        ));
    }

    #[test]
    fn artwork_pick_uses_front_duplicate_cell_blocking() {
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
        let art = TerrainArt {
            palette: None,
            tiles: vec![tile(2, 2, 0, 0, &[255; 4])],
            cells: vec![0, 0],
        };
        let index = TerrainIndex::with_art(&terrain, &art).unwrap();
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        assert_eq!(
            index.pick_cell(&camera, camera.screen([-29.5, 0.5])),
            Some((0, 0))
        );
        assert_eq!(
            index.pick_walkable(&camera, camera.screen([-29.5, 0.5])),
            None
        );
    }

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
        assert!(!TerrainIndex::new(&terrain).is_walkable_cell(0, 0));
        assert!(!TerrainIndex::new(&terrain).is_walkable_cell(1, 0));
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
