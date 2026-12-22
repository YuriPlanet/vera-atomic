// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, map, position, sim, spawn};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Sim};

#[test]
fn diagonal_distance_is_bounded_by_authored_speed() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(1, 1),
        append: false,
    }])
    .unwrap();
    let p = sim.position(entity).unwrap();
    let dx = i128::from(p.x.to_bits() - position(0, 0).x.to_bits());
    let dy = i128::from(p.y.to_bits() - position(0, 0).y.to_bits());
    assert_eq!(dx, dy);
    assert!(dx > 0);
    assert!(dx * dx + dy * dy <= (1_i128 << 31).pow(2));
    assert_eq!(sim.facing(entity), Some(8192));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(1, 1)));
}

#[test]
fn turn_rate_updates_facing_before_motion() {
    let rules = compile_ini(
        "turn.ini",
        "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.0625\n[Entity:Tank]\nLocomotor=T\n",
    )
    .unwrap()
    .rules;
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(0, 1),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.facing(entity), Some(4096));
    assert_eq!(sim.position(entity), Some(position(0, 0)));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.facing(entity), Some(16384));
    assert_ne!(sim.position(entity), Some(position(0, 0)));
}

#[test]
fn occupied_corner_after_reservation_returns_to_anchor_and_replans() {
    let rules = compile_ini("corner.ini", "[Pathfinding]\nCornerMode=Strict\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Tank]\nLocomotor=T\n").unwrap().rules;
    let mut sim = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(1, 1),
        append: false,
    }])
    .unwrap();
    sim.step(&[spawn(1, 0, 0)]).unwrap();
    let before_corner = sim.position(entity).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(entity), Some(before_corner));
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(1, 1)));
}

#[test]
fn off_axis_direct_motion_is_normalized_and_replans_around_new_blocker() {
    let compiled = compile_ini("off-axis-ray.ini", "[Pathfinding]\nPathSmoothing=DirectRay\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Tank]\nLocomotor=T\n").unwrap();
    let setup = || {
        Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap()
    };
    let mut a = setup();
    let mut b = setup();
    for state in [&mut a, &mut b] {
        state.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = state.entities().next().unwrap();
        state
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![entity],
                target: coord(6, 3),
                append: false,
            }])
            .unwrap();
        let current = state.position(entity).unwrap();
        let dx = i128::from(current.x.to_bits() - position(0, 0).x.to_bits());
        let dy = i128::from(current.y.to_bits() - position(0, 0).y.to_bits());
        assert!(dx > dy && dy > 0);
        assert!((dx - 2 * dy).abs() <= 2);
        assert!(dx * dx + dy * dy <= (1_i128 << 31).pow(2));
        state.step(&[spawn(2, 1, 0)]).unwrap();
        for _ in 0..40 {
            state.step(&[]).unwrap();
        }
        assert_eq!(state.position(entity), Some(position(6, 3)));
    }
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn direct_ray_blocker_replans_from_actual_position_without_recentering() {
    let rules = compile_ini(
        "direct-blocker.ini",
        "[Pathfinding]\nPathSmoothing=DirectRay\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Tank]\nLocomotor=T\n",
    )
    .unwrap()
    .rules;
    let mut state = Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    state.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = state.entities().next().unwrap();
    state
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(6, 3),
            append: false,
        }])
        .unwrap();
    state.step(&[spawn(2, 1, 0)]).unwrap();
    let mut previous = state.position(entity).unwrap();
    for _ in 0..80 {
        state.step(&[]).unwrap();
        let current = state.position(entity).unwrap();
        assert!(
            current.x.to_bits() >= previous.x.to_bits(),
            "{previous:?} -> {current:?}"
        );
        previous = current;
        if current == position(6, 3) {
            break;
        }
    }
    assert_eq!(previous, position(6, 3));
}

