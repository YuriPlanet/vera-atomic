// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation and input calculations, independent of simulation state.
#![forbid(unsafe_code)]

#[cfg(feature = "app")]
pub mod app;
#[cfg(all(feature = "app", feature = "window"))]
pub mod window;

pub mod damage_stages;
pub mod geometry;
#[cfg(feature = "window")]
pub mod gpu;
#[cfg(feature = "app")]
pub mod ini;
pub mod lighting;
pub mod presentation;
#[cfg(feature = "app")]
pub mod session;
#[cfg(feature = "app")]
pub mod sidebar;
#[cfg(feature = "app")]
pub mod sidebar_render;
pub mod sprite;
pub mod terrain;
mod terrain_art;
#[cfg(feature = "app")]
pub mod ui_canvas;
#[cfg(feature = "app")]
pub mod visuals;
pub use terrain_art::TerrainArtError;

use engine_math::{TERRAIN_LEVEL_Q32, terrain_level_z};
use engine_render_proto::{Entity, Handle, TerrainPacket};
use std::collections::BTreeSet;

// Retail TMP diamonds are 60 by 30 pixels; one terrain level is 15 pixels.
pub const HALF_WIDTH: f32 = 30.0;
pub const HALF_HEIGHT: f32 = 15.0;
pub const HEIGHT_STEP: f32 = 15.0;
const Q32: f64 = 4_294_967_296.0;

/// Orthographic isometric camera. World X points southeast and Y southwest.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: [f32; 2],
    pub zoom: f32,
    pub size: [f32; 2],
}

/// Project world-cell coordinates, including absolute world z.
pub fn project(x: f32, y: f32, z: f32) -> [f32; 2] {
    [
        (x - y) * HALF_WIDTH,
        (x + y) * HALF_HEIGHT
            - (f64::from(z) * f64::from(HEIGHT_STEP) * Q32 / TERRAIN_LEVEL_Q32 as f64) as f32,
    ]
}

