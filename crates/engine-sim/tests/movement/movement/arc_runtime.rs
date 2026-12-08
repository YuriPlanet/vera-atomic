// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position, spawn};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const STRICT_S: &[(i32, i32)] = &[(0, 1), (1, 1), (2, 1), (2, 2), (3, 2), (4, 2)];

fn setup(open: Option<&[(i32, i32)]>, arc: &str) -> (Sim, EntityId) {
    let ini = format!(
        "[Pathfinding]\nCornerMode=Strict\nPathSmoothing=Octile\n\
         [Locomotor:T]\nMode=Ground\nSpeed=0.125\nTurnRate=4096\n\
         MoveWhileTurningAngle=0\nCornerArc={arc}\nCornerArcRadius=0.38\n[Entity:Tank]\nLocomotor=T\n"
    );
    let map = StaticMap::from_cells(
        (0..6)
            .flat_map(|y| {
                (0..7).map(move |x| {
                    (
                        coord(x, y),
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            edges: 15,
                            blocked: open.is_some_and(|cells| !cells.contains(&(x, y))),
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compile_ini("drive-test.ini", &ini).unwrap().rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(0, 1, 0)]).unwrap();
    let unit = sim.entities().next().unwrap();
    (sim, unit)
}

fn move_to(sim: &mut Sim, unit: EntityId, target: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target,
        append: false,
    }])
    .unwrap();
}

fn mixed_delta(a: Position, b: Position) -> bool {
    let x = a.x.to_bits().abs_diff(b.x.to_bits());
    let y = a.y.to_bits().abs_diff(b.y.to_bits());
    x.min(y) > 256 && x.abs_diff(y) > 256
}

#[test]
fn two_cell_driver_keeps_moving_and_steering_through_a_wall_side_s_bend() {
    s_bend("TwoCellArc");
}

#[test]
fn cell_arc_driver_keeps_moving_and_steering_through_a_wall_side_s_bend() {
    s_bend("CellArc");
}

fn s_bend(arc: &str) {
    let (mut sim, unit) = setup(Some(STRICT_S), arc);
    let mut previous = sim.position(unit).unwrap();
    let mut facing = sim.facing(unit).unwrap();
    let mut moving = false;
    let mut first_bend = false;
    let mut second_bend = false;
    move_to(&mut sim, unit, coord(4, 2));
    for _ in 0..128 {
        let next = sim.position(unit).unwrap();
        let next_facing = sim.facing(unit).unwrap();
        let cell = next.cell_floor();
        assert!(STRICT_S.contains(&(cell.x, cell.y)), "{next:?}");
        if moving {
            assert_ne!(next, previous, "stalled during the S bend at {cell:?}");
            assert!((next_facing.wrapping_sub(facing) as i16).unsigned_abs() < 8192);
        }
        moving |= next != previous;
        if mixed_delta(previous, next) {
            first_bend |= facing < next_facing;
            second_bend |= facing > next_facing;
        }
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        previous = next;
        facing = next_facing;
        sim.step(&[]).unwrap();
    }
    assert!(first_bend && second_bend);
    assert_eq!(sim.position(unit), Some(position(4, 2)));
}

#[test]
fn open_two_cell_turn_bends_before_the_short_curve_enters_its_control_cell() {
    let trace = |arc| {
        let (mut sim, unit) = setup(None, arc);
        let mut previous = sim.position(unit).unwrap();
        move_to(&mut sim, unit, coord(4, 3));
        for _ in 0..128 {
            let next = sim.position(unit).unwrap();
            if mixed_delta(previous, next) {
                return next;
            }
            previous = next;
            sim.step(&[]).unwrap();
        }
        panic!("no curved step");
    };
    let wide = trace("TwoCellArc");
    let narrow = trace("CellArc");
    assert!(
        wide.x < narrow.x && wide.y < narrow.y,
        "wide {wide:?}, narrow {narrow:?}"
    );
}

#[test]
fn stop_retarget_and_despawn_release_the_old_curve_cells() {
    for interrupt in 0..3 {
        let (mut sim, unit) = setup(Some(STRICT_S), "TwoCellArc");
        let mut previous = sim.position(unit).unwrap();
        move_to(&mut sim, unit, coord(4, 2));
        let at = loop {
            let next = sim.position(unit).unwrap();
            if mixed_delta(previous, next) {
                break next;
            }
            assert!(!sim.movement_status(unit).unwrap().ready);
            previous = next;
            sim.step(&[]).unwrap();
        };
        match interrupt {
            0 => {
                sim.step(&[Command::Stop {
                    house: HouseId(0),
                    entities: vec![unit],
                }])
                .unwrap();
                assert_eq!(sim.position(unit), Some(at));
            }
            1 => {
                move_to(&mut sim, unit, coord(0, 1));
                for _ in 0..128 {
                    if sim.movement_status(unit).unwrap().ready {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                assert_eq!(sim.position(unit), Some(position(0, 1)));
            }
            _ => {}
        }
        sim.step(&[Command::Despawn { entity: unit }]).unwrap();
        for &(x, y) in STRICT_S {
            sim.step(&[spawn(x, y, 0)]).unwrap();
        }
        assert_eq!(sim.entities().count(), STRICT_S.len());
    }
}

#[test]
fn curved_ground_orders_match_every_frame_with_one_four_and_eight_workers() {
    let ini = "[Pathfinding]\nTurnCost=16\n[Locomotor:T]\nMode=Ground\nSpeed=0.5\n\
CornerArc=TwoCellArc\nTurnRate=4096\nCornerSpeedFactor=0.85\nAcceleration=0.25\n\
Deceleration=0.25\nSlowdownDistance=1\n[Entity:Tank]\nLocomotor=T\n";
    let rules = compile_ini("parallel-drive.ini", ini).unwrap().rules;
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..50)
                .flat_map(|y| (0..20).map(move |x| (coord(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let trace = |workers| {
        let mut sim = Sim::try_new_on_map(
            rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::clone(&map),
        )
        .unwrap();
        assert!(sim.set_pathfinding_workers(workers));
        let spawns: Vec<_> = (0..8).map(|row| spawn(1, 1 + row * 6, 0)).collect();
        sim.step(&spawns).unwrap();
        let actors: Vec<_> = sim.entities().collect();
        let orders: Vec<_> = actors
            .iter()
            .enumerate()
            .map(|(row, &actor)| Command::Move {
                house: HouseId(0),
                entities: vec![actor],
                target: coord(18, 4 + row as i32 * 6),
                append: false,
            })
            .collect();
        sim.step(&orders).unwrap();
        assert_eq!(sim.movement_work().search_parallel_batches > 0, workers > 1);
        let mut frames = vec![sim.state_hash()];
        for _ in 0..119 {
            sim.step(&[]).unwrap();
            frames.push(sim.state_hash());
        }
        for (row, actor) in actors.into_iter().enumerate() {
            assert_eq!(sim.position(actor), Some(position(18, 4 + row as i32 * 6)));
        }
        frames
    };
    let serial = trace(1);
    assert_eq!(serial, trace(4));
    assert_eq!(serial, trace(8));
}