#[test]
fn direct_motion_emits_each_entered_cell_in_a_two_face_step() {
    let input = "[Pathfinding]\nPathSmoothing=DirectRay\n[Counter:Entries]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Tank]\nLocomotor=T\nCounters=Entries\nEvents=Entry\n\
[Event:Entry]\nEvent=OnCellEntered\nEffect=Eff_AddCounter(Self,Entries,1)\n";
    let compiled = compile_ini("two-face.ini", input).unwrap();
    let entries = compiled.symbols.counter("Entries").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(6, 3),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::Entity(entity), entries),
        Some(1)
    );
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.counter(engine_sim::ScopeTarget::Entity(entity), entries),
        Some(3)
    );
}

#[test]
fn paused_path_requests_do_not_starve_later_units() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.5\n\
[Locomotor:W]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\n\
[Status:Water]\nOverrideLocomotor=W\n\
[Event:Change]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,Water)\n\
[Entity:Tank]\nLocomotor=G\nCounters=Switch\nEvents=Change\n";
    let compiled = compile_ini("path-fairness.ini", input).unwrap();
    let counter = compiled.symbols.counter("Switch").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..2)
        .flat_map(|y| (0..65).map(move |x| (coord(x, y), terrain)))
        .collect();
    let world = std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    let spawns: Vec<_> = (0..65).map(|x| spawn(x, 0, 0)).collect();
    sim.step(&spawns).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let moves: Vec<_> = entities
        .iter()
        .enumerate()
        .map(|(x, &entity)| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(x as i32, 1),
            append: false,
        })
        .collect();
    sim.step(&moves).unwrap();
    let switches: Vec<_> = entities[32..64]
        .iter()
        .map(|&entity| Command::AddCounter {
            target: engine_sim::ScopeTarget::Entity(entity),
            counter,
            delta: 1,
        })
        .collect();
    sim.step(&switches).unwrap();
    assert_ne!(sim.position(entities[64]), Some(position(64, 0)));
}

#[test]
fn surface_override_pauses_reserved_ground_step_and_resumes() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.25\n\
[Locomotor:W]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Water\n\
[Status:Water]\nOverrideLocomotor=W\n\
[Event:On]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueGT(Counter(Self,Switch),0)\nEffect=Eff_ApplyStatus(Self,Water)\n\
[Event:Off]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueLT(Counter(Self,Switch),1)\nEffect=Eff_RemoveStatus(Self,Water)\n\
[Entity:Tank]\nLocomotor=G\nCounters=Switch\nEvents=On,Off\n";
    let compiled = compile_ini("surface-pause.ini", input).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..3)
        .flat_map(|y| {
            (0..3).map(move |x| {
                (
                    coord(x, y),
                    engine_map::TerrainCell {
                        blocked: (x, y) == (1, 0),
                        ..terrain
                    },
                )
            })
        })
        .collect();
    let world = std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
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
    let before = sim.position(entity).unwrap();
    assert_ne!(before, position(0, 0));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(entity),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.position(entity), Some(before));
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(entity), Some(before));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(entity),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    for _ in 0..32 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(2, 0)));
}

#[test]
fn authored_surfaces_control_spawn_and_crossing() {
    let input = "[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground\n\
[Locomotor:Water]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\n\
[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
[Entity:Ground]\nLocomotor=Ground\n\
[Entity:Water]\nLocomotor=Water\n\
[Entity:Both]\nLocomotor=Both\n";
    let compiled = compile_ini("surfaces.ini", input).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..4)
        .map(|x| {
            (
                coord(x, 0),
                engine_map::TerrainCell {
                    land_type: if x < 2 { 0 } else { 3 },
                    ..terrain
                },
            )
        })
        .collect();
    let world = std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap());
    // A blocked target uses Adjacent; choose the first foreign-surface cell so
    // its reachable neighbor is the boundary being tested.
    for (name, origin, target, valid_spawn, expected_x) in [
        ("Ground", 2, 3, false, 2),
        ("Water", 0, 1, false, 0),
        ("Ground", 0, 2, true, 1),
        ("Water", 3, 1, true, 2),
        ("Both", 0, 3, true, 3),
        ("Both", 3, 0, true, 0),
    ] {
        let mut sim = Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            world.clone(),
        )
        .unwrap();
        let spawn = Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: position(origin, 0),
        };
        let result = sim.step(&[spawn]);
        if !valid_spawn {
            assert!(matches!(
                result,
                Err(engine_sim::StepError::InvalidPosition)
            ));
            continue;
        }
        result.unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(target, 0),
            append: false,
        }])
        .unwrap();
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(entity).unwrap().cell_floor(),
            coord(expected_x, 0),
            "{name}"
        );
    }
}

