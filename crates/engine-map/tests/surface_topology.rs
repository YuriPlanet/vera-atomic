// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{
    CellCoord, NodeIndex, StaticMap, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode, TerrainCell,
};

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn node(x: i32, y: i32, surface: u16) -> SurfaceNode {
    SurfaceNode {
        cell: cell(x, y),
        surface: SurfaceId(surface),
    }
}
fn terrain(land_type: u8) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type,
    }
}
fn map(width: i32, height: i32) -> StaticMap {
    StaticMap::from_cells(
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (cell(x, y), terrain(0))))
            .collect(),
    )
    .unwrap()
}
fn upper(x: i32, y: i32, surface: u16) -> SurfaceCell {
    SurfaceCell {
        node: node(x, y, surface),
        terrain: TerrainCell {
            height: 4,
            ..terrain(0)
        },
    }
}

#[test]
fn two_surfaces_keep_distinct_direct_indices_and_links() {
    let a = upper(1, 0, 7);
    let b = upper(2, 0, 7);
    let entry = SurfaceLink {
        from: node(0, 0, 0),
        to: a.node,
        entry_mask: 1,
        transit_ticks: 0,
    };
    let exit = SurfaceLink {
        from: b.node,
        to: node(3, 0, 0),
        entry_mask: u8::MAX,
        transit_ticks: 0,
    };
    let m = map(4, 2)
        .with_topology(vec![b, a], vec![exit, entry])
        .unwrap();
    assert_eq!(
        m.surface_ids().collect::<Vec<_>>(),
        [SurfaceId(0), SurfaceId(7)]
    );
    let bottom = m.node_index(node(1, 0, 0)).unwrap();
    let top = m.node_index(a.node).unwrap();
    assert_ne!(bottom, top);
    assert_eq!(m.node_at(bottom), Some(node(1, 0, 0)));
    assert_eq!(m.node_at(top), Some(a.node));
    assert_eq!(m.surface_cell(a.node).unwrap().height, 4);
    assert_eq!(m.surface_links(node(0, 0, 0)), &[entry]);
    assert!(m.surface_links(a.node).is_empty());
    for i in 0..m.node_slots() {
        if let Some(n) = m.node_at(NodeIndex::from_usize(i)) {
            assert_eq!(m.node_index(n).unwrap().as_usize(), i);
        }
    }
    assert!(m.node_index(node(3, 1, 7)).is_none());
    assert!(m.node_at(NodeIndex::from_usize(m.node_slots())).is_none());
}

#[test]
fn clearance_distinguishes_water_holes_edges_and_surfaces() {
    let mut cells = vec![];
    for y in 0..3 {
        for x in 0..4 {
            if (x, y) != (3, 2) {
                cells.push((cell(x, y), terrain(if x >= 2 { 3 } else { 0 })));
            }
        }
    }
    let mixed = StaticMap::from_cells(cells).unwrap();
    assert_eq!(mixed.clearance(node(0, 0, 0)), 2);
    assert_eq!(mixed.clearance(node(1, 0, 0)), 1);
    assert_eq!(mixed.clearance(node(2, 0, 0)), 2);
    assert_eq!(mixed.clearance(node(2, 1, 0)), 1);
    assert_eq!(mixed.clearance(node(3, 2, 0)), 0);
    let mut blocked_edge = terrain(0);
    blocked_edge.edges &= !1;
    let edge_map = StaticMap::from_cells(vec![
        (cell(0, 0), blocked_edge),
        (cell(1, 0), terrain(0)),
        (cell(0, 1), terrain(0)),
        (cell(1, 1), terrain(0)),
    ])
    .unwrap();
    assert_eq!(edge_map.clearance(node(0, 0, 0)), 1);
    let layered = map(3, 3)
        .with_topology(
            vec![
                upper(0, 0, 2),
                upper(1, 0, 2),
                upper(0, 1, 2),
                upper(1, 1, 2),
            ],
            vec![],
        )
        .unwrap();
    assert_eq!(layered.clearance(node(0, 0, 2)), 2);
    assert_eq!(layered.clearance(node(0, 0, 0)), 3);
}

