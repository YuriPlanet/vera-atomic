// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn map(width: i32, height: i32) -> StaticMap {
    StaticMap::from_cells(
        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn structural_gate_changes_connectivity_and_contact_can_open_it() {
    let map = map(16, 8);
    let speeds = [1; 9];
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &speeds,
        nav_clearance: 1,
    };
    let mut cache = ChunkCache::default();
    let mut budget = 100_000;
    let component = cache
        .component(
            &map,
            ZoneRequest {
                start: cell(1, 1),
                requested: cell(14, 1),
                resume: None,
            },
            &profile,
            |p| p.x == 7,
            |_, _| Ok(true),
            &mut budget,
        )
        .unwrap();
    let ComponentResult::Disconnected(component) = component else {
        panic!("closed gate")
    };
    assert!(component.contains(cell(6, 1)));
    assert!(!component.contains(cell(8, 1)));
    assert_eq!(
        component.target(cell(1, 1), cell(14, 1), |_| false, &mut ZoneWork::default()),
        Ok(cell(6, 1))
    );

    let mut budget = 100_000;
    assert!(matches!(
        cache.component(
            &map,
            ZoneRequest {
                start: cell(1, 1),
                requested: cell(14, 1),
                resume: None
            },
            &profile,
            |p| p.x == 7,
            |p, _| Ok(p != cell(7, 1)),
            &mut budget,
        ),
        Ok(ComponentResult::Connected(_))
    ));

    cache.mark_dirty(cell(7, 1));
    let mut budget = 100_000;
    assert!(matches!(
        cache.component(
            &map,
            ZoneRequest {
                start: cell(1, 1),
                requested: cell(14, 1),
                resume: None
            },
            &profile,
            |p| p.x == 7 && p.y != 1,
            |_, _| Ok(true),
            &mut budget,
        ),
        Ok(ComponentResult::Connected(_))
    ));
}

#[test]
fn exhausted_stable_search_resumes_until_connectivity_is_known() {
    let map = map(64, 8);
    let speeds = [1; 9];
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &speeds,
        nav_clearance: 1,
    };
    let mut cache = ChunkCache::default();
    let owner = SlotHandle {
        slot: 1,
        generation: 0,
    };
    let mut completed = false;
    for frame in 0..32 {
        let mut budget = 512;
        match cache.component(
            &map,
            ZoneRequest {
                start: cell(1, 1),
                requested: cell(62, 1),
                resume: Some((0, owner, frame)),
            },
            &profile,
            |p| p.x == 55,
            |_, _| Ok(true),
            &mut budget,
        ) {
            Err(ZoneQueryError::Budget) => {}
            Ok(ComponentResult::Disconnected(component)) => {
                assert!(!component.contains(cell(62, 1)));
                completed = true;
                break;
            }
            _ => panic!("unexpected connectivity"),
        }
    }
    assert!(
        completed,
        "bounded stable query must progress across frames"
    );
}

#[test]
fn local_split_and_merge_match_cold_three_level_rebuilds() {
    use super::super::hierarchy::{Hierarchy, ZoneStats};
    use engine_map::{SurfaceId, SurfaceNode};
    let map = map(160, 1);
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let n = |x| SurfaceNode {
        cell: cell(x, 0),
        surface: SurfaceId(0),
    };
    let mut cache = Hierarchy::default();
    for sealed in [false, true, false, true, false] {
        cache.invalidate(n(128));
        let run = |c: &mut Hierarchy| {
            let mut stats = ZoneStats::default();
            let route = c.plan(
                &map,
                n(0),
                n(159),
                &profile,
                false,
                |v| !sealed || v != n(128),
                &mut 100000,
                &mut stats,
            );
            (route, stats)
        };
        let (warm, stats) = run(&mut cache);
        let (rebuilt, cold) = run(&mut Hierarchy::default());
        assert_eq!(warm, rebuilt);
        assert_eq!(warm.is_some(), !sealed);
        assert_eq!(stats.checks, cold.checks);
        eprintln!(
            "seal={sealed} local={:?} cold={:?}",
            stats.rebuilt, cold.rebuilt
        );
        if sealed {
            assert!(stats.rebuilt[0] < cold.rebuilt[0]);
        }
    }
    let wider = SearchProfile {
        nav_clearance: 2,
        ..profile
    };
    assert!(
        cache
            .plan(
                &map,
                n(0),
                n(159),
                &wider,
                false,
                |_| true,
                &mut 100000,
                &mut ZoneStats::default()
            )
            .is_none()
    );
}

#[test]
fn retained_outside_gate_isolated_across_alternating_profiles() {
    use super::super::hierarchy::{Hierarchy, ZoneStats};
    use engine_map::{SurfaceId, SurfaceNode};
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells_with_playability(
        (-80..80).map(|x| (cell(x, 0), terrain, x != 0)).collect(),
    )
    .unwrap();
    let n = |x| SurfaceNode {
        cell: cell(x, 0),
        surface: SurfaceId(0),
    };
    let profile = SearchProfile {
        surfaces: 1,
        corner_mode: engine_schema::CornerMode::Strict,
        speed_by_land: &[1; 9],
        nav_clearance: 1,
    };
    let mut cache = Hierarchy::default();
    for permitted in [true, false, true, false] {
        let mut stats = ZoneStats::default();
        let gates = cache.plan(
            &map,
            n(-80),
            n(79),
            &profile,
            permitted,
            |n| permitted || map.is_playable(n.cell) == Some(true),
            &mut 100000,
            &mut stats,
        );
        assert_eq!(gates.is_some(), permitted);
        assert!(stats.expanded.iter().all(|&n| n > 0));
        assert_eq!(stats.exhausted, 0);
    }
}
