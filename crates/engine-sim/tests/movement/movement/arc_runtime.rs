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
         [Locomotor:T]\nMode=Ground\nSpeedPerTick=0.125\nTurnSpeed=0.0625\n\
         MoveWhileTurningAngle=0\nCornerArc={arc}\nCornerArcRadius=0.38\n[Entity:Tank]\nLocomotor=T\n"
    );
    let map = StaticMap::from_cells(
        (0..6)
            .flat_map(|y| {
                (0..7).map(move |x| {
                    (
                        coord(x, y),
                        TerrainCell {
                            ramp: 0,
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
fn redirected_cell_arc_finishes_before_replanning_for_a_new_destination() {
    for target in [coord(2, 0), coord(0, 1)] {
        let (mut sim, unit) = setup(None, "CellArc");
        move_to(&mut sim, unit, coord(4, 3));
        let previous_arc = loop {
            if let Some(arc) = sim.debug_movement(unit).unwrap().arc
                && arc.progress > (1_u64 << 30)
                && arc.progress < 3 * (1_u64 << 30)
            {
                break arc;
            }
            assert!(!sim.movement_status(unit).unwrap().ready);
            sim.step(&[]).unwrap();
        };
        assert_ne!(sim.position(unit).unwrap().cell_floor(), target);
        let previous_position = sim.position(unit).unwrap();
        move_to(&mut sim, unit, target);
        let redirected = sim
            .debug_movement(unit)
            .unwrap()
            .arc
            .expect("redirect must keep the active curve");
        assert_eq!(
            (redirected.start, redirected.control, redirected.end),
            (previous_arc.start, previous_arc.control, previous_arc.end)
        );
        assert!(redirected.progress > previous_arc.progress);
        assert_ne!(sim.position(unit), Some(previous_position));
        let mut previous_facing = sim.facing(unit).unwrap();
        for _ in 0..150 {
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            let active_arc = sim.debug_movement(unit).unwrap().arc.is_some();
            let previous = sim.position(unit).unwrap();
            sim.step(&[]).unwrap();
            if active_arc && sim.debug_movement(unit).unwrap().arc.is_some() {
                assert_ne!(sim.position(unit), Some(previous));
                let facing = sim.facing(unit).unwrap();
                assert!((facing.wrapping_sub(previous_facing) as i16).unsigned_abs() < 8192);
            }
            previous_facing = sim.facing(unit).unwrap();
        }
        assert_eq!(sim.position(unit), Some(position(target.x, target.y)));
        assert!(sim.movement_status(unit).unwrap().ready);
    }
}

#[test]
fn ini_search_chains_two_diagonal_corners_without_stopping() {
    let ini = "[Pathfinding]\nCornerMode=Loose\nCloseEnoughRadius=0\n\
               [Locomotor:Tank]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
               CornerArc=CellArc\nCornerArcRadius=0.38\nMoveWhileTurningAngle=0\n\
               [Entity:Tank]\nLocomotor=Tank\n";
    let compiled = compile_ini("arc-chain-scene.ini", ini).unwrap();
    let open = [(1, 4), (2, 4), (3, 4), (3, 3), (3, 2)];
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            coord(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: !open.contains(&(x, y)),
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Tank").unwrap(),
        house: HouseId(0),
        position: position(1, 4),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    move_to(&mut sim, id, coord(3, 2));
    let mut previous = sim.position(id).unwrap();
    let mut curves = Vec::new();
    let mut started = false;
    for _ in 0..80 {
        let state = sim.debug_movement(id).unwrap();
        if let Some(arc) = state.arc {
            let control = arc.control.cell_floor();
            if curves.last() != Some(&control) {
                curves.push(control);
            }
            started = true;
        }
        if sim.movement_status(id).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
        let current = sim.position(id).unwrap();
        if started && !sim.movement_status(id).unwrap().ready {
            assert_ne!(current, previous, "curve chain stalled");
        }
        previous = current;
    }
    assert_eq!(curves, [coord(2, 4), coord(3, 3)]);
    assert_eq!(sim.position(id), Some(position(3, 2)));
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
fn stop_retarget_and_despawn_release_the_old_curve_cells() {
    for interrupt in 0..3 {
        let (mut sim, unit) = setup(Some(STRICT_S), "CellArc");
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
    let ini = "[Pathfinding]\nTurnCost=16\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n\
CornerArc=CellArc\nTurnSpeed=0.0625\nCornerSpeedFactor=0.85\nAccelFraction=0.25\n\
BrakeFraction=0.25\nSlowdownDistance=1\n[Entity:Tank]\nLocomotor=T\n";
    let rules = compile_ini("parallel-drive.ini", ini).unwrap().rules;
    let terrain = TerrainCell {
        ramp: 0,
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

#[test]
fn cut_fraction_is_observed_only_after_retarget_and_does_not_snap_to_the_exit() {
    let (mut sim, id) = setup(None, "CellArc\nCornerArcCut=0.7");
    move_to(&mut sim, id, coord(4, 3));
    for _ in 0..100 {
        if let Some(arc) = sim.debug_movement(id).unwrap().arc {
            let target = coord(0, 1);
            move_to(&mut sim, id, target);
            for _ in 0..40 {
                let Some(now) = sim.debug_movement(id).unwrap().arc else {
                    break;
                };
                assert!(now.progress < 3_006_477_107);
                sim.step(&[]).unwrap();
            }
            assert!(sim.debug_movement(id).unwrap().arc.is_none());
            assert_ne!(sim.position(id).unwrap(), arc.end);
            for _ in 0..160 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.position(id), Some(position(target.x, target.y)));
            assert!(sim.movement_status(id).unwrap().ready);
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("no curve");
}
