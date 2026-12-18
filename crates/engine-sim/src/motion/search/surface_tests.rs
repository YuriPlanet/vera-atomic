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
        ramp: 0,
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
        ((start, target, initial), false),
        (
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            &engine_schema::PathfindingDef::default(),
        ),
        (|_| true, weight),
        budget,
        &mut result,
    )?;
    Ok(result)
}

#[test]
fn teleport_grid_steps_forget_heading_but_links_preserve_authored_exit() {
    let map = map(
        &[node(1, 1), node(2, 2)],
        vec![
            SurfaceLink {
                from: node(0, 1),
                to: node(1, 1),
                entry_mask: 1,
                transit_ticks: 0,
            },
            SurfaceLink {
                from: node(1, 1),
                to: node(2, 2),
                entry_mask: 1,
                transit_ticks: 0,
            },
        ],
    );
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let config = engine_schema::PathfindingDef::default();
    let mut search = SurfaceSearchWorkspace::default();
    let mut path = VecDeque::new();
    let mut run = |start, target, heading| {
        search.find_surface_path(
            &map,
            ((start, target, heading), true),
            (&profile, &config),
            (|_| true, |_, _, _| Ok(Some((0, 0)))),
            &mut 10000,
            &mut path,
        )
    };
    assert_eq!(
        run(node(0, 0), node(1, 1), Some(0)),
        Err(SearchFailure::NoPath)
    );
    assert!(run(node(0, 1), node(2, 2), Some(0)).is_ok());
    assert_eq!(
        run(node(0, 1), node(1, 1), None),
        Err(SearchFailure::NoPath)
    );
}

