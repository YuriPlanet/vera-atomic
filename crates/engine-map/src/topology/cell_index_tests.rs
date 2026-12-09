// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn terrain(height: i16) -> crate::TerrainCell {
    crate::TerrainCell {
        ramp: 0,
        height,
        blocked: false,
        edges: 15,
        land_type: 0,
    }
}

fn map(extra: Vec<SurfaceCell>) -> StaticMap {
    StaticMap::from_cells(
        (0..3)
            .map(|x| (CellCoord { x, y: 0 }, terrain(0)))
            .collect(),
    )
    .unwrap()
    .with_topology(extra, Vec::new())
    .unwrap()
}

fn surface(id: u16, x: i32) -> SurfaceCell {
    SurfaceCell {
        node: SurfaceNode {
            surface: SurfaceId(id),
            cell: CellCoord { x, y: 0 },
        },
        terrain: terrain(id as i16),
    }
}

#[test]
fn position_index_orders_only_local_surfaces_and_preserves_fingerprint() {
    let extra = vec![surface(9, 0), surface(2, 2), surface(3, 0)];
    let forward = map(extra.clone());
    let reverse = map(extra.into_iter().rev().collect());
    assert_eq!(forward.fingerprint(), reverse.fingerprint());
    let ids: Vec<_> = forward
        .additional_surface_cells_at(CellCoord { x: 0, y: 0 })
        .map(|item| item.node.surface.0)
        .collect();
    assert_eq!(ids, [3, 9]);
    assert_eq!(
        forward
            .additional_surface_cells_at(CellCoord { x: 2, y: 0 })
            .map(|item| item.node.surface.0)
            .collect::<Vec<_>>(),
        [2]
    );
    assert_eq!(
        forward
            .additional_surface_cells_at(CellCoord { x: 1, y: 0 })
            .count(),
        0
    );
    assert_eq!(
        forward
            .additional_surface_cells_at(CellCoord { x: -1, y: 0 })
            .count(),
        0
    );
    assert_eq!(
        map(Vec::new())
            .additional_surface_cells_at(CellCoord { x: 0, y: 0 })
            .count(),
        0
    );
}
