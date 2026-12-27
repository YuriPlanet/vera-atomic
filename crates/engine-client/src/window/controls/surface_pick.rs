// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Visible layered-surface picking for committed pointer orders.

use crate::{Camera, terrain::TerrainIndex};
use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_math::SimFixed;
use engine_sim::{Position, SurfaceTarget};

use super::{AbilityTarget, EntityId, select_visible_excluding};
impl super::super::App {
    pub(crate) fn pick_entity(&self, camera: &Camera) -> Option<EntityId> {
        self.pick_at(camera, &self.display_frame, &self.display_sprites)
    }

    pub(in crate::window) fn pick_surface(&self, camera: &Camera) -> Option<SurfaceTarget> {
        self.pick_point(camera, false)
    }
    pub(super) fn pick_point(&self, camera: &Camera, movement: bool) -> Option<SurfaceTarget> {
        let host = &self.session.host;
        let map = host.map();
        let sim = host.sim();
        pick_surface_with(
            &self.terrain_index,
            camera,
            self.cursor,
            map,
            self.display_frame.fog.as_ref(),
            movement,
            |node, depth| {
                if !sim.surface_enabled(node) {
                    return None;
                }
                self.visuals
                    .deck_depth(node, camera.world(self.cursor), &self.terrain_index, depth)
            },
        )
    }

    pub(crate) fn pick_force_attack_target(&self, camera: &Camera) -> Option<AbilityTarget> {
        if let Some(entity) = self.pick_entity(camera) {
            return Some(AbilityTarget::Entity(entity));
        }
        self.pick_surface(camera).map(AbilityTarget::Surface)
    }

    pub(crate) fn pick_at(
        &self,
        camera: &Camera,
        frame: &engine_render_proto::RenderFramePacket,
        sprites: &crate::sprite::SpriteScene,
    ) -> Option<EntityId> {
        if frame.observer != self.frame.observer {
            return None;
        }
        let picked = select_visible_excluding(
            camera,
            &self.terrain_index,
            &frame.entities,
            sprites,
            self.visuals.hidden_entities(),
            self.cursor,
            self.cursor,
        )
        .into_iter()
        .next()?;
        // Pointer input can run between a simulation tick and its redraw.
        // Keep the pixel hit only if its disclosure is still the same.
        if frame.frame != self.frame.frame {
            let displayed = frame.entities.iter().find(|e| e.handle == picked)?;
            let current = self.frame.entities.iter().find(|e| e.handle == picked)?;
            if displayed.observed_key() != current.observed_key() {
                return None;
            }
        }
        EntityId::from_wire(picked.0)
    }
}
const Q32: f64 = 4_294_967_296.0;

fn position_at(cell: CellCoord, x: f64, y: f64) -> Option<Position> {
    if !x.is_finite()
        || !y.is_finite()
        || x.floor() != f64::from(cell.x)
        || y.floor() != f64::from(cell.y)
    {
        return None;
    }
    let bits = |value: f64, cell: i32| -> Option<i64> {
        let raw = (value * Q32).round();
        if !raw.is_finite() || raw < i64::MIN as f64 || raw > i64::MAX as f64 {
            return None;
        }
        let low = i64::from(cell) << 32;
        Some((raw as i64).clamp(low, low + (1_i64 << 32) - 1))
    };
    Some(Position {
        x: SimFixed::from_bits(bits(x, cell.x)?),
        y: SimFixed::from_bits(bits(y, cell.y)?),
    })
}

fn world_cell(u: f64, v: f64, height: i16) -> (f64, f64, CellCoord) {
    let sum =
        (v + f64::from(height) * f64::from(crate::HEIGHT_STEP)) / f64::from(crate::HALF_HEIGHT);
    let x = (sum + u / f64::from(crate::HALF_WIDTH)) * 0.5;
    let y = (sum - u / f64::from(crate::HALF_WIDTH)) * 0.5;
    (
        x,
        y,
        CellCoord {
            x: x.floor() as i32,
            y: y.floor() as i32,
        },
    )
}

