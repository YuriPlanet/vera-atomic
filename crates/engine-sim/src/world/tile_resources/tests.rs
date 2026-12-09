// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

fn simulation(width: i32, height: i32) -> Sim {
    let map = StaticMap::from_cells(
        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let rules = compile_ini("resources.ini", "[TileResource:Ore]\nCapacity=10\nInterval=100\n[TileResource:Gem]\nCapacity=10\nInterval=100\n").unwrap().rules;
    Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap()
}

#[test]
fn deadline_slots_are_bounded_and_reused_at_full_quota() {
    let mut sim = simulation(257, 256);
    for n in 0..MAX_ACTIVE_TILE_RESOURCES {
        let cell = CellCoord {
            x: (n % 257) as i32,
            y: (n / 257) as i32,
        };
        assert!(sim.tile_resources.insert(cell, TileResourceId(0), 1, 100));
    }
    let empty = CellCoord { x: 1, y: 255 };
    assert!(!sim.tile_resources.insert(empty, TileResourceId(0), 1, 100));
    for _ in 0..50 {
        let victim = CellCoord { x: 0, y: 0 };
        sim.tile_resources
            .set_amount(victim, TileResourceId(0), 0, 0);
        assert!(sim.tile_resources.insert(empty, TileResourceId(0), 1, 100));
        sim.tile_resources
            .set_amount(empty, TileResourceId(0), 0, 0);
        assert!(sim.tile_resources.insert(victim, TileResourceId(0), 1, 100));
        assert_eq!(
            sim.tile_resources.deadlines.len(),
            MAX_ACTIVE_TILE_RESOURCES
        );
        assert_eq!(
            sim.tile_resources.next_slot as usize,
            MAX_ACTIVE_TILE_RESOURCES
        );
    }
}

#[test]
fn internal_slot_assignment_does_not_change_canonical_hash() {
    let mut first = simulation(2, 2);
    let mut second = simulation(2, 2);
    let cell = CellCoord { x: 0, y: 0 };
    let temporary = CellCoord { x: 1, y: 1 };
    assert!(first.tile_resources.insert(cell, TileResourceId(0), 2, 100));
    assert!(first.tile_resources.insert(cell, TileResourceId(1), 3, 100));
    assert!(
        second
            .tile_resources
            .insert(temporary, TileResourceId(0), 1, 100)
    );
    assert!(
        second
            .tile_resources
            .insert(cell, TileResourceId(1), 3, 100)
    );
    second
        .tile_resources
        .set_amount(temporary, TileResourceId(0), 0, 0);
    assert!(
        second
            .tile_resources
            .insert(cell, TileResourceId(0), 2, 100)
    );
    assert_eq!(first.state_hash(), second.state_hash());
    for _ in 0..102 {
        first.step(&[]).unwrap();
        second.step(&[]).unwrap();
        assert_eq!(first.state_hash(), second.state_hash());
    }
}
