// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Two immobile allied gates and one distant unblocked passage.
use super::*;

#[test]
fn two_stationary_allies_force_a_distant_gate_without_harming_them() {
    let compiled = compile_ini("zone-three-gates.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let mut scene = InitialScene::default();
    scene.spawns.push(spawn("ZoneRunner", 3, 8));
    scene.spawns.push(spawn("ZoneIdleAlly", 32, 8));
    scene.spawns.push(spawn("ZoneIdleAlly", 32, 12));
    for y in 0..96 {
        if ![8, 12, 80].contains(&y) {
            scene.spawns.push(spawn("Wall", 32, y));
        }
    }
    let map = StaticMap::from_cells(
        (0..96)
            .flat_map(|y| (0..64).map(move |x| (cell(x, y), terrain(0, false))))
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = ids[0];
    let allies = [(ids[1], cell(32, 8)), (ids[2], cell(32, 12))];
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(60, 8),
        append: false,
    }])
    .unwrap();
    let mut fallbacks = sim.movement_work().corridor_fallbacks;
    let mut crossed_far_gate = false;
    for _ in 0..3000 {
        for &(ally, origin) in &allies {
            assert_eq!(sim.position(ally).map(|p| p.cell_floor()), Some(origin));
            assert_eq!(sim.health(ally), Some((125, 125)));
            assert_eq!(sim.owner(ally), Some(HouseId(0)));
        }
        let current = sim.position(mover).unwrap().cell_floor();
        crossed_far_gate |= current == cell(32, 80);
        if current == cell(60, 8) {
            break;
        }
        sim.step(&[]).unwrap();
        fallbacks += sim.movement_work().corridor_fallbacks;
    }
    assert!(fallbacks > 0, "the constrained search never fell back");
    assert!(crossed_far_gate, "the only unblocked gate was not crossed");
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(60, 8));
}