#[test]
fn road_multiplier_changes_runtime_speed() {
    let input = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.25\nSpeedByLand=Road(2)\n\
[Entity:Tank]\nLocomotor=T\n";
    let compiled = compile_ini("road-speed.ini", input).unwrap();
    let cells = (0..2)
        .flat_map(|y| {
            (0..5).map(move |x| {
                (
                    coord(x, y),
                    engine_map::TerrainCell {
                        ramp: 0,
                        land_type: if y == 0 { 0 } else { 1 },
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let world = std::sync::Arc::new(engine_map::StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0), spawn(0, 1, 0)]).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let commands: Vec<_> = entities
        .iter()
        .enumerate()
        .map(|(y, &entity)| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(4, y as i32),
            append: false,
        })
        .collect();
    sim.step(&commands).unwrap();
    let clear = sim.position(entities[0]).unwrap().x.to_bits() - position(0, 0).x.to_bits();
    let road = sim.position(entities[1]).unwrap().x.to_bits() - position(0, 1).x.to_bits();
    assert_eq!(clear, 1_i64 << 30);
    assert_eq!(road, 1_i64 << 31);
}

#[test]
fn zero_land_speed_rejects_spawn_instead_of_stranding_a_unit() {
    let input = "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Clear(0)\n\
[Entity:Tank]\nLocomotor=T\n";
    let compiled = compile_ini("zero-land-speed.ini", input).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    assert!(matches!(
        sim.step(&[spawn(0, 0, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
}

#[test]
fn incompatible_override_releases_the_unoccupied_reservation_on_both_sides() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground|Water\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Locomotor:Water]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Water\n\
[Status:GroundOnly]\nOverrideLocomotor=Ground\n\
[Event:Switch]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,GroundOnly)\n\
[Entity:Amphibian]\nLocomotor=Both\nCounters=Switch\nEvents=Switch\n\
[Entity:Boat]\nLocomotor=Water\n\
[Entity:Building]\n";
    let compiled = compile_ini("invalid-reservation.ini", input).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let world = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(vec![
            (coord(0, 0), terrain),
            (
                coord(1, 0),
                engine_map::TerrainCell {
                    land_type: 3,
                    ..terrain
                },
            ),
        ])
        .unwrap(),
    );
    for crossed in [false, true] {
        let mut sim = Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            world.clone(),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Amphibian").unwrap(),
            house: HouseId(0),
            position: position(0, 0),
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Patrol {
            house: HouseId(0),
            entities: vec![entity],
            points: vec![coord(1, 0), coord(0, 0)],
            append: false,
        }])
        .unwrap();
        if crossed {
            sim.step(&[]).unwrap();
        }
        let before = sim.position(entity).unwrap();
        assert_eq!(before.cell_floor(), coord(i32::from(crossed), 0));
        sim.step(&[Command::AddCounter {
            target: engine_sim::ScopeTarget::Entity(entity),
            counter: switch,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.position(entity), Some(before));
        assert!(!sim.movement_status(entity).unwrap().ready);
        let (template, x) = if crossed {
            ("Building", 0)
        } else {
            ("Boat", 1)
        };
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template(template).unwrap(),
            house: HouseId(0),
            position: position(x, 0),
        }])
        .unwrap();
        assert_eq!(sim.entities().count(), 2);
    }
}

#[test]
fn reissued_move_recenters_before_reserving_an_octile_step() {
    let compiled = compile_ini(
        "reissue-off-center.ini",
        "[Pathfinding]\nPathSmoothing=DirectRay\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.375\n[Entity:Tank]\nLocomotor=T\n",
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let first = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![first],
        target: coord(6, 3),
        append: false,
    }])
    .unwrap();
    assert_ne!(sim.position(first), Some(position(0, 0)));
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![first],
            target: coord(1, 1),
            append: false,
        },
        spawn(1, 0, 0),
    ])
    .unwrap();
    assert_eq!(sim.position(first).unwrap().cell_floor(), coord(0, 0));
    let other = sim.entities().find(|&id| id != first).unwrap();
    assert_eq!(sim.position(other), Some(position(1, 0)));
    for _ in 0..25 {
        sim.step(&[]).unwrap();
        assert_ne!(
            sim.position(first).unwrap().cell_floor(),
            sim.position(other).unwrap().cell_floor()
        );
    }
    assert_eq!(sim.position(first), Some(position(1, 1)));
}

