// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation camera limits computed once from playable map cells.
use crate::{Camera, HALF_HEIGHT, HALF_WIDTH, project_cell};
use engine_map::StaticMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlayableView {
    min: [f32; 2],
    max: [f32; 2],
}

impl PlayableView {
    pub fn from_map(map: &StaticMap) -> Option<Self> {
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for (cell, terrain) in map.cells() {
            if map.is_playable(cell) != Some(true) {
                continue;
            }
            // Keep the flat footprint for established scrolling, and include the
            // actual elevated draw position so high plateaus remain reachable.
            for point in [
                project_cell(cell.x, cell.y, 0),
                project_cell(cell.x, cell.y, terrain.height),
            ] {
                for axis in 0..2 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
        }
        if !min[0].is_finite() {
            return None;
        }
        Some(Self {
            min: [min[0] - HALF_WIDTH, min[1] - HALF_HEIGHT],
            max: [max[0] + HALF_WIDTH, max[1] + HALF_HEIGHT],
        })
    }

    /// Restrict the tactical viewport, not the full window, to the playfield.
    /// Center an axis when the view exceeds the map, avoiding boundary oscillation.
    pub fn clamp(self, camera: &mut Camera, tactical: [f32; 4]) {
        if !camera.zoom.is_finite() || camera.zoom <= 0.0 || tactical.iter().any(|v| !v.is_finite())
        {
            return;
        }
        for axis in 0..2 {
            let start = (tactical[axis] - camera.size[axis] * 0.5) / camera.zoom;
            let end = (tactical[axis + 2] - camera.size[axis] * 0.5) / camera.zoom;
            let low = self.min[axis] - start;
            let high = self.max[axis] - end;
            camera.center[axis] = if low > high {
                (low + high) * 0.5
            } else {
                camera.center[axis].clamp(low, high)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, TerrainCell};

    #[test]
    fn playable_view_unions_flat_and_elevated_cells_but_excludes_outer_cells() {
        let cell = TerrainCell {
            height: 25,
            ramp: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        let map = StaticMap::from_cells_with_playability(vec![
            (CellCoord { x: 0, y: 0 }, cell, true),
            (CellCoord { x: 1, y: 0 }, cell, true),
            (CellCoord { x: 20, y: 0 }, cell, false),
        ])
        .unwrap();
        assert_eq!(
            PlayableView::from_map(&map),
            Some(PlayableView {
                min: [-30.0, -375.0],
                max: [60.0, 45.0]
            })
        );
    }

    #[test]
    fn camera_can_center_on_a_small_elevated_playfield() {
        let cell = TerrainCell {
            height: 25,
            ramp: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        let position = CellCoord { x: 0, y: 0 };
        let map = StaticMap::from_cells_with_playability(vec![(position, cell, true)]).unwrap();
        let bounds = PlayableView::from_map(&map).unwrap();
        let center = project_cell(position.x, position.y, cell.height);
        let mut camera = Camera {
            center,
            zoom: 1.0,
            size: [60.0, 30.0],
        };
        bounds.clamp(&mut camera, [0.0, 0.0, 60.0, 30.0]);
        assert_eq!(camera.center, center);
        assert_eq!(camera.screen(center), [30.0, 15.0]);
    }
    #[test]
    fn camera_clamp_uses_tactical_insets_zoom_and_stable_oversize() {
        let area = PlayableView {
            min: [0.0, 0.0],
            max: [500.0, 300.0],
        };
        let mut camera = Camera {
            center: [-100.0, 400.0],
            zoom: 2.0,
            size: [400.0, 200.0],
        };
        area.clamp(&mut camera, [50.0, 0.0, 300.0, 200.0]);
        assert_eq!(camera.center, [75.0, 250.0]);
        let big = [0.0, 0.0, 400.0, 200.0];
        camera.zoom = 0.1;
        area.clamp(&mut camera, big);
        assert_eq!(camera.center, [250.0, 150.0]);
        area.clamp(&mut camera, big);
        assert_eq!(camera.center, [250.0, 150.0]);
    }
}