#[test]
fn clearance_saturates_at_255() {
    let map = map(256, 256);
    assert_eq!(map.clearance(node(0, 0, 0)), 255);
    assert_eq!(map.clearance(node(1, 1, 0)), 255);
    assert_eq!(map.clearance(node(2, 2, 0)), 254);
}

#[test]
fn canonical_fingerprint_and_invalid_inputs() {
    let base = map(4, 1);
    assert!(!base.has_topology());
    let base_link = SurfaceLink {
        from: node(0, 0, 0),
        to: node(3, 0, 0),
        entry_mask: 255,
        transit_ticks: 0,
    };
    assert!(
        base.clone()
            .with_topology(vec![], vec![base_link])
            .unwrap()
            .has_topology()
    );
    let old = base.fingerprint();
    assert_eq!(
        base.clone()
            .with_topology(vec![], vec![])
            .unwrap()
            .fingerprint(),
        old
    );
    let a = upper(1, 0, 4);
    let b = upper(2, 0, 4);
    let link = SurfaceLink {
        from: a.node,
        to: b.node,
        entry_mask: 3,
        transit_ticks: 0,
    };
    let first = base.clone().with_topology(vec![a, b], vec![link]).unwrap();
    let second = base.clone().with_topology(vec![b, a], vec![link]).unwrap();
    assert_eq!(first.fingerprint(), second.fingerprint());
    assert_ne!(first.fingerprint(), old);
    assert_ne!(
        first.fingerprint(),
        base.clone()
            .with_topology(
                vec![a, b],
                vec![SurfaceLink {
                    entry_mask: 1,
                    transit_ticks: 0,
                    ..link
                }]
            )
            .unwrap()
            .fingerprint()
    );
    assert!(base.clone().with_topology(vec![a, a], vec![]).is_err());
    assert!(
        base.clone()
            .with_topology(vec![upper(8, 0, 3)], vec![])
            .is_err()
    );
    assert!(
        base.clone()
            .with_topology(vec![upper(1, 0, 0)], vec![])
            .is_err()
    );
    assert!(
        base.clone()
            .with_topology(vec![a, b], vec![link, link])
            .is_err()
    );
    assert!(base.clone().with_topology(vec![a], vec![link]).is_err());
    assert!(
        base.with_topology(
            vec![a, b],
            vec![SurfaceLink {
                entry_mask: 0,
                transit_ticks: 0,
                ..link
            }]
        )
        .is_err()
    );
}

#[test]
fn additional_surface_capacity_tracks_base_slots_and_rejects_overflow() {
    let empty = StaticMap::default();
    assert_eq!(empty.surface_cell_capacity(), 0);
    let base = map(2, 1);
    assert_eq!(base.surface_cell_capacity(), 2);
    assert!(
        base.clone()
            .with_topology(vec![upper(0, 0, 1), upper(0, 0, 2)], vec![])
            .is_ok()
    );
    assert!(
        base.with_topology(vec![upper(0, 0, 1), upper(0, 0, 2), upper(1, 0, 2)], vec![])
            .is_err()
    );
}

#[test]
fn compact_layer_indices_cover_base_and_sparse_surface_ids() {
    for base in [map(0, 0), map(1, 1)] {
        assert_eq!(base.surface_layer_count(), 1);
        assert_eq!(base.surface_layer_index(SurfaceId(0)), Some(0));
        assert_eq!(base.surface_layer_index(SurfaceId(u16::MAX)), None);
        assert!(!base.has_topology());
    }
    let layered = map(2, 1)
        .with_topology(vec![upper(1, 0, u16::MAX), upper(0, 0, 3)], Vec::new())
        .unwrap();
    assert_eq!(layered.surface_layer_count(), 3);
    assert_eq!(layered.surface_layer_index(SurfaceId(0)), Some(0));
    assert_eq!(layered.surface_layer_index(SurfaceId(3)), Some(1));
    assert_eq!(layered.surface_layer_index(SurfaceId(u16::MAX)), Some(2));
    assert_eq!(layered.surface_layer_index(SurfaceId(4)), None);
}
