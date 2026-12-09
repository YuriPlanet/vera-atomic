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