#[test]
fn terrain_restricted_ally_forces_replan_then_the_other_gate() {
    let compiled = compile_ini("zone-road-gate.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let ally_type = compiled.symbols.template("ZoneRoadAlly").unwrap();
    let ally_profile = compiled.rules.templates()[ally_type.0 as usize]
        .locomotor
        .unwrap();
    let loco = &compiled.rules.locomotors[ally_profile.0 as usize];
    assert!(
        loco.speed.unwrap() > 0,
        "the ally must have positive base speed"
    );
    assert_eq!(
        loco.speed_by_land[engine_schema::LandType::Clear as usize],
        0
    );
    assert!(loco.speed_by_land[engine_schema::LandType::Road as usize] > 0);
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let mut scene = InitialScene::default();
    scene.spawns.push(spawn("ZoneRunner", 1, 8));
    scene.spawns.push(spawn("ZoneRoadAlly", 40, 8));
    for y in 0..48 {
        if y != 8 && y != 32 {
            scene.spawns.push(spawn("Wall", 40, y));
        }
    }
    let map = StaticMap::from_cells(
        (0..48)
            .flat_map(|y| {
                (0..96).map(move |x| {
                    let land = if (x, y) == (40, 8) { 1 } else { 0 };
                    (cell(x, y), terrain(land, false))
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (mover, ally) = (ids[0], ids[1]);
    let ally_position = sim.position(ally).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(90, 8),
        append: false,
    }])
    .unwrap();
    let mut escalation = None;
    let mut crossing = None;
    for frame in 1..=3000 {
        let work = sim.movement_work();
        if work.searches_by_urgency[1] > 0 || work.searches_by_urgency[2] > 0 {
            escalation.get_or_insert(frame);
            assert_eq!(
                work.corridor_searches, 0,
                "an escalated search stayed inside the coarse corridor"
            );
        }
        assert_eq!(sim.position(ally), Some(ally_position));
        assert_eq!(sim.health(ally), Some((125, 125)));
        assert_eq!(sim.owner(ally), Some(HouseId(0)));
        let current = sim.position(mover).unwrap().cell_floor();
        if current == cell(40, 32) {
            crossing.get_or_insert(frame);
        }
        if crossing.is_none() {
            assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
        }
        if sim.movement_status(mover).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let escalation = escalation.expect("blocked route never escalated urgency");
    let crossing = crossing.expect("the far gate was never crossed");
    assert!(
        escalation < crossing,
        "the far gate preceded blocked-route replanning"
    );
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(90, 8));
    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
}

#[test]
fn moving_teleport_ally_is_soft_even_when_its_scaled_speed_rounds_to_zero() {
    for (speed, factor, is_mobile, expected_speed, expected_product) in [
        ("Speed=0.0000000003\n", "0.0000000003", true, 1, 0),
        ("", "0.0000000003", true, 1_i64 << 32, 1),
        ("Speed=0.0000000003\n", "0", false, 1, 0),
    ] {
        let ini = format!(
            "[Pathfinding]\nCornerMode=Strict\nMovingAllyCost=1\nJammedAllyCost=1\nBlockedNeighborPenalty=0\n\
             [Locomotor:Walk]\nMode=GroundTrack\nSpeed=0.5\n\
             [Locomotor:Warp]\nMode=Teleport\n{speed}\
             [Status:Scale]\nModifiers=MoveSpeed({factor})\n\
             [Entity:Runner]\nComponents=Transform,CommandQueue\nLocomotor=Walk\n\
             [Entity:WarpUnit]\nComponents=Transform,CommandQueue\nLocomotor=Warp\nStatuses=Scale\n"
        );
        let compiled = compile_ini("zone-discrete-teleport.ini", &ini).unwrap();
        let runner_type = compiled.symbols.template("Runner").unwrap();
        let warp_type = compiled.symbols.template("WarpUnit").unwrap();
        let warp_def = &compiled.rules.templates()[warp_type.0 as usize];
        let warp_locomotor = &compiled.rules.locomotors[warp_def.locomotor.unwrap().0 as usize];
        let modifier = compiled.rules.statuses[warp_def.statuses[0].0 as usize].modifiers[0].1;
        assert_eq!(warp_locomotor.speed, Some(expected_speed));
        assert_eq!(modifier, if is_mobile { 1 } else { 0 });
        assert_eq!(
            (i128::from(warp_locomotor.speed.unwrap_or(0)) * i128::from(modifier)) >> 32,
            expected_product
        );
        let scene = InitialScene {
            spawns: vec![
                InitialEntitySpawn {
                    surface_id: 0,
                    cell: cell(1, 0),
                    template: runner_type,
                    house: HouseId(0),
                    facing: 0,
                    health_override: None,
                },
                InitialEntitySpawn {
                    surface_id: 0,
                    cell: cell(4, 0),
                    template: warp_type,
                    house: HouseId(0),
                    facing: 0,
                    health_override: None,
                },
            ],
            ..InitialScene::default()
        };
        let map = StaticMap::from_cells(
            (0..2)
                .flat_map(|y| (0..11).map(move |x| (cell(x, y), terrain(0, y == 1 && x != 4))))
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_start_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
            &scene,
            &[],
        )
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let (runner, warp) = (ids[0], ids[1]);
        let runner_start = sim.position(runner).unwrap();
        sim.step(&[
            Command::Move {
                house: HouseId(0),
                entities: vec![runner],
                target: cell(9, 0),
                append: false,
            },
            Command::Move {
                house: HouseId(0),
                entities: vec![warp],
                target: cell(4, 1),
                append: false,
            },
        ])
        .unwrap();
        assert!(
            sim.movement_work().path_cost_checks > 0,
            "the runner did not inspect occupancy"
        );
        if is_mobile {
            assert_eq!(sim.position(warp).unwrap().cell_floor(), cell(4, 1));
            assert!(
                sim.position(runner).unwrap().x > runner_start.x,
                "the runner treated a moving teleporter as a hard obstacle"
            );
        } else {
            assert_eq!(sim.position(warp).unwrap().cell_floor(), cell(4, 0));
            assert!(sim.position(runner).unwrap().cell_floor().x < 4);
        }
        for _ in 0..30 {
            sim.step(&[]).unwrap();
            assert_ne!(
                sim.position(runner).unwrap().cell_floor(),
                sim.position(warp).unwrap().cell_floor()
            );
        }
        if is_mobile {
            assert_eq!(sim.position(runner).unwrap().cell_floor(), cell(9, 0));
            assert_eq!(sim.movement_status(runner).unwrap().arrivals, 1);
        } else {
            assert!(sim.position(runner).unwrap().cell_floor().x < 4);
            assert_eq!(sim.movement_status(runner).unwrap().arrivals, 0);
        }
    }
}
