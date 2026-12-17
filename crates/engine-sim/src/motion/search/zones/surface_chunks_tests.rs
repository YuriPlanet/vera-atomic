// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{SurfaceCell, SurfaceLink, TerrainCell};
use std::cell::Cell;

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
fn map(links: Vec<SurfaceLink>) -> StaticMap {
    StaticMap::from_cells((0..32).map(|x| (node(0, x).cell, terrain())).collect())
        .unwrap()
        .with_topology(
            (0..32)
                .map(|x| SurfaceCell {
                    node: node(1, x),
                    terrain: terrain(),
                })
                .collect(),
            links,
        )
        .unwrap()
}

#[test]
fn changes_repair_one_layer_chunk_and_restore_connectivity() {
    let map = map(Vec::new());
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = SurfaceChunkCache::default();
    let enabled = Cell::new(true);
    let mut built = 0;
    let query = |cache: &mut SurfaceChunkCache, built: &mut usize| {
        cache.reachable(
            &map,
            (node(1, 8), node(1, 15)),
            &profile,
            |n| n != node(1, 11) || enabled.get(),
            &mut 10_000,
            built,
        )
    };
    assert_eq!(query(&mut cache, &mut built), Ok(true));
    assert_eq!(built, 2);
    enabled.set(false);
    cache.mark_dirty(node(1, 11));
    built = 0;
    assert_eq!(query(&mut cache, &mut built), Ok(false));
    assert_eq!(built, 1);
    enabled.set(true);
    cache.mark_dirty(node(1, 11));
    built = 0;
    assert_eq!(query(&mut cache, &mut built), Ok(true));
    assert_eq!(built, 1);
}

#[test]
fn directed_links_are_conservative_and_budget_exhaustion_is_unknown() {
    let map = map(vec![SurfaceLink {
        from: node(0, 0),
        to: node(1, 31),
        entry_mask: 1,
        transit_ticks: 0,
    }]);
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = SurfaceChunkCache::default();
    assert_eq!(
        cache.reachable(
            &map,
            (node(0, 0), node(1, 31)),
            &profile,
            |_| true,
            &mut 10_000,
            &mut 0
        ),
        Ok(true)
    );
    assert_eq!(
        cache.reachable(
            &map,
            (node(1, 31), node(0, 0)),
            &profile,
            |_| true,
            &mut 10_000,
            &mut 0
        ),
        Ok(false)
    );
    assert_eq!(
        cache.reachable(
            &map,
            (node(0, 0), node(1, 31)),
            &profile,
            |_| true,
            &mut 0,
            &mut 0
        ),
        Err(SearchFailure::Budget)
    );
}

#[test]
fn boundary_break_and_repair_rebuild_only_the_changed_chunk() {
    let map = map(Vec::new());
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = SurfaceChunkCache::default();
    let active = Cell::new(true);
    let query = |cache: &mut SurfaceChunkCache, built: &mut usize| {
        cache.reachable(
            &map,
            (node(1, 10), node(1, 6)),
            &profile,
            |n| (6..=10).contains(&n.cell.x) && (n != node(1, 8) || active.get()),
            &mut 10_000,
            built,
        )
    };
    let mut built = 0;
    assert_eq!(query(&mut cache, &mut built), Ok(true));
    assert_eq!(built, 2);
    active.set(false);
    cache.mark_dirty(node(1, 8));
    built = 0;
    assert_eq!(query(&mut cache, &mut built), Ok(false));
    assert_eq!(built, 1);
    active.set(true);
    cache.mark_dirty(node(1, 8));
    built = 0;
    assert_eq!(query(&mut cache, &mut built), Ok(true));
    assert_eq!(built, 1);
}

#[test]
fn loose_corner_can_connect_diagonal_surface_cells() {
    let a = SurfaceNode {
        surface: SurfaceId(1),
        cell: CellCoord { x: 0, y: 0 },
    };
    let b = SurfaceNode {
        surface: SurfaceId(1),
        cell: CellCoord { x: 1, y: 1 },
    };
    let map = StaticMap::from_cells(
        (0..2)
            .flat_map(|y| (0..2).map(move |x| (CellCoord { x, y }, terrain())))
            .collect(),
    )
    .unwrap()
    .with_topology(
        vec![
            SurfaceCell {
                node: a,
                terrain: terrain(),
            },
            SurfaceCell {
                node: b,
                terrain: terrain(),
            },
        ],
        Vec::new(),
    )
    .unwrap();
    let mut profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Loose,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = SurfaceChunkCache::default();
    assert_eq!(
        cache.reachable(&map, (a, b), &profile, |_| true, &mut 10_000, &mut 0),
        Ok(true)
    );
    profile.corner_mode = engine_schema::CornerMode::Strict;
    assert_eq!(
        cache.reachable(&map, (a, b), &profile, |_| true, &mut 10_000, &mut 0),
        Ok(false)
    );
}

#[test]
fn coarse_refinement_honors_link_direction_and_resets_after_tiny_budget() {
    use super::super::hierarchy::{Hierarchy, ZoneStats};
    let ground = node(0, 0);
    let deck = node(1, 31);
    let map = map(vec![SurfaceLink {
        from: ground,
        to: deck,
        entry_mask: 255,
        transit_ticks: 0,
    }]);
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = Hierarchy::default();
    let mut stats = ZoneStats::default();
    assert!(
        cache
            .plan(
                &map,
                ground,
                deck,
                &profile,
                false,
                |_| true,
                &mut 1,
                &mut stats
            )
            .is_none()
    );
    assert_eq!(stats.exhausted, 1);
    let route = cache
        .plan(
            &map,
            ground,
            deck,
            &profile,
            false,
            |_| true,
            &mut 100000,
            &mut stats,
        )
        .unwrap();
    assert_eq!(route.len(), 1);
    assert_eq!(route[0].to, deck);
    assert!(
        cache
            .plan(
                &map,
                deck,
                ground,
                &profile,
                false,
                |_| true,
                &mut 100000,
                &mut stats
            )
            .is_none()
    );
    assert_eq!(stats.uncertain, 1);
}
