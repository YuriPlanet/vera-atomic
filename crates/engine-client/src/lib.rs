//! Presentation and input calculations, independent of simulation state.
#![forbid(unsafe_code)]

pub mod geometry;
#[cfg(feature = "window")]
pub mod gpu;

use engine_render_proto::{Entity, Handle, TerrainPacket};
use std::collections::BTreeSet;

pub const HALF_WIDTH: f32 = 32.0;
pub const HALF_HEIGHT: f32 = 16.0;
pub const HEIGHT_STEP: f32 = 8.0;
const Q32: f64 = 4_294_967_296.0;

/// Orthographic isometric camera. World X points southeast and Y southwest.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: [f32; 2],
    pub zoom: f32,
    pub size: [f32; 2],
}

pub fn project(x: f32, y: f32, height: f32) -> [f32; 2] {
    [
        (x - y) * HALF_WIDTH,
        (x + y) * HALF_HEIGHT - height * HEIGHT_STEP,
    ]
}

/// Project the center of a terrain cell, in the same coordinates as entities.
pub fn project_cell(x: i32, y: i32, height: i16) -> [f32; 2] {
    project(x as f32 + 0.5, y as f32 + 0.5, f32::from(height))
}

/// Project a grid-facing angle into a normalized screen direction.
pub fn facing_direction(facing: u16) -> [f32; 2] {
    let angle = f32::from(facing) * std::f32::consts::TAU / 65536.0;
    let p = project(angle.cos(), angle.sin(), 0.0);
    let length = p[0].hypot(p[1]);
    [p[0] / length, p[1] / length]
}

pub fn entity_xy(entity: &Entity) -> [f32; 2] {
    [
        (entity.x as f64 / Q32) as f32,
        (entity.y as f64 / Q32) as f32,
    ]
}

