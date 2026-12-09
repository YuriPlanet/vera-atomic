// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn augmentation_can_reassign_across_multiple_land_types() {
    let cells: Vec<_> = (0..3)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                engine_map::TerrainCell {
                    ramp: 0,
                    land_type: x as u8,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let cell = |x| CellCoord { x, y: 0 };
    let mut matcher = FormationMatcher::new(
        &[0b011, 0b110, 0b100],
        &[0, 0, 0],
        &[1, 1, 1],
        vec![Some(cell(1)), Some(cell(2)), None],
        &map,
    );
    matcher.offer(cell(0), 0, &mut 0).unwrap();
    assert_eq!(
        matcher.destinations,
        [Some(cell(0)), Some(cell(1)), Some(cell(2))]
    );
    assert_eq!(matcher.remaining, 0);
}

#[test]
fn augmentation_preserves_each_actors_clearance() {
    let cells = (0..2)
        .flat_map(|y| {
            (0..4).map(move |x| {
                (
                    CellCoord { x, y },
                    engine_map::TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: y == 1 && x >= 2,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let wide_cell = CellCoord { x: 0, y: 0 };
    let narrow_cell = CellCoord { x: 3, y: 0 };
    let mut matcher =
        FormationMatcher::new(&[1, 1], &[0, 0], &[1, 2], vec![Some(wide_cell), None], &map);
    let class = matcher.class(&map, narrow_cell, 0);
    matcher.offer(narrow_cell, class, &mut 0).unwrap();
    assert_eq!(matcher.destinations, [Some(narrow_cell), Some(wide_cell)]);
}