#[test]
fn same_profile_status_replacement_does_not_pause_or_reset_a_water_step() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground|Water\n\
[Status:Old]\nOverrideLocomotor=Both\n[Status:New]\nOverrideLocomotor=Both\n\
[Event:Swap]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Old),Eff_ApplyStatus(Self,New)\n\
[Entity:Tank]\nLocomotor=Ground\nCounters=Switch\nStatuses=Old\nEvents=Swap\n";
    let compiled = compile_ini("equivalent-override.ini", input).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let ground = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let world = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(vec![
            (coord(0, 0), ground),
            (
                coord(1, 0),
                engine_map::TerrainCell {
                    land_type: 3,
                    ..ground
                },
            ),
        ])
        .unwrap(),
    );
    let mut a = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world.clone(),
    )
    .unwrap();
    let mut b = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    for sim in [&mut a, &mut b] {
        sim.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Patrol {
            house: HouseId(0),
            entities: vec![entity],
            points: vec![coord(1, 0), coord(0, 0)],
            append: false,
        }])
        .unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(entity).unwrap().cell_floor(), coord(1, 0));
    }
    let a_entity = a.entities().next().unwrap();
    let b_entity = b.entities().next().unwrap();
    a.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(a_entity),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.position(a_entity), b.position(b_entity));
    for _ in 0..5 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.position(a_entity), b.position(b_entity));
    }
}

#[test]
fn inactive_replacement_cannot_keep_the_removed_profile() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground|Water\n\
[Condition:NotReady]\nOp=Cond_ValueLT(Counter(Self,Switch),1)\n\
[Status:Old]\nOverrideLocomotor=Both\n[Status:New]\nOverrideLocomotor=Both\nDisableValidator=NotReady\n\
[Event:Swap]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Old),Eff_ApplyStatus(Self,New)\n\
[Entity:Tank]\nLocomotor=Ground\nCounters=Switch\nStatuses=Old\nEvents=Swap\n\
[Entity:Building]\n";
    let compiled = compile_ini("inactive-override.ini", input).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let ground = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let world = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(vec![
            (coord(0, 0), ground),
            (
                coord(1, 0),
                engine_map::TerrainCell {
                    land_type: 3,
                    ..ground
                },
            ),
        ])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Tank").unwrap(),
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entity],
        points: vec![coord(1, 0), coord(0, 0)],
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    let before = sim.position(entity).unwrap();
    assert_eq!(before.cell_floor(), coord(1, 0));
    sim.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(entity),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.position(entity), Some(before));
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Building").unwrap(),
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    assert_eq!(sim.position(entity), Some(before));
    assert_eq!(sim.entities().count(), 2);
}
