// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure INI ground transitions and residual movement over terrain height changes.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}

fn terrain(heights: &[i16], open: &[(i32, i32)], width: i32, height: i32) -> StaticMap {
    StaticMap::from_cells(
        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: heights[(y * width + x) as usize],
                            blocked: !open.contains(&(x, y)),
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

fn setup(ini: &str, map: StaticMap, start: CellCoord) -> (Sim, EntityId) {
    let compiled = compile_ini("movement-slope.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(start.x, start.y),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    (sim, unit)
}

fn move_to(sim: &mut Sim, unit: EntityId, to: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: to,
        append: false,
    }])
    .unwrap();
}

#[test]
fn adjacent_uphill_downhill_and_flat_use_the_authored_factor() {
    for (start_height, end_height, factors, expected) in [
        (
            0,
            1,
            "UphillSpeedFactor=0.5\nDownhillSpeedFactor=1.2\n",
            1_i64 << 30,
        ),
        (
            1,
            0,
            "UphillSpeedFactor=0.5\nDownhillSpeedFactor=1.2\n",
            2_576_980_377,
        ),
        (
            0,
            0,
            "UphillSpeedFactor=0.5\nDownhillSpeedFactor=1.2\n",
            1_i64 << 31,
        ),
        (0, 1, "", 1_i64 << 31),
    ] {
        let ini = format!(
            "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n{factors}[Entity:Unit]\nLocomotor=T\n"
        );
        let map = terrain(&[start_height, end_height], &[(0, 0), (1, 0)], 2, 1);
        let (mut sim, unit) = setup(&ini, map, cell(0, 0));
        let start = sim.position(unit).unwrap();
        move_to(&mut sim, unit, cell(1, 0));
        let delta = sim.position(unit).unwrap().x.to_bits() - start.x.to_bits();
        assert!(
            delta.abs_diff(expected) <= 2,
            "{start_height}->{end_height}: {delta}"
        );
    }
}

#[test]
fn turning_back_reverses_the_slope_direction() {
    let ini = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nUphillSpeedFactor=0.5\nDownhillSpeedFactor=1.2\n[Entity:Unit]\nLocomotor=T\n";
    let (mut sim, unit) = setup(ini, terrain(&[0, 1], &[(0, 0), (1, 0)], 2, 1), cell(0, 0));
    move_to(&mut sim, unit, cell(1, 0));
    for _ in 0..20 {
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit), Some(position(1, 0)));
    let before = sim.position(unit).unwrap();
    move_to(&mut sim, unit, cell(0, 0));
    let delta = before.x.to_bits() - sim.position(unit).unwrap().x.to_bits();
    assert!(delta.abs_diff(2_576_980_377) <= 2, "return speed {delta}");
}

#[test]
fn configured_slope_factors_leave_flat_straight_paths_unchanged() {
    let open: Vec<_> = (0..4).flat_map(|y| (0..7).map(move |x| (x, y))).collect();
    let heights = [0; 28];
    let base = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Unit]\nLocomotor=T\n";
    let with_slope = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nUphillSpeedFactor=0.5\nDownhillSpeedFactor=1.2\n[Entity:Unit]\nLocomotor=T\n";
    let (mut baseline, first) = setup(base, terrain(&heights, &open, 7, 4), cell(0, 0));
    let (mut configured, second) = setup(with_slope, terrain(&heights, &open, 7, 4), cell(0, 0));
    move_to(&mut baseline, first, cell(6, 3));
    move_to(&mut configured, second, cell(6, 3));
    for _ in 0..40 {
        assert_eq!(baseline.position(first), configured.position(second));
        if baseline.movement_status(first).unwrap().ready {
            assert!(configured.movement_status(second).unwrap().ready);
            assert_eq!(baseline.position(first), Some(position(6, 3)));
            return;
        }
        baseline.step(&[]).unwrap();
        configured.step(&[]).unwrap();
    }
    panic!("flat direct movement did not complete");
}

