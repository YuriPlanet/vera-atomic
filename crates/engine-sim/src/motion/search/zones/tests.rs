// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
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

#[test]
fn beach_permission_separates_static_and_chunked_components_in_both_orders() {
    use engine_schema::{LandType, SurfaceMask, compile_ini};

    // The only difference is the contact bit. The speed masks are identical.
    let rules = compile_ini(
        "shore-zones.ini",
        "\
[Locomotor:Dry]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
[Locomotor:Cross]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Beach|Water\n",
    )
    .unwrap()
    .rules;
    // Keep the beach inside the middle chunk. Crossing the chunk boundaries
    // alone cannot distinguish the movers. The local labels must differ too.
    let width = 19;
    let map = StaticMap::from_cells(
        (0..width)
            .map(|x| {
                let land = if x == 10 {
                    LandType::Beach
                } else {
                    LandType::Clear
                };
                (cell(x, 0), terrain(land as u8))
            })
            .collect(),
    )
    .unwrap();
    let start = cell(0, 0);
    let requested = cell(width - 1, 0);
    for first in [true, false] {
        let mut cache = ZoneCache::default();
        for (i, crossing) in [first, !first, first, !first].into_iter().enumerate() {
            let mover = rules
                .locomotors
                .iter()
                .find(|l| l.surfaces.contains(SurfaceMask::BEACH) == crossing)
                .unwrap();
            let profile = SearchProfile {
                surfaces: mover.surfaces.0,
                corner_mode: rules.pathfinding.corner_mode,
                speed_by_land: &mover.speed_by_land,
                nav_clearance: mover.nav_clearance,
            };
            let mut work = ZoneWork::default();
            let cold = if i < 2 { width as usize } else { 0 };
            let mut remaining = cold;
            assert_eq!(
                cache.same_component(
                    &map,
                    (start, requested),
                    &profile,
                    &mut work,
                    &mut remaining
                ),
                Ok(crossing)
            );
            assert_eq!((work.built_cells, remaining), (cold, 0));

            let mut budget = 10_000;
            let result = cache
                .structural_component(
                    &map,
                    ZoneRequest {
                        start,
                        requested,
                        resume: None,
                    },
                    &profile,
                    |_| false,
                    |_, _| Ok(false),
                    &mut budget,
                )
                .unwrap();
            match result {
                ComponentResult::Connected(_) => assert!(crossing),
                ComponentResult::Disconnected(component) => {
                    assert!(!crossing);
                    assert!(component.contains(cell(9, 0)));
                    assert!(!component.contains(cell(10, 0)));
                    assert!(!component.contains(requested));
                }
            }
        }
    }
}

#[test]
fn profiles_distinguish_materials_and_projection_skips_occupied_cells() {
    let map = StaticMap::from_cells(vec![
        (cell(-2, 0), terrain(0)),
        (cell(-1, 0), terrain(0)),
        (cell(0, 0), terrain(2)),
        (cell(1, 0), terrain(0)),
    ])
    .unwrap();
    let mut speeds = [1; 9];
    speeds[2] = 0;
    let mut cache = ZoneCache::default();
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(-2, 0),
            cell(1, 0),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |point| point == cell(-1, 0),
            &mut work
        ),
        Ok(cell(-2, 0))
    );
    assert_eq!(work.rejected, 1);
    assert_eq!(work.built_cells, 4);
    speeds[2] = 1;
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(-2, 0),
            cell(1, 0),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(1, 0))
    );
    assert_eq!(work.rejected, 0);
    assert_eq!(work.built_cells, 4);
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(-2, 0),
            cell(1, 0),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(1, 0))
    );
    assert_eq!(work.built_cells, 0);
}

#[test]
fn extreme_out_of_bounds_target_projects_to_nearest_negative_cell() {
    let map = StaticMap::from_cells(
        (-2..=-1)
            .flat_map(|y| (-2..=-1).map(move |x| (cell(x, y), terrain(0))))
            .collect(),
    )
    .unwrap();
    let mut cache = ZoneCache::default();
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(-2, -1),
            cell(i32::MAX, i32::MIN),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(-1, -2))
    );
    assert_eq!(work.projection_checks, 1);
}

#[test]
fn cache_eviction_rebuilds_exactly_the_same_labels() {
    let map =
        StaticMap::from_cells(vec![(cell(0, 0), terrain(0)), (cell(1, 0), terrain(0))]).unwrap();
    let mut cache = ZoneCache::default();
    for signature in 0..=CACHE_CAPACITY {
        let mut speeds = [0; 9];
        speeds[0] = 1;
        for (bit, speed) in speeds.iter_mut().skip(1).enumerate() {
            *speed = if signature & (1 << bit) != 0 { 1 } else { 0 };
        }
        let mut work = ZoneWork::default();
        assert_eq!(
            cache.target(
                &map,
                cell(0, 0),
                cell(1, 0),
                &SearchProfile {
                    surfaces: 1,
                    corner_mode: engine_schema::CornerMode::Strict,
                    speed_by_land: &speeds,
                    nav_clearance: 1,
                },
                |_| false,
                &mut work
            ),
            Ok(cell(1, 0))
        );
    }
    assert_eq!(cache.entries.len(), CACHE_CAPACITY);
    let mut speeds = [0; 9];
    speeds[0] = 1;
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(0, 0),
            cell(1, 0),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(1, 0))
    );
    assert_eq!(work.built_cells, 2);
}

#[test]
fn diagonal_needs_both_speed_allowed_sides_and_crossing_edges() {
    let mut closed = terrain(0);
    closed.edges &= !1;
    let map = StaticMap::from_cells(vec![
        (cell(0, 0), closed),
        (cell(1, 0), terrain(2)),
        (cell(0, 1), terrain(0)),
        (cell(1, 1), terrain(0)),
    ])
    .unwrap();
    let mut speeds = [1; 9];
    speeds[2] = 0;
    let mut work = ZoneWork::default();
    let mut cache = ZoneCache::default();
    assert_eq!(
        cache.target(
            &map,
            cell(0, 0),
            cell(1, 1),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(1, 1))
    );
    // The cardinal route through (0,1) remains available.
    assert_eq!(work.rejected, 0);
    let map = StaticMap::from_cells(vec![
        (cell(0, 0), terrain(0)),
        (cell(1, 0), terrain(2)),
        (cell(0, 1), terrain(2)),
        (cell(1, 1), terrain(0)),
    ])
    .unwrap();
    let mut cache = ZoneCache::default();
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(0, 0),
            cell(1, 1),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &speeds,
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Ok(cell(0, 0))
    );
    assert_eq!(work.rejected, 1);
}

#[test]
fn bounded_projection_reports_budget_without_searching_original_target() {
    let cells = (0..512)
        .flat_map(|y| {
            (0..512).map(move |x| {
                let mut t = terrain(0);
                if x == 0 && y == 0 {
                    t.edges = 0;
                }
                (cell(x, y), t)
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut cache = ZoneCache::default();
    let mut work = ZoneWork::default();
    assert_eq!(
        cache.target(
            &map,
            cell(0, 0),
            cell(511, 511),
            &SearchProfile {
                surfaces: 1,
                corner_mode: engine_schema::CornerMode::Strict,
                speed_by_land: &[1; 9],
                nav_clearance: 1,
            },
            |_| false,
            &mut work
        ),
        Err(SearchFailure::Budget)
    );
    assert_eq!(work.rejected, 1);
    assert_eq!(work.projection_checks, PROJECTION_LIMIT);
}
