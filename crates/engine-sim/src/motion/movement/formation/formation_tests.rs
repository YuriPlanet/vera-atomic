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