#[test]
fn off_path_height_does_not_change_a_subcell_straight_path() {
    let ini = "[Pathfinding]\nPathSmoothing=DirectRay\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nUphillSpeedFactor=0.5\n[Entity:Unit]\nLocomotor=T\n";
    let open: Vec<_> = (0..7).flat_map(|y| (0..9).map(move |x| (x, y))).collect();
    let flat = [0; 63];
    let mut side_raised = flat;
    side_raised[3 * 9 + 5] = 1;
    let (mut baseline, first) = setup(ini, terrain(&flat, &open, 9, 7), cell(3, 3));
    let (mut raised, second) = setup(ini, terrain(&side_raised, &open, 9, 7), cell(3, 3));
    move_to(&mut baseline, first, cell(7, 5));
    move_to(&mut raised, second, cell(7, 5));
    let mut visited = Vec::new();
    for _ in 0..40 {
        let actual = baseline.position(first).unwrap();
        assert_eq!(Some(actual), raised.position(second));
        visited.push(actual.cell_floor());
        if baseline.movement_status(first).unwrap().ready {
            assert!(raised.movement_status(second).unwrap().ready);
            assert_eq!(actual, position(7, 5));
            assert!(visited.contains(&cell(4, 3)));
            assert!(visited.contains(&cell(4, 4)));
            assert!(!visited.contains(&cell(5, 3)));
            return;
        }
        baseline.step(&[]).unwrap();
        raised.step(&[]).unwrap();
    }
    panic!("off-axis movement did not complete");
}

#[test]
fn octile_finishes_a_downhill_passage_route_in_two_legs() {
    let ini = "[Pathfinding]\nPathSmoothing=Octile\nPassageRules=Rule(Driver,Gate,Enemy,Any,Prospective(60))\n\
[Tag:Driver]\n[Tag:Gate]\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.25\nDownhillSpeedFactor=1.2\n\
[Entity:Unit]\nLocomotor=T\nTags=Driver\n";
    let open: Vec<_> = (0..12).flat_map(|y| (0..22).map(move |x| (x, y))).collect();
    let heights: Vec<_> = (0..12).flat_map(|_| (0..22).map(|x| 22 - x)).collect();
    let (mut sim, unit) = setup(ini, terrain(&heights, &open, 22, 12), cell(2, 2));
    move_to(&mut sim, unit, cell(18, 8));
    let mut visited = vec![cell(2, 2)];
    for _ in 0..120 {
        let next = sim.position(unit).unwrap().cell_floor();
        if visited.last() != Some(&next) {
            visited.push(next);
        }
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit), Some(position(18, 8)));
    let mut directions: Vec<_> = visited
        .windows(2)
        .map(|pair| (pair[1].x - pair[0].x, pair[1].y - pair[0].y))
        .collect();
    directions.dedup();
    assert_eq!(directions, [(1, 1), (1, 0)], "visited {visited:?}");
}

#[test]
fn authored_ground_inertia_ramps_and_reaches_the_exact_center() {
    let ini = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nAccelFraction=0.25\n\
BrakeFraction=0.125\nSlowdownDistance=2\n[Entity:Unit]\nLocomotor=T\n";
    let open: Vec<_> = (0..10).map(|x| (x, 0)).collect();
    let goal = position(9, 0);
    let (mut sim, unit) = setup(ini, terrain(&[0; 10], &open, 10, 1), cell(0, 0));
    let mut previous = sim.position(unit).unwrap().x.to_bits();
    let mut startup = Vec::new();
    let mut braking = Vec::new();
    move_to(&mut sim, unit, cell(9, 0));
    for _ in 0..100 {
        let current = sim.position(unit).unwrap().x.to_bits();
        let delta = current - previous;
        assert!(delta > 0);
        if startup.len() < 4 {
            startup.push(delta);
        }
        let remaining = goal.x.to_bits() - previous;
        if remaining < 2_i64 << 32 && braking.len() < 6 {
            braking.push(delta);
        }
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        previous = current;
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        startup,
        [1_i64 << 29, 1_i64 << 30, 3_i64 << 29, 1_i64 << 31]
    );
    assert_eq!(braking.len(), 6);
    assert!(
        braking.windows(2).all(|pair| pair[1] < pair[0]),
        "{braking:?}"
    );
    assert_eq!(sim.position(unit), Some(goal));
    assert!(sim.movement_status(unit).unwrap().ready);
}