impl Camera {
    pub fn fit(terrain: &TerrainPacket, size: [f32; 2]) -> Self {
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for c in &terrain.cells {
            let p = project_cell(c.x, c.y, c.height);
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        if terrain.cells.is_empty() {
            return Self {
                center: [0.0, 0.0],
                zoom: 1.0,
                size,
            };
        }
        let extent = [
            max[0] - min[0] + 2.0 * HALF_WIDTH,
            max[1] - min[1] + 2.0 * HALF_HEIGHT,
        ];
        Self {
            center: [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
            zoom: (size[0] / extent[0])
                .min(size[1] / extent[1])
                .clamp(0.05, 3.0)
                * 0.9,
            size,
        }
    }

    pub fn screen(&self, world: [f32; 2]) -> [f32; 2] {
        [
            (world[0] - self.center[0]) * self.zoom + self.size[0] / 2.0,
            (world[1] - self.center[1]) * self.zoom + self.size[1] / 2.0,
        ]
    }

    pub fn world(&self, screen: [f32; 2]) -> [f32; 2] {
        [
            (screen[0] - self.size[0] / 2.0) / self.zoom + self.center[0],
            (screen[1] - self.size[1] / 2.0) / self.zoom + self.center[1],
        ]
    }

    pub fn zoom_at(&mut self, position: [f32; 2], factor: f32) {
        let before = self.world(position);
        self.zoom = (self.zoom * factor).clamp(0.05, 8.0);
        let after = self.world(position);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }

    /// Pick the visually foremost diamond; returns none outside actual terrain.
    pub fn pick_cell(&self, terrain: &TerrainPacket, screen: [f32; 2]) -> Option<(i32, i32)> {
        let p = self.world(screen);
        terrain
            .cells
            .iter()
            .filter_map(|cell| {
                let c = project_cell(cell.x, cell.y, cell.height);
                let distance = (p[0] - c[0]).abs() / HALF_WIDTH + (p[1] - c[1]).abs() / HALF_HEIGHT;
                (distance <= 1.0).then_some((i64::from(cell.x) + i64::from(cell.y), cell.x, cell.y))
            })
            .max()
            .map(|(_, x, y)| (x, y))
    }

    /// Reject a blocked foreground cell rather than clicking through it.
    pub fn pick_walkable(&self, terrain: &TerrainPacket, screen: [f32; 2]) -> Option<(i32, i32)> {
        let target = self.pick_cell(terrain, screen)?;
        terrain
            .cells
            .iter()
            .any(|c| (c.x, c.y) == target && !c.blocked)
            .then_some(target)
    }
}

/// Select projected centers in a rectangle or the nearest unit for a click.
pub fn select(
    camera: &Camera,
    entities: &[Entity],
    terrain: &TerrainPacket,
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let heights: std::collections::HashMap<_, _> = terrain
        .cells
        .iter()
        .map(|c| ((c.x, c.y), c.height))
        .collect();
    let click = (start[0] - end[0]).hypot(start[1] - end[1]) < 5.0;
    let mut selected = BTreeSet::new();
    let mut closest = None;
    for entity in entities {
        let [x, y] = entity_xy(entity);
        let h = heights
            .get(&(x.floor() as i32, y.floor() as i32))
            .copied()
            .unwrap_or(0);
        let p = camera.screen(project(x, y, f32::from(h)));
        if click {
            let d = (p[0] - end[0]).hypot(p[1] - end[1]);
            if d <= 12.0 && closest.is_none_or(|(best, _)| d < best) {
                closest = Some((d, entity.handle));
            }
        } else if p[0] >= start[0].min(end[0])
            && p[0] <= start[0].max(end[0])
            && p[1] >= start[1].min(end[1])
            && p[1] <= start[1].max(end[1])
        {
            selected.insert(entity.handle);
        }
    }
    if let Some((_, handle)) = closest {
        selected.insert(handle);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{Cell, Entity};

    fn terrain() -> TerrainPacket {
        TerrainPacket {
            cells: vec![Cell {
                x: 2,
                y: 3,
                height: 1,
                blocked: false,
            }],
        }
    }
    fn entity(slot: u32, x: i32, y: i32) -> Entity {
        Entity {
            handle: Handle {
                slot,
                generation: 1,
            },
            x: i64::from(x) << 32,
            y: i64::from(y) << 32,
            facing: 0,
            house: 0,
            appearance: None,
        }
    }
    #[test]
    fn projection_and_pick_follow_axes_and_height() {
        assert_eq!(project(1.0, 0.0, 0.0), [32.0, 16.0]);
        assert_eq!(project(0.0, 1.0, 0.0), [-32.0, 16.0]);
        let camera = Camera::fit(&terrain(), [800.0, 600.0]);
        assert_eq!(
            camera.pick_cell(&terrain(), camera.screen(project_cell(2, 3, 1))),
            Some((2, 3))
        );
        assert_eq!(camera.pick_cell(&terrain(), [0.0, 0.0]), None);
    }
    #[test]
    fn cell_centers_and_cardinal_facing_agree_with_grid() {
        let cells = (-1..=1)
            .flat_map(|y| {
                (-1..=1).map(move |x| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: x == 1 && y == 0,
                })
            })
            .collect();
        let terrain = TerrainPacket { cells };
        let camera = Camera::fit(&terrain, [800.0, 600.0]);
        for cell in &terrain.cells {
            let center = camera.screen(project_cell(cell.x, cell.y, cell.height));
            assert_eq!(camera.pick_cell(&terrain, center), Some((cell.x, cell.y)));
            assert_eq!(
                camera.pick_walkable(&terrain, center),
                (!cell.blocked).then_some((cell.x, cell.y))
            );
        }
        let neighbors = TerrainPacket {
            cells: [(2, 3), (1, 3), (3, 3), (2, 2), (2, 4)]
                .into_iter()
                .map(|(x, y)| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
                .collect(),
        };
        assert_eq!(
            camera.pick_cell(&neighbors, camera.screen(project(2.5, 3.5, 0.0))),
            Some((2, 3))
        );
        assert_eq!(project_cell(0, 0, 0), project(0.5, 0.5, 0.0));
        for (facing, x, y) in [
            (0, 1.0, 0.0),
            (16384, 0.0, 1.0),
            (32768, -1.0, 0.0),
            (49152, 0.0, -1.0),
        ] {
            let expected = project(x, y, 0.0);
            let actual = facing_direction(facing);
            let length = expected[0].hypot(expected[1]);
            assert!((actual[0] - expected[0] / length).abs() < 0.00001);
            assert!((actual[1] - expected[1] / length).abs() < 0.00001);
        }
    }
    #[test]
    fn zoom_preserves_cursor_and_box_selects_handles() {
        let mut camera = Camera::fit(&terrain(), [800.0, 600.0]);
        let p = [100.0, 150.0];
        let before = camera.world(p);
        camera.zoom_at(p, 2.0);
        let after = camera.world(p);
        assert!((before[0] - after[0]).abs() < 0.001 && (before[1] - after[1]).abs() < 0.001);
        let center = camera.screen(project(2.0, 3.0, 1.0));
        let selected = select(
            &camera,
            &[entity(1, 2, 3), entity(2, 4, 3)],
            &terrain(),
            [center[0] - 8.0, center[1] - 8.0],
            [center[0] + 8.0, center[1] + 8.0],
        );
        assert_eq!(
            selected,
            BTreeSet::from([Handle {
                slot: 1,
                generation: 1
            }])
        );
    }
    #[test]
    fn box_selection_keeps_all_thousand_distinct_handles() {
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let entities: Vec<_> = (0..1000).map(|slot| entity(slot, 0, 0)).collect();
        let selected = select(
            &camera,
            &entities,
            &TerrainPacket::default(),
            [390.0, 290.0],
            [410.0, 310.0],
        );
        assert_eq!(selected.len(), 1000);
    }
}
