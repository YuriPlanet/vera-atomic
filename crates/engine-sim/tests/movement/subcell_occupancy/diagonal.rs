// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{StaticMap, TerrainCell};
use engine_schema::{Symbols, compile_ini};
use engine_sim::{HouseSetup, Sim};

use super::common::{RULES, cell, center, order, spawn};

fn setup() -> (Sim, Symbols) {
    let ini = format!(
        "{}\n[Entity:CornerBlock]\nVitality.MaxHP=100\n",
        RULES.replace("[Pathfinding]", "[Pathfinding]\nCornerMode=Strict")
    );
    let compiled = compile_ini("subcell-diagonal.ini", &ini).unwrap();
    let map = StaticMap::from_cells(
        (-8..=8)
            .flat_map(|y| {
                (-8..=8).map(move |x| {
                    (
                        cell(x, y),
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
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ];
    let sim = Sim::try_start_on_map(
        compiled.rules,
        houses,
        Arc::new(map),
        &Default::default(),
        &[],
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn run_case(x: i32, y: i32, dx: i32, dy: i32, target_occupants: usize, blocked_side: bool) {
    let (mut sim, symbols) = setup();
    let source = cell(x, y);
    let goal = cell(x + dx, y + dy);
    for _ in 0..2 {
        spawn(&mut sim, &symbols, "Five", 0, source).unwrap();
    }
    let mover = spawn(&mut sim, &symbols, "Five", 0, source).unwrap();
    assert_eq!(sim.ground_subcell(mover).unwrap().1, 2);
    let p = sim.position(mover).unwrap();
    let origin = center(source);
    assert_eq!(
        (p.x.to_bits(), p.y.to_bits()),
        (
            origin.x.to_bits() + (1_i64 << 30),
            origin.y.to_bits() - (1_i64 << 30)
        )
    );
    let mut bystanders = Vec::new();
    for _ in 0..target_occupants {
        bystanders.push(spawn(&mut sim, &symbols, "Five", 0, goal).unwrap());
    }
    let side = cell(x + dx, y);
    let blocker = blocked_side.then(|| spawn(&mut sim, &symbols, "CornerBlock", 1, side).unwrap());
    order(&mut sim, &[mover], goal);
    let mut previous = sim.ground_subcell(mover).unwrap().0;
    for _ in 0..300 {
        let current = sim.ground_subcell(mover).unwrap().0;
        assert_eq!(
            current,
            sim.position(mover).unwrap().cell_floor(),
            "ground subcell and physical position diverged at ({x},{y}) + ({dx},{dy})"
        );
        if blocked_side {
            assert_ne!(
                sim.position(mover).unwrap().cell_floor(),
                side,
                "entered occupied side: ({x},{y}) + ({dx},{dy})"
            );
            assert!(
                !(previous == source && current == goal),
                "crossed a blocked corner"
            );
        }
        previous = current;
        if sim
            .movement_status(mover)
            .is_some_and(|status| status.arrivals > 0)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let (at, slot, _) = sim.ground_subcell(mover).unwrap();
    assert_eq!(at, goal, "({x},{y}) + ({dx},{dy}), blocked={blocked_side}");
    assert_eq!(slot, if target_occupants == 2 { 2 } else { 3 });
    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
    for id in bystanders {
        assert_eq!(sim.ground_subcell(id).unwrap().0, goal);
    }
    if let Some(id) = blocker {
        assert!(sim.is_alive(id));
        assert_eq!(sim.position(id).unwrap().cell_floor(), side);
    }
}

#[test]
fn fractional_offset_diagonals_reach_matching_and_changed_slots_in_all_directions() {
    for (x, y) in [(4, 4), (-3, -3)] {
        for (dx, dy) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            for occupants in [2, 3] {
                run_case(x, y, dx, dy, occupants, false);
            }
        }
    }
}

#[test]
fn fractional_offset_diagonals_do_not_cross_an_occupied_side_cell() {
    for (dx, dy) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        run_case(4, 4, dx, dy, 2, true);
    }
}