#[test]
fn turning_in_place_does_not_consume_slope_movement() {
    let ini = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.0625\nUphillSpeedFactor=0.5\n[Entity:Unit]\nLocomotor=T\n";
    let (mut sim, unit) = setup(ini, terrain(&[0, 1], &[(0, 0), (0, 1)], 1, 2), cell(0, 0));
    let initial = sim.position(unit).unwrap();
    move_to(&mut sim, unit, cell(0, 1));
    assert_eq!(sim.position(unit), Some(initial));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        let delta = sim.position(unit).unwrap().y.to_bits() - initial.y.to_bits();
        if delta != 0 {
            assert_eq!(delta, 1_i64 << 30);
            return;
        }
    }
    panic!("unit did not finish turning");
}

#[test]
fn remaining_frame_time_uses_the_next_segments_height() {
    // Turn over two frames so the residual really is spent while steering.
    let ini = "[Pathfinding]\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\nTurnSpeed=0.125\nMoveWhileTurningAngle=180\nCornerSpeedFactor=0.25\nDownhillSpeedFactor=0.5\n[Entity:Unit]\nLocomotor=T\n";
    let mut heights = vec![0; 20];
    heights[2 * 5 + 1] = 1;
    let open = [(1, 1), (1, 2), (2, 2), (3, 2)];
    let (mut sim, unit) = setup(ini, terrain(&heights, &open, 5, 4), cell(1, 1));
    move_to(&mut sim, unit, cell(3, 2));
    for _ in 0..20 {
        let pose = sim.position(unit).unwrap();
        if pose.x > position(1, 1).x {
            assert_eq!(pose.y, position(1, 2).y);
            assert_eq!(pose.x.to_bits() - position(1, 1).x.to_bits(), 1_i64 << 27);
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("unit did not advance past the corner");
}

#[test]
fn half_health_vehicle_modifier_multiplies_the_slope_speed() {
    for (damage, numerator) in [(49, 4_i64), (50, 3), (51, 3)] {
        let ini = format!(
            "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nDownhillSpeedFactor=1.2\n\
[Condition:Yellow]\nOp=Cond_ValueGTE(MaxHP(Self),Mul(HP(Self),2))\n\
[Status:Slow]\nModifiers=MoveSpeed(0.75)\nDisableValidator=Yellow\n\
[Entity:Unit]\nLocomotor=T\nVitality.MaxHP=100\nStatuses=Slow\nEvents=Injury\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,{damage})\n"
        );
        let map = terrain(&[1, 0], &[(0, 0), (1, 0)], 2, 1);
        let (mut sim, unit) = setup(&ini, map, cell(0, 0));
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(unit), Some((100 - damage, 100)));
        let start = sim.position(unit).unwrap();
        move_to(&mut sim, unit, cell(1, 0));
        let delta = sim.position(unit).unwrap().x.to_bits() - start.x.to_bits();
        let expected =
            (i128::from(1_i64 << 31) * i128::from(numerator) / 4 * 5_153_960_755_i128) >> 32;
        assert!(
            i128::from(delta).abs_diff(expected) <= 2,
            "HP {}: {delta}",
            100 - damage
        );
    }
}

#[test]
fn brake_floor_is_a_fraction_of_the_authored_ground_speed() {
    for (floor, bits) in [
        ("0.125", 1_i64 << 28),
        ("0.5", 1_i64 << 30),
        ("1", 1_i64 << 31),
    ] {
        let ini = format!(
            "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nSlowdownDistance=3\nBrakeFloor={floor}\n[Entity:Unit]\nLocomotor=T\n"
        );
        let (mut sim, id) = setup(&ini, terrain(&[0, 0], &[(0, 0), (1, 0)], 2, 1), cell(0, 0));
        let x = sim.position(id).unwrap().x.to_bits();
        move_to(&mut sim, id, cell(1, 0));
        assert_eq!(sim.position(id).unwrap().x.to_bits() - x, bits);
    }
}
