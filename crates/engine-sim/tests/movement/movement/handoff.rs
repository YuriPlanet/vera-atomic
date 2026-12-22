// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Sim};
use std::sync::Arc;

#[test]
fn five_vehicles_follow_in_the_same_frame_a_cell_is_released() {
    let ini = "[Pathfinding]\nPathSmoothing=Octile\nCloseEnoughRadius=0\nPathDelay=1\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.25\nTurnSpeed=0.5\n[Entity:Tank]\nLocomotor=Drive\n";
    let compiled = compile_ini("convoy.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..20).map(|x| (coord(x, 1), terrain)).collect()).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let template = compiled.symbols.template("Tank").unwrap();
    let spawns: Vec<_> = (0..5)
        .rev()
        .map(|x| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, 1),
        })
        .collect();
    sim.step(&spawns).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let orders: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(index, &id)| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: coord(16 - index as i32, 1),
            append: false,
        })
        .collect();
    sim.step(&orders).unwrap();
    let mut following = false;
    let mut completed = None;
    for frame in 0..250 {
        let before_positions: Vec<_> = ids.iter().map(|&id| sim.position(id).unwrap()).collect();
        let before: Vec<_> = ids
            .iter()
            .map(|&id| sim.position(id).unwrap().cell_floor())
            .collect();
        let before_reserved: Vec<_> = ids
            .iter()
            .map(|&id| {
                sim.debug_movement(id)
                    .unwrap()
                    .reserved
                    .map(|lease| lease.cell)
            })
            .collect();
        sim.step(&[]).unwrap();
        let after: Vec<_> = ids
            .iter()
            .map(|&id| sim.position(id).unwrap().cell_floor())
            .collect();
        for i in 0..ids.len() {
            for j in 0..i {
                assert_ne!(after[i], after[j], "frame={frame}");
            }
            if i > 0
                && before[i - 1] != after[i - 1]
                && before_reserved[i - 1] == Some(after[i - 1])
                && sim.position(ids[i]).unwrap() != before_positions[i]
                && sim
                    .debug_movement(ids[i])
                    .unwrap()
                    .reserved
                    .is_some_and(|lease| lease.cell == before[i - 1])
            {
                following = true;
            }
        }
        if ids.iter().all(|&id| sim.movement_status(id).unwrap().ready) {
            completed = Some(frame + 1);
            break;
        }
    }
    for (index, &id) in ids.iter().enumerate() {
        assert_eq!(sim.position(id), Some(position(16 - index as i32, 1)));
    }
    assert!(
        following,
        "a following unit should enter the newly released cell in the same frame"
    );
    // Idealized old dual-lease baseline: 4 frames/cell for 12 cells, and
    // each adjacent follower starts no earlier than the frame its predecessor
    // reaches the next center (3 additional frames, with same-frame reuse).
    let dual_lease_lower_bound = 12 * 4 + (ids.len() - 1) * (4 - 1);
    let total_frames = completed.expect("convoy must arrive") + 1; // Includes the order frame.
    assert!(
        total_frames + 4 <= dual_lease_lower_bound,
        "new {total_frames}, ideal dual-lease bound {dual_lease_lower_bound}"
    );
}

#[test]
fn turning_decays_the_previous_ini_speed_once_per_frame() {
    for deceleration in ["0.125", "0"] {
        let ini = format!(
            "[Pathfinding]\nPathSmoothing=Octile\nCloseEnoughRadius=0\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.125\nTurnSpeed=0.0625\nAccelFraction=0.25\nBrakeFraction={deceleration}\n\
[Entity:Tank]\nLocomotor=Drive\n"
        );
        let compiled = compile_ini("turn-decay.ini", &ini).unwrap();
        let terrain = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .flat_map(|y| (0..20).map(move |x| (coord(x, y), terrain)))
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
            position: position(1, 1),
        }])
        .unwrap();
        let id = sim.entities().next().unwrap();
        let order = |target| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target,
            append: false,
        };
        sim.step(&[order(coord(18, 1))]).unwrap();
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.debug_movement(id).unwrap().ground_speed_fraction,
            Some(1_i64 << 32)
        );
        sim.step(&[order(coord(2, 6))]).unwrap();
        let mut saw_turn = false;
        for _ in 0..80 {
            let before = sim.position(id).unwrap();
            let facing = sim.facing(id).unwrap();
            let speed = sim
                .debug_movement(id)
                .unwrap()
                .ground_speed_fraction
                .unwrap();
            sim.step(&[]).unwrap();
            if sim.position(id) == Some(before) && sim.facing(id) != Some(facing) && speed > 0 {
                let after = sim
                    .debug_movement(id)
                    .unwrap()
                    .ground_speed_fraction
                    .unwrap();
                let decel = if deceleration == "0" { 0 } else { 1_i64 << 29 };
                assert_eq!(after, speed.saturating_sub(decel));
                saw_turn = true;
                break;
            }
        }
        assert!(saw_turn, "deceleration={deceleration}");
    }
}

#[test]
fn a_new_blocker_decays_speed_without_a_prior_acceleration_step() {
    let ini = "[Pathfinding]\nPathSmoothing=Octile\nPathDelay=1\nCloseEnoughRadius=0\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.125\nAccelFraction=0.25\nBrakeFraction=0.125\n\
[Entity:Tank]\nLocomotor=Drive\n[Entity:Wall]\n";
    let compiled = compile_ini("block-decay.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..20).map(|x| (coord(x, 1), terrain)).collect()).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let tank = compiled.symbols.template("Tank").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    sim.step(&[Command::Spawn {
        template: tank,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: coord(18, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.debug_movement(id).unwrap().ground_speed_fraction,
        Some(1_i64 << 32)
    );
    sim.step(&[Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(5, 1),
    }])
    .unwrap();
    let mut saw_block = false;
    for _ in 0..80 {
        let before = sim.position(id).unwrap();
        let speed = sim
            .debug_movement(id)
            .unwrap()
            .ground_speed_fraction
            .unwrap();
        sim.step(&[]).unwrap();
        let after = sim
            .debug_movement(id)
            .unwrap()
            .ground_speed_fraction
            .unwrap();
        if sim.position(id) == Some(before) && speed > after && after > 0 {
            assert_eq!(after, speed.saturating_sub(1_i64 << 29));
            saw_block = true;
            break;
        }
    }
    assert!(
        saw_block,
        "the temporary blocker must cause a measurable speed decay"
    );
}