/// Project the center of a terrain cell, in the same coordinates as entities.
pub fn project_cell(x: i32, y: i32, height: i16) -> [f32; 2] {
    project(
        x as f32 + 0.5,
        y as f32 + 0.5,
        (terrain_level_z(height).to_bits() as f64 / Q32) as f32,
    )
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

/// Project an entity's absolute world position without adding terrain height.
pub fn project_entity(entity: &Entity) -> [f32; 2] {
    let [x, y] = entity_xy(entity);
    project(x, y, (entity.z as f64 / Q32) as f32)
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

    pub(crate) fn relative_zoom(zoom: f32) -> f32 {
        zoom.clamp(0.05, 8.0)
    }

    pub fn zoom_at(&mut self, position: [f32; 2], factor: f32, base: f32) {
        if !factor.is_finite() || !base.is_finite() || base <= 0.0 || factor <= 0.0 {
            return;
        }
        let before = self.world(position);
        self.zoom = Self::relative_zoom(self.zoom / base * factor) * base;
        let after = self.world(position);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }
}

/// Select projected centers in a rectangle or the nearest unit for a click.
pub fn select(
    camera: &Camera,
    entities: &[Entity],
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let click = (start[0] - end[0]).hypot(start[1] - end[1]) < 5.0;
    let mut selected = BTreeSet::new();
    let mut closest = None;
    for entity in entities {
        let p = camera.screen(project_entity(entity));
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
    use crate::terrain::TerrainIndex;
    use engine_render_proto::{Cell, Entity, Layer};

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
            handle: Handle((1u64 << 32) | u64::from(slot)),
            x: i64::from(x) << 32,
            y: i64::from(y) << 32,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }
    }
    #[test]
    fn projection_and_pick_follow_axes_and_height() {
        assert_eq!(project(1.0, 0.0, 0.0), [30.0, 15.0]);
        assert_eq!(project(0.0, 1.0, 0.0), [-30.0, 15.0]);
        assert_eq!(project_cell(0, 0, 0), [0.0, 15.0]);
        assert_eq!(project_cell(1, 0, 0), [30.0, 30.0]);
        assert_eq!(project_cell(0, 1, 0), [-30.0, 30.0]);
        assert_eq!(project_cell(0, 0, 1), [0.0, 0.0]);
        let camera = Camera::fit(&terrain(), [800.0, 600.0]);
        assert_eq!(
            TerrainIndex::new(&terrain()).pick_cell(&camera, camera.screen(project_cell(2, 3, 1))),
            Some((2, 3))
        );
        assert_eq!(
            TerrainIndex::new(&terrain()).pick_cell(&camera, [0.0, 0.0]),
            None
        );
    }

    #[test]
    fn terrain_and_entity_world_height_share_projection_and_selection() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        for level in [-3_i16, 0, 4] {
            let terrain = TerrainPacket {
                cells: vec![Cell {
                    x: 2,
                    y: 3,
                    height: level,
                    blocked: false,
                }],
            };
            let index = TerrainIndex::new(&terrain);
            let mut ground = entity(1, 2, 3);
            ground.x += 1_i64 << 31;
            ground.y += 1_i64 << 31;
            ground.z = terrain_level_z(level).to_bits();
            let projected = project_entity(&ground);
            assert_eq!(projected, project_cell(2, 3, level));
            assert_eq!(
                projected[1],
                project_cell(2, 3, 0)[1] - f32::from(level) * HEIGHT_STEP
            );
            let center = camera.screen(projected);
            assert_eq!(index.pick_cell(&camera, center), Some((2, 3)));
            assert_eq!(
                select(&camera, &[ground], center, center),
                BTreeSet::from([ground.handle])
            );
        }
        let world_cell = project(0.0, 0.0, 1.0);
        assert!((world_cell[1] + HEIGHT_STEP * 32.0 / 13.0).abs() < 0.0001);

        for level in [i16::MIN, 7, i16::MAX] {
            assert_eq!(
                project_cell(0, 0, level)[1],
                15.0 - f32::from(level) * HEIGHT_STEP
            );
        }
    }

    #[test]
    fn terrain_level_seven_bottom_vertex_is_pickable() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 7,
                blocked: false,
            }],
        };
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        assert_eq!(
            TerrainIndex::new(&terrain).pick_cell(&camera, [400.0, 225.0]),
            Some((0, 0))
        );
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
            assert_eq!(
                TerrainIndex::new(&terrain).pick_cell(&camera, center),
                Some((cell.x, cell.y))
            );
            assert_eq!(
                TerrainIndex::new(&terrain).pick_walkable(&camera, center),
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
            TerrainIndex::new(&neighbors).pick_cell(&camera, camera.screen(project(2.5, 3.5, 0.0))),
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
        camera.zoom_at(p, 2.0, 1.0);
        let after = camera.world(p);
        assert!((before[0] - after[0]).abs() < 0.001 && (before[1] - after[1]).abs() < 0.001);
        let center = camera.screen(project(2.0, 3.0, 0.0));
        let selected = select(
            &camera,
            &[entity(1, 2, 3), entity(2, 4, 3)],
            [center[0] - 8.0, center[1] - 8.0],
            [center[0] + 8.0, center[1] + 8.0],
        );
        assert_eq!(selected, BTreeSet::from([Handle((1u64 << 32) | 1)]));
    }
    #[test]
    fn box_selection_keeps_all_thousand_distinct_handles() {
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let entities: Vec<_> = (0..1000).map(|slot| entity(slot, 0, 0)).collect();
        let selected = select(&camera, &entities, [390.0, 290.0], [410.0, 310.0]);
        assert_eq!(selected.len(), 1000);
    }

    #[test]
    fn select_uses_absolute_entity_height_for_click_and_box() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let ground = entity(1, 2, 3);
        let mut air = entity(2, 2, 3);
        air.z = 4_i64 << 32;
        air.layer = Layer::Air;
        let entities = [ground, air];
        let low = camera.screen(project_entity(&ground));
        let high = camera.screen(project_entity(&air));
        assert_eq!(low[0], high[0]);
        assert!((low[1] - high[1] - 4.0 * HEIGHT_STEP * 32.0 / 13.0).abs() < 0.0001);
        assert_eq!(
            select(&camera, &entities, high, high),
            BTreeSet::from([air.handle])
        );
        assert_eq!(
            select(&camera, &entities, low, low),
            BTreeSet::from([ground.handle])
        );
        assert_eq!(
            select(
                &camera,
                &entities,
                [high[0] - 4.0, high[1] - 4.0],
                [high[0] + 4.0, high[1] + 4.0]
            ),
            BTreeSet::from([air.handle])
        );
    }
}