/// A pointer ray translates both ground coordinates by the same amount.
/// Along this line the projected height of every supported ramp is monotone.
/// Choose the front endpoint when a face is exactly edge-on.
fn ray_position(x: f64, y: f64, cell: CellCoord, ramp: u8) -> Option<Position> {
    if ramp == 0 {
        return position_at(cell, x, y);
    }
    let dx = x - f64::from(cell.x);
    let dy = y - f64::from(cell.y);
    let mut lo = 0f64.max(-dx).max(-dy);
    let mut hi = 1f64.min(1. - dx).min(1. - dy);
    if lo > hi {
        return None;
    }
    let delta = |t: f64| {
        let bits = |d: f64| ((d + t).clamp(0., 1.) * Q32).round() as i64;
        let z = engine_map::sample_ramp(0, ramp, bits(dx), bits(dy), 1 << 32)?.height;
        Some(2. * t - z as f64 / Q32)
    };
    if delta(lo)? > 1. / Q32 || delta(hi)? < -1. / Q32 {
        return None;
    }
    for _ in 0..32 {
        let mid = (lo + hi) * 0.5;
        if delta(mid)? <= 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    position_at(cell, x + lo, y + lo)
}

/// Pick the nearest visible pixel surface under a screen cursor.
/// Existing entities are handled first by the caller; this is the explicit
/// point fallback and returns `None` when no visible map surface exists.
fn pick_surface_with(
    terrain: &TerrainIndex,
    camera: &Camera,
    cursor: [f32; 2],
    map: &engine_map::StaticMap,
    fog: Option<&engine_render_proto::fog::FogView>,
    movement: bool,
    pixel: impl Fn(SurfaceNode, f32) -> Option<f32>,
) -> Option<SurfaceTarget> {
    let [u, v] = camera.world(cursor).map(f64::from);
    let base_depth = terrain.visible_depth(camera, cursor);
    let base_cell = terrain.pick_cell(camera, cursor);
    let visible = |cell: CellCoord| {
        fog.is_none_or(|fog| fog.get(cell.x, cell.y) == engine_render_proto::fog::FogCell::Visible)
    };
    let mut best: Option<(f32, SurfaceTarget)> = None;
    for &level in map.surface_levels() {
        let (x, y, start) = world_cell(u, v, level);
        // Ramps rise by at most two terrain levels. At most four cells
        // intersect a level, independent of the map area.
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (Some(cx), Some(cy)) = (start.x.checked_add(dx), start.y.checked_add(dy)) else {
                continue;
            };
            let cell = CellCoord { x: cx, y: cy };
            if !visible(cell) {
                continue;
            }
            for surface in map
                .additional_surface_cells_at(cell)
                .filter(|s| s.terrain.height == level)
            {
                let Some(position) = ray_position(x, y, cell, surface.terrain.ramp) else {
                    continue;
                };
                if base_cell == Some((cx, cy)) && terrain.height(cx, cy) > level {
                    continue;
                }
                let Some(depth) = pixel(surface.node, terrain.surface_depth(cx, cy, level)) else {
                    continue;
                };
                if base_depth.is_some_and(|base| depth <= base) {
                    continue;
                }
                if best.as_ref().is_none_or(|(current, target)| {
                    depth
                        .total_cmp(current)
                        .then(surface.node.surface.cmp(&target.node.surface))
                        .is_gt()
                }) {
                    best = Some((
                        depth,
                        SurfaceTarget {
                            node: surface.node,
                            position,
                        },
                    ));
                }
            }
        }
    }
    if let Some((_, target)) = best {
        return Some(target);
    }
    let (bx, by) = base_cell?;
    let cell = CellCoord { x: bx, y: by };
    if map.cell(cell).is_none() || (!movement && !visible(cell)) {
        return None;
    }
    let height = terrain.height(cell.x, cell.y);
    let (x, y, _) = world_cell(u, v, height);
    if movement {
        return Some(SurfaceTarget {
            node: SurfaceNode {
                cell,
                surface: SurfaceId(0),
            },
            position: position_at(cell, f64::from(bx) + 0.5, f64::from(by) + 0.5)?,
        });
    }
    Some(SurfaceTarget {
        node: SurfaceNode {
            cell,
            surface: SurfaceId(0),
        },
        position: ray_position(x, y, cell, map.cell(cell)?.ramp)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{project, project_cell};
    use engine_map::{StaticMap, SurfaceCell, TerrainCell};
    use engine_render_proto::fog::{FogMode, FogView};
    use engine_render_proto::{Cell, TerrainPacket};
    use std::sync::Arc;

    #[test]
    fn ramp_ray_recovers_the_fractional_point_across_a_cell_edge() {
        let cell = CellCoord { x: 4, y: 6 };
        // At x = .75 the slope rises .75 level. Its flat projection
        // puts y in the previous cell.
        let point = ray_position(4.375, 5.75, cell, 1).unwrap();
        assert!(point.x.to_bits().abs_diff(fixed(4, 3)) <= 2);
        assert!(point.y.to_bits().abs_diff((6_i64 << 32) + (1 << 29)) <= 2);
        assert!(ray_position(4.375, 5.75, cell, 0).is_none());
    }

    fn pick_visible_surface(
        terrain: &TerrainIndex,
        camera: &Camera,
        cursor: [f32; 2],
        map: &StaticMap,
        fog: Option<&FogView>,
        enabled: impl Fn(SurfaceNode) -> bool,
    ) -> Option<SurfaceTarget> {
        pick_surface_with(terrain, camera, cursor, map, fog, false, |node, z| {
            enabled(node).then_some(z)
        })
    }
    fn terrain_cell(height: i16, blocked: bool) -> TerrainCell {
        TerrainCell {
            ramp: 0,
            height,
            blocked,
            edges: 15,
            land_type: 0,
        }
    }

    fn map_with(
        surfaces: &[(u16, i32, i32, i16)],
        blocked: &[(i32, i32)],
    ) -> (StaticMap, TerrainPacket, Camera) {
        let mut cells = Vec::new();
        for y in 0..6 {
            for x in 0..6 {
                cells.push((
                    CellCoord { x, y },
                    terrain_cell(0, blocked.contains(&(x, y))),
                ));
            }
        }
        let map = StaticMap::from_cells(cells.clone()).unwrap();
        let topology = surfaces
            .iter()
            .map(|&(surface, x, y, height)| SurfaceCell {
                node: SurfaceNode {
                    surface: SurfaceId(surface),
                    cell: CellCoord { x, y },
                },
                terrain: terrain_cell(height, false),
            })
            .collect();
        let map = map.with_topology(topology, vec![]).unwrap();
        let terrain = TerrainPacket {
            cells: cells
                .into_iter()
                .map(|(cell, terrain)| Cell {
                    x: cell.x,
                    y: cell.y,
                    height: terrain.height,
                    blocked: terrain.blocked,
                })
                .collect(),
        };
        let camera = Camera {
            center: project_cell(2, 2, 0),
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        (map, terrain, camera)
    }

    fn cursor_at(camera: &Camera, x: f32, y: f32, height: f32) -> [f32; 2] {
        camera.screen(project(x, y, height * 13.0 / 32.0))
    }

    fn fixed(cell: i32, quarters: i64) -> i64 {
        (i64::from(cell) << 32) + (quarters << 30)
    }

    fn assert_point(target: &SurfaceTarget, cx: i32, cy: i32, x: i64, y: i64) {
        assert_eq!(target.position.x.to_bits(), fixed(cx, x));
        assert_eq!(target.position.y.to_bits(), fixed(cy, y));
    }

    fn fog_with(mut hidden: Vec<(i32, i32)>) -> FogView {
        let mut cells = vec![2u8; 36];
        for (x, y) in hidden.drain(..) {
            cells[y as usize * 6 + x as usize] = 1;
        }
        FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 6,
            height: 6,
            cells: Arc::from(cells),
        }
    }

    #[test]
    fn front_surface_uses_its_own_cell_and_real_xy() {
        let (map, terrain, camera) = map_with(&[(7, 3, 3, 2)], &[]);
        let index = TerrainIndex::new(&terrain);
        let cursor = cursor_at(&camera, 3.25, 3.75, 2.0);
        assert_eq!(index.pick_cell(&camera, cursor), Some((2, 2)));
        let target = pick_visible_surface(&index, &camera, cursor, &map, None, |_| true).unwrap();
        assert_eq!(target.node.surface, SurfaceId(7));
        assert_eq!(target.node.cell, CellCoord { x: 3, y: 3 });
        assert_point(&target, 3, 3, 1, 3);

        let center = cursor_at(&camera, 3.5, 3.5, 2.0);
        let target = pick_visible_surface(&index, &camera, center, &map, None, |_| true).unwrap();
        assert_eq!(
            target.node,
            SurfaceNode {
                surface: SurfaceId(7),
                cell: CellCoord { x: 3, y: 3 }
            }
        );
        assert_point(&target, 3, 3, 2, 2);
    }

    #[test]
    fn nearest_visible_surface_wins_over_lower_layers() {
        let (map, terrain, camera) = map_with(&[(7, 3, 3, 2), (8, 3, 4, 3)], &[]);
        let index = TerrainIndex::new(&terrain);
        let cursor = cursor_at(&camera, 3.25, 3.75, 2.0);
        let target = pick_visible_surface(&index, &camera, cursor, &map, None, |_| true).unwrap();
        assert_eq!(
            target.node,
            SurfaceNode {
                surface: SurfaceId(8),
                cell: CellCoord { x: 3, y: 4 }
            }
        );
        assert_point(&target, 3, 4, 3, 1);
    }

    #[test]
    fn adjacent_deck_does_not_cover_base() {
        let (map, terrain, camera) = map_with(&[(7, 3, 2, 2)], &[]);
        let index = TerrainIndex::new(&terrain);
        let cursor = cursor_at(&camera, 3.25, 3.75, 2.0);
        let target = pick_visible_surface(&index, &camera, cursor, &map, None, |_| true).unwrap();
        assert_eq!(
            target.node,
            SurfaceNode {
                surface: SurfaceId(0),
                cell: CellCoord { x: 2, y: 2 }
            }
        );
        assert_point(&target, 2, 2, 1, 3);
    }

    #[test]
    fn transparent_pixel_of_present_surface_exposes_base() {
        use crate::sprite::{SpriteFrame, SpriteInstance};
        let (map, terrain, camera) = map_with(&[(7, 3, 3, 2)], &[]);
        let index = TerrainIndex::new(&terrain);
        let sprite = SpriteInstance {
            frame: Arc::new(SpriteFrame::new(
                2,
                1,
                0,
                0,
                vec![255, 255, 255, 0, 255, 255, 255, 255],
                vec![500., 500.],
            )),
            position: [3.5, 3.5, 26. / 32.],
            entity: engine_render_proto::Handle(1),
            opacity: 1.,
            tint: [1.; 3],
            lighting: [1.; 4],
            primary: false,
            pickable: false,
            pick_through: true,
            band: Default::default(),
            depth_offset: 0.,
            color_mask: [0; 3],
            ignore_fog: false,
        };
        for (dx, expected) in [(0.5, 0), (1.5, 7)] {
            let mut cursor = cursor_at(&camera, 3.5, 3.5, 2.);
            cursor[0] += dx;
            cursor[1] += 0.5;
            let result = pick_surface_with(&index, &camera, cursor, &map, None, false, |_, _| {
                sprite.static_pixel(camera.world(cursor), index.depth_mode())
            })
            .unwrap();
            assert_eq!(result.node.surface.0, expected);
        }
    }

    #[test]
    fn fog_edge_hides_surface_and_then_base() {
        let (map, terrain, camera) = map_with(&[(7, 3, 3, 2)], &[]);
        let index = TerrainIndex::new(&terrain);
        let cursor = cursor_at(&camera, 3.25, 3.75, 2.0);
        let surface_fog = fog_with(vec![(3, 3)]);
        let target =
            pick_visible_surface(&index, &camera, cursor, &map, Some(&surface_fog), |_| true)
                .unwrap();
        assert_eq!(
            target.node,
            SurfaceNode {
                surface: SurfaceId(0),
                cell: CellCoord { x: 2, y: 2 }
            }
        );
        assert_point(&target, 2, 2, 1, 3);
        let both_fog = fog_with(vec![(3, 3), (2, 2)]);
        for value in [0, 1] {
            let mut hidden = both_fog.clone();
            hidden.cells = Arc::from(vec![value; 36]);
            let movement = pick_surface_with(
                &index,
                &camera,
                cursor,
                &map,
                Some(&hidden),
                true,
                |_, _| panic!("reading hidden surface"),
            )
            .unwrap();
            assert_eq!(movement.node.surface, SurfaceId(0));
            assert_eq!(movement.node.cell, CellCoord { x: 2, y: 2 });
        }
        assert!(
            pick_visible_surface(&index, &camera, cursor, &map, Some(&both_fog), |_| true)
                .is_none()
        );
    }

    #[test]
    fn disabled_bridge_exposes_water_and_outside_has_no_candidate() {
        let (map, terrain, camera) = map_with(&[(7, 3, 3, 2)], &[(2, 2)]);
        let index = TerrainIndex::new(&terrain);
        let cursor = cursor_at(&camera, 3.25, 3.75, 2.0);
        assert_eq!(index.pick_cell(&camera, cursor), Some((2, 2)));
        let target = pick_visible_surface(&index, &camera, cursor, &map, None, |node| {
            node.surface.0 != 7
        })
        .unwrap();
        assert_eq!(
            target.node,
            SurfaceNode {
                surface: SurfaceId(0),
                cell: CellCoord { x: 2, y: 2 }
            }
        );
        assert_point(&target, 2, 2, 1, 3);
        assert!(pick_visible_surface(&index, &camera, [0.0, 0.0], &map, None, |_| true).is_none());
    }
}