#[test]
fn directional_entry_keeps_alternative_arrivals_and_link_is_one_way() {
    let map = map(
        &[node(1, 1)],
        vec![SurfaceLink {
            from: node(0, 1),
            to: node(1, 1),
            entry_mask: 1 << 2,
            transit_ticks: 0,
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
            transit_ticks: 0,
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
fn jump_links_and_costs_are_per_surface() {
    let map = map(
        &[node(1, 1), node(1, 2)],
        vec![
            SurfaceLink {
                from: node(0, 0),
                to: node(1, 1),
                entry_mask: u8::MAX,
                transit_ticks: 0,
            },
            SurfaceLink {
                from: node(1, 2),
                to: node(0, 9),
                entry_mask: u8::MAX,
                transit_ticks: 0,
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
            transit_ticks: 0,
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
            transit_ticks: 0,
        }],
    );
    let mut path = VecDeque::new();
    let result = SurfaceSearchWorkspace::default().find_surface_path(
        &map,
        ((node(0, 0), node(1, 1), None), false),
        (
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            &engine_schema::PathfindingDef::default(),
        ),
        (|n| n != node(1, 1), |_, _, _| Ok(Some((0, 0)))),
        &mut 1000,
        &mut path,
    );
    assert_eq!(result, Err(SearchFailure::NoPath));
    assert!(path.is_empty());
}

#[test]
fn disabled_surface_routes_over_the_other_bridge() {
    let mut blocked = terrain();
    blocked.blocked = true;
    let base = (0..16)
        .map(|x| (node(0, x).cell, if x == 8 { blocked } else { terrain() }))
        .collect();
    let surfaces = (1..=2)
        .flat_map(|surface| {
            (7..=12).map(move |x| SurfaceCell {
                node: node(surface, x),
                terrain: terrain(),
            })
        })
        .collect();
    let links = (1..=2)
        .flat_map(|surface| {
            [
                SurfaceLink {
                    from: node(0, 7),
                    to: node(surface, 7),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
                SurfaceLink {
                    from: node(surface, 12),
                    to: node(0, 12),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
            ]
        })
        .collect();
    let map = StaticMap::from_cells(base)
        .unwrap()
        .with_topology(surfaces, links)
        .unwrap();
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let config = engine_schema::PathfindingDef::default();
    let mut search = SurfaceSearchWorkspace::default();
    let mut route = VecDeque::new();
    search
        .find_surface_path(
            &map,
            ((node(0, 7), node(0, 12), None), false),
            (&profile, &config),
            (|_| true, |_, _, _| Ok(Some((0, 0)))),
            &mut 10_000,
            &mut route,
        )
        .unwrap();
    assert!(route.iter().any(|step| step.node.surface == SurfaceId(1)));
    search
        .find_surface_path(
            &map,
            ((node(0, 7), node(0, 12), None), false),
            (&profile, &config),
            (|node| node != node_at_break(), |_, _, _| Ok(Some((0, 0)))),
            &mut 10_000,
            &mut route,
        )
        .unwrap();
    assert!(route.iter().any(|step| step.node.surface == SurfaceId(2)));
    assert!(!route.iter().any(|step| step.node == node_at_break()));
}

fn node_at_break() -> SurfaceNode {
    node(1, 8)
}

#[test]
fn link_cost_tracks_distance_and_local_bridge_uses_geometric_lower_bound() {
    let terrain = terrain();
    let at = |x, y| SurfaceNode {
        surface: SurfaceId(0),
        cell: CellCoord { x, y },
    };
    let base = (0..32)
        .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, terrain)))
        .collect();
    let map = StaticMap::from_cells(base)
        .unwrap()
        .with_topology(
            Vec::new(),
            vec![SurfaceLink {
                from: at(0, 0),
                to: at(5, 5),
                entry_mask: u8::MAX,
                transit_ticks: 0,
            }],
        )
        .unwrap();
    let rules = engine_schema::compile_ini(
        "link-cost.ini",
        "[Pathfinding]\nOrthogonalStepCost=10\nDiagonalStepCost=10\n",
    )
    .unwrap()
    .rules;
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Loose,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut search = SurfaceSearchWorkspace::default();
    let mut path = VecDeque::new();
    let mut budget = 10_000;
    search
        .find_surface_path(
            &map,
            ((at(0, 0), at(9, 0), None), false),
            (&profile, &rules.pathfinding),
            (|_| true, |_, _, _| Ok(Some((0, 0)))),
            &mut budget,
            &mut path,
        )
        .unwrap();
    assert_eq!(path.len(), 9);
    assert!(path.iter().all(|step| !step.via_link));
    budget = 10_000;
    search
        .find_surface_path(
            &map,
            ((at(0, 0), at(31, 31), None), false),
            (&profile, &rules.pathfinding),
            (|_| true, |_, _, _| Ok(Some((0, 0)))),
            &mut budget,
            &mut path,
        )
        .unwrap();
    assert!(
        10_000 - budget < 100,
        "open-map search unexpectedly expanded too many nodes"
    );
}

#[test]
fn weighted_surfaces_have_independent_costs_and_reused_search_is_fresh() {
    let mut blocked = terrain();
    blocked.blocked = true;
    let base = (0..10)
        .map(|x| (node(0, x).cell, if x == 2 { blocked } else { terrain() }))
        .collect();
    let cells = (1..=2)
        .flat_map(|surface| {
            (1..=3).map(move |x| SurfaceCell {
                node: node(surface, x),
                terrain: terrain(),
            })
        })
        .collect();
    let links = (1..=2)
        .flat_map(|surface| {
            [
                SurfaceLink {
                    from: node(0, 1),
                    to: node(surface, 1),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
                SurfaceLink {
                    from: node(surface, 3),
                    to: node(0, 3),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
            ]
        })
        .collect();
    let map = StaticMap::from_cells(base)
        .unwrap()
        .with_topology(cells, links)
        .unwrap();
    let rules = engine_schema::compile_ini(
        "surface-weight.ini",
        "[Pathfinding]\nOrthogonalStepCost=10\nDiagonalStepCost=10\n",
    )
    .unwrap()
    .rules;
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut search = SurfaceSearchWorkspace::default();
    let mut path = VecDeque::new();
    for expensive in [SurfaceId(1), SurfaceId(2), SurfaceId(1)] {
        search
            .find_surface_path(
                &map,
                ((node(0, 0), node(0, 4), None), false),
                (&profile, &rules.pathfinding),
                (
                    |_| true,
                    |n: SurfaceNode, _, _| {
                        Ok(Some((
                            if n.cell.x == 2 && n.surface == expensive {
                                1000
                            } else {
                                0
                            },
                            0,
                        )))
                    },
                ),
                &mut 10_000,
                &mut path,
            )
            .unwrap();
        let chosen = if expensive == SurfaceId(1) {
            SurfaceId(2)
        } else {
            SurfaceId(1)
        };
        assert!(path.iter().any(|step| step.node
            == SurfaceNode {
                cell: CellCoord { x: 2, y: 0 },
                surface: chosen
            }));
        assert!(!path.iter().any(|step| step.node.surface == expensive));
    }
}

#[test]
fn rejected_and_disabled_links_consume_search_budget() {
    for directions_allowed in [false, true] {
        let mut source = terrain();
        source.edges = 0;
        let base = (0..10)
            .map(|x| (node(0, x).cell, if x == 0 { source } else { terrain() }))
            .collect();
        let links = (1..10)
            .map(|x| SurfaceLink {
                from: node(0, 0),
                to: node(0, x),
                entry_mask: if directions_allowed { u8::MAX } else { 1 },
                transit_ticks: 0,
            })
            .collect();
        let map = StaticMap::from_cells(base)
            .unwrap()
            .with_topology(
                vec![SurfaceCell {
                    node: node(1, 0),
                    terrain: terrain(),
                }],
                links,
            )
            .unwrap();
        let profile = SearchProfile {
            surfaces: 1,
            corner_mode: engine_schema::CornerMode::Strict,
            speed_by_land: &[1; 9],
            nav_clearance: 1,
        };
        let mut path = VecDeque::new();
        let mut search = SurfaceSearchWorkspace::default();
        let result = search.find_surface_path(
            &map,
            ((node(0, 0), node(1, 0), None), false),
            (&profile, &engine_schema::PathfindingDef::default()),
            (
                |n: SurfaceNode| !directions_allowed || n == node(0, 0) || n == node(1, 0),
                |_, _, _| Ok(Some((0, 0))),
            ),
            &mut 3,
            &mut path,
        );
        assert_eq!(result, Err(SearchFailure::Budget));
        assert_eq!(search.pops(), 1);
        assert_eq!(search.link_checks(), 2);
        assert!(path.is_empty());
        assert_eq!(
            search.find_surface_path(
                &map,
                ((node(0, 0), node(1, 0), Some(8)), false),
                (&profile, &engine_schema::PathfindingDef::default()),
                (|_| true, |_, _, _| Ok(Some((0, 0)))),
                &mut 3,
                &mut path
            ),
            Err(SearchFailure::NoPath)
        );
        assert_eq!((search.pops(), search.link_checks()), (0, 0));
    }
}
