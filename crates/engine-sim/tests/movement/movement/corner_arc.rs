// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position, spawn};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Sim};
use std::sync::Arc;

fn run(arc: &str, target: (i32, i32), wall: Option<(i32, i32)>) -> Vec<engine_sim::Position> {
    let ini = format!(
        "[Pathfinding]\nPathSmoothing=Octile\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.125\nCornerArc={arc}\n[Entity:Tank]\nLocomotor=T\n"
    );
    let rules = compile_ini("turn.ini", &ini).unwrap().rules;
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        coord(x, y),
                        TerrainCell {
                            blocked: wall == Some((x, y)),
                            ..terrain
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(target.0, target.1),
        append: false,
    }])
    .unwrap();
    let mut path = vec![sim.position(entity).unwrap()];
    for _ in 0..200 {
        if sim.movement_status(entity).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
        path.push(sim.position(entity).unwrap());
    }
    assert_eq!(path.last(), Some(&position(target.0, target.1)), "{path:?}");
    path
}

fn has_curved_step(path: &[engine_sim::Position]) -> bool {
    path.windows(2).any(|pair| {
        let dx = (pair[1].x.to_bits() - pair[0].x.to_bits()).abs();
        let dy = (pair[1].y.to_bits() - pair[0].y.to_bits()).abs();
        dx > 4 && dy > 4 && (dx - dy).abs() > 4
    })
}

#[test]
fn cell_arc_moves_through_a_forty_five_degree_turn() {
    assert!(has_curved_step(&run("CellArc", (2, 1), None)));
}

#[test]
fn cell_arc_moves_through_a_ninety_degree_turn_next_to_a_wall() {
    assert!(has_curved_step(&run("CellArc", (2, 0), Some((1, 0)))));
}

#[test]
fn frame_can_spend_remaining_speed_after_entering_the_curve() {
    let make = || {
        let ini = "[Pathfinding]\nPathSmoothing=Octile\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\nCornerArc=CellArc\n[Entity:Tank]\nLocomotor=T\n";
        let rules = compile_ini("residual-turn.ini", ini).unwrap().rules;
        let mut sim = Sim::try_new_on_map(
            rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            super::map(),
        )
        .unwrap();
        sim.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 1),
            append: false,
        }])
        .unwrap();
        for _ in 0..4 {
            if sim.debug_movement(entity).unwrap().arc.is_some() {
                return sim.debug_movement(entity).unwrap().arc.unwrap();
            }
            sim.step(&[]).unwrap();
        }
        panic!("curve was not entered");
    };
    assert!(make().progress > 0);
}

#[test]
fn fast_cell_arc_uses_the_configured_turn_budget() {
    for rate in [31, 128] {
        let ini = "[Pathfinding]\nPathSmoothing=Octile\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\nCornerArc=CellArc\nTurnSpeed=0.5\n[Entity:Tank]\nLocomotor=T\n";
        let turn_speed = if rate == 31 { "0.12109375" } else { "0.5" };
        let ini = ini.replace("TurnSpeed=0.5", &format!("TurnSpeed={turn_speed}"));
        let mut peak = 0;
        let rules = compile_ini("fast-turn.ini", &ini).unwrap().rules;
        let terrain = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            coord(x, y),
                            TerrainCell {
                                blocked: (x, y) == (1, 0),
                                ..terrain
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        sim.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 0),
            append: false,
        }])
        .unwrap();
        let mut last = sim.facing(entity).unwrap();
        for _ in 0..50 {
            if sim.movement_status(entity).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
            let facing = sim.facing(entity).unwrap();
            let turn = (facing.wrapping_sub(last) as i16 as i32).unsigned_abs();
            peak = peak.max(turn);
            assert!(turn <= rate * 256, "{last} -> {facing}");
            last = facing;
        }
        assert_eq!(sim.position(entity), Some(position(2, 0)));
        assert_eq!(peak >= 8192, rate == 128);
    }
}

#[test]
fn tolerant_approach_and_curve_share_the_same_frame_turn_budget() {
    let ini = "[Pathfinding]\nPathSmoothing=Octile\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\nCornerArc=CellArc\nTurnSpeed=0.0625\nMoveWhileTurningAngle=90\n[Entity:Tank]\nLocomotor=T\n";
    let rules = compile_ini("turn-budget.ini", ini).unwrap().rules;
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        super::map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    let mut last = sim.facing(entity).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..80 {
        let facing = sim.facing(entity).unwrap();
        let turn = (facing.wrapping_sub(last) as i16 as i32).unsigned_abs();
        assert!(turn <= 4096, "{last} -> {facing}");
        last = facing;
        if sim.movement_status(entity).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(2, 1)));
}
