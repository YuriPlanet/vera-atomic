// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{SurfaceCell, SurfaceLink, TerrainCell};

fn ground() -> TerrainCell {
    TerrainCell {
        ramp: 0,
        height: 0,
        land_type: 0,
        blocked: false,
        edges: 15,
    }
}

fn map(width: i32, height: i32) -> StaticMap {
    StaticMap::from_cells(
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (CellCoord { x, y }, ground())))
            .collect(),
    )
    .unwrap()
}

fn node(surface: u16, x: i32, y: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: CellCoord { x, y },
    }
}

fn profile() -> SearchProfile<'static> {
    SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    }
}

#[test]
fn high_threat_detours_through_real_neighbor_chunks() {
    let map = map(32, 24);
    let mut cache = SurfaceChunkCache::default();
    let route = cache
        .weighted_route(
            &map,
            (node(0, 1, 12), node(0, 30, 12)),
            &profile(),
            1000,
            |_| true,
            |node| {
                u64::from((8..24).contains(&node.cell.x) && (8..16).contains(&node.cell.y)) * 100
            },
            None,
            &mut 100_000,
            &mut 0,
        )
        .unwrap()
        .unwrap();
    let center_chunks = [5_usize, 6];
    assert!(
        route
            .components
            .iter()
            .all(|component| !center_chunks.contains(&component.chunk))
    );
    assert!(
        route
            .components
            .iter()
            .any(|component| component.chunk / 4 != 1)
    );
}

#[test]
fn detaching_a_real_neighbor_edge_retries_locally_without_persistent_change() {
    let map = map(32, 24);
    let mut cache = SurfaceChunkCache::default();
    let mut route = || {
        cache
            .weighted_route(
                &map,
                (node(0, 1, 12), node(0, 30, 12)),
                &profile(),
                1000,
                |_| true,
                |_| 0,
                None,
                &mut 100_000,
                &mut 0,
            )
            .unwrap()
            .unwrap()
    };
    let original = route();
    assert!(original.components.len() >= 3);
    let edge = (original.components[1], original.components[2]);
    let retried = cache
        .weighted_route(
            &map,
            (node(0, 1, 12), node(0, 30, 12)),
            &profile(),
            1000,
            |_| true,
            |_| 0,
            Some(edge),
            &mut 100_000,
            &mut 0,
        )
        .unwrap()
        .unwrap();
    assert!(
        retried
            .components
            .windows(2)
            .all(|pair| (pair[0], pair[1]) != edge)
    );
    let subsequent = cache
        .weighted_route(
            &map,
            (node(0, 1, 12), node(0, 30, 12)),
            &profile(),
            1000,
            |_| true,
            |_| 0,
            None,
            &mut 100_000,
            &mut 0,
        )
        .unwrap()
        .unwrap();
    assert_eq!(original.components, subsequent.components);
}

#[test]
fn insufficient_budget_is_unknown_and_cached_chunks_repair_locally() {
    let map = map(32, 24);
    let mut cache = SurfaceChunkCache::default();
    let result = cache.weighted_route(
        &map,
        (node(0, 1, 12), node(0, 30, 12)),
        &profile(),
        1000,
        |_| true,
        |_| 0,
        None,
        &mut 1,
        &mut 0,
    );
    assert!(matches!(result, Err(SearchFailure::Budget)));
    let mut first = 0;
    assert!(
        cache
            .weighted_route(
                &map,
                (node(0, 1, 12), node(0, 30, 12)),
                &profile(),
                1000,
                |_| true,
                |_| 0,
                None,
                &mut 100_000,
                &mut first
            )
            .unwrap()
            .is_some()
    );
    assert!(first > 0);
    let mut second = 0;
    assert!(
        cache
            .weighted_route(
                &map,
                (node(0, 1, 12), node(0, 30, 12)),
                &profile(),
                1000,
                |_| true,
                |_| 0,
                None,
                &mut 100_000,
                &mut second
            )
            .unwrap()
            .is_some()
    );
    assert_eq!(second, 0);
    cache.mark_dirty(node(0, 1, 12));
    let mut third = 0;
    assert!(
        cache
            .weighted_route(
                &map,
                (node(0, 1, 12), node(0, 30, 12)),
                &profile(),
                1000,
                |_| true,
                |_| 0,
                None,
                &mut 100_000,
                &mut third
            )
            .unwrap()
            .is_some()
    );
    assert_eq!(third, 1);
}

#[test]
fn saturated_threat_never_turns_an_available_route_into_no_path() {
    let map = map(24, 8);
    let mut cache = SurfaceChunkCache::default();
    let route = cache
        .weighted_route(
            &map,
            (node(0, 1, 1), node(0, 22, 1)),
            &profile(),
            u32::MAX,
            |_| true,
            |_| u64::MAX,
            None,
            &mut 100_000,
            &mut 0,
        )
        .unwrap();
    assert!(route.is_some());
}

#[test]
fn directed_link_is_surface_specific_and_never_invented_in_reverse() {
    let mut cells = Vec::new();
    for x in 0..24 {
        let mut terrain = ground();
        terrain.blocked = (8..16).contains(&x);
        cells.push((CellCoord { x, y: 0 }, terrain));
    }
    let map = StaticMap::from_cells(cells)
        .unwrap()
        .with_topology(
            (7..=16)
                .map(|x| SurfaceCell {
                    node: node(7, x, 0),
                    terrain: ground(),
                })
                .collect(),
            vec![
                SurfaceLink {
                    from: node(0, 7, 0),
                    to: node(7, 7, 0),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
                SurfaceLink {
                    from: node(7, 16, 0),
                    to: node(0, 16, 0),
                    entry_mask: u8::MAX,
                    transit_ticks: 0,
                },
            ],
        )
        .unwrap();
    let mut cache = SurfaceChunkCache::default();
    let forward = cache
        .weighted_route(
            &map,
            (node(0, 1, 0), node(0, 22, 0)),
            &profile(),
            1000,
            |_| true,
            |_| 0,
            None,
            &mut 100_000,
            &mut 0,
        )
        .unwrap()
        .unwrap();
    assert!(
        forward
            .components
            .iter()
            .any(|component| component.surface == SurfaceId(7))
    );
    let reverse = cache
        .weighted_route(
            &map,
            (node(0, 22, 0), node(0, 1, 0)),
            &profile(),
            1000,
            |_| true,
            |_| 0,
            None,
            &mut 100_000,
            &mut 0,
        )
        .unwrap();
    assert!(reverse.is_none());
}
