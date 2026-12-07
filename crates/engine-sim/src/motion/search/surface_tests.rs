// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{SurfaceCell, SurfaceLink, TerrainCell};

fn node(surface: u16, x: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: CellCoord { x, y: 0 },
    }
}

fn terrain() -> TerrainCell {
    TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    }
}

fn map(cells: &[SurfaceNode], links: Vec<SurfaceLink>) -> StaticMap {
    StaticMap::from_cells((0..10).map(|x| (node(0, x).cell, terrain())).collect())
        .unwrap()
        .with_topology(
            cells
                .iter()
                .map(|&node| SurfaceCell {
                    node,
                    terrain: terrain(),
                })
                .collect(),
            links,
        )
        .unwrap()
}

fn search(
    map: &StaticMap,
    start: SurfaceNode,
    target: SurfaceNode,
    initial: Option<u8>,
    weight: impl FnMut(SurfaceNode, bool, &mut usize) -> Result<Option<(u64, u64)>, SearchFailure>,
    budget: &mut usize,
) -> Result<VecDeque<SurfacePathStep>, SearchFailure> {
    let mut result = VecDeque::new();
    SurfaceSearchWorkspace::default().find_surface_path(
        map,
        (start, target, initial),
        (
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            &engine_schema::PathfindingDef::default(),
        ),
        |_| true,
        weight,
        budget,
        &mut result,
    )?;
    Ok(result)
}

#[test]
fn directional_entry_keeps_alternative_arrivals_and_link_is_one_way() {
    let map = map(
        &[node(1, 1)],
        vec![SurfaceLink {
            from: node(0, 1),
            to: node(1, 1),
            entry_mask: 1 << 2,
        }],
    );
    let mut budget = 1000;
    let route = search(
        &map,
        node(0, 0),
        node(1, 1),
        None,
        |_, _, _| Ok(Some((0, 0))),
        &mut budget,
    )
    .unwrap();
    assert_eq!(
        route
            .into_iter()
            .map(|s| (s.node, s.via_link))
            .collect::<Vec<_>>(),
        [
            (node(0, 1), false),
            (node(0, 2), false),
            (node(0, 1), false),
            (node(1, 1), true)
        ]
    );
    assert_eq!(
        search(
            &map,
            node(1, 1),
            node(0, 0),
            None,
            |_, _, _| Ok(Some((0, 0))),
            &mut 1000
        ),
        Err(SearchFailure::NoPath)
    );
}

#[test]
fn unspecified_entry_only_matches_unrestricted_link() {
    let map = map(
        &[node(1, 1)],
        vec![SurfaceLink {
            from: node(0, 1),
            to: node(1, 1),
            entry_mask: 1,
        }],
    );
    let block_movement =
        |n: SurfaceNode, _: bool, _: &mut usize| Ok((n.cell.x == 1).then_some((0, 0)));
    assert_eq!(
        search(&map, node(0, 1), node(1, 1), None, block_movement, &mut 100),
        Err(SearchFailure::NoPath)
    );
    assert!(
        search(
            &map,
            node(0, 1),
            node(1, 1),
            Some(0),
            block_movement,
            &mut 100
        )
        .is_ok()
    );
}

#[test]
fn jump_shortcuts_and_costs_are_per_surface() {
    let map = map(
        &[node(1, 1), node(1, 2)],
        vec![
            SurfaceLink {
                from: node(0, 0),
                to: node(1, 1),
                entry_mask: u8::MAX,
            },
            SurfaceLink {
                from: node(1, 2),
                to: node(0, 9),
                entry_mask: u8::MAX,
            },
        ],
    );
    let route = search(
        &map,
        node(0, 0),
        node(0, 9),
        None,
        |n, _, _| Ok((n != node(0, 1)).then_some((0, 0))),
        &mut 1000,
    )
    .unwrap();
    assert_eq!(
        route.iter().map(|s| s.node).collect::<Vec<_>>(),
        [node(1, 1), node(1, 2), node(0, 9)]
    );
    assert!(route[0].via_link && !route[1].via_link && route[2].via_link);
}

#[test]
fn search_exhaustion_is_reported_and_clears_path() {
    let map = map(
        &[node(1, 1)],
        vec![SurfaceLink {
            from: node(0, 1),
            to: node(1, 1),
            entry_mask: u8::MAX,
        }],
    );
    assert_eq!(
        search(
            &map,
            node(0, 0),
            node(1, 1),
            None,
            |_, _, _| Ok(Some((0, 0))),
            &mut 0
        ),
        Err(SearchFailure::Budget)
    );
}

#[test]
fn disabled_link_endpoint_rejects_path() {
    let map = map(
        &[node(1, 1)],
        vec![SurfaceLink {
            from: node(0, 1),
            to: node(1, 1),
            entry_mask: u8::MAX,
        }],
    );
    let mut path = VecDeque::new();
    let result = SurfaceSearchWorkspace::default().find_surface_path(
        &map,
        (node(0, 0), node(1, 1), None),
        (
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            &engine_schema::PathfindingDef::default(),
        ),
        |n| n != node(1, 1),
        |_, _, _| Ok(Some((0, 0))),
        &mut 1000,
        &mut path,
    );
    assert_eq!(result, Err(SearchFailure::NoPath));
    assert!(path.is_empty());
}
