// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Public-command goal and diagonal-contact policy observations.
use super::{UNIT, cell, finish, issue, position, setup_map};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId};

#[test]
fn stationary_nonstructural_target_respects_goal_policy() {
    let ini = format!(
        "{UNIT}\n[Status:Stopped]\nModifiers=MoveSpeed(0)\n[Entity:Stopped]\nLocomotor=Track\nStatuses=Stopped\n"
    );
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    for policy in ["Fail", "Adjacent"] {
        let (mut sim, mover) = setup_map(
            &format!("BlockedGoal={policy}"),
            &ini,
            map.clone(),
            cell(1, 3),
        );
        let target_type = compile_ini("stopped.ini", &ini)
            .unwrap()
            .symbols
            .template("Stopped")
            .unwrap();
        sim.step(&[Command::Spawn {
            template: target_type,
            house: HouseId(1),
            position: position(8, 3),
        }])
        .unwrap();
        let target = sim.entities().find(|&id| id != mover).unwrap();
        issue(&mut sim, mover, cell(8, 3));
        let _ = finish(&mut sim, mover);
        let end = sim.position(mover).unwrap().cell_floor();
        if policy == "Fail" {
            assert_eq!(end, cell(1, 3));
        } else {
            assert_eq!((end.x - 8).abs().max((end.y - 3).abs()), 1);
        }
        assert_eq!(sim.position(target), Some(position(8, 3)));
    }
}

#[test]
fn frozen_nonstructural_goal_is_not_rewritten_by_group_move_or_patrol() {
    let ini = format!(
        "{UNIT}\n[Status:Stopped]\nModifiers=MoveSpeed(0)\n[Entity:Stopped]\nLocomotor=Track\nStatuses=Stopped\n"
    );
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    for policy in ["Fail", "Adjacent"] {
        for patrol in [false, true] {
            let (mut sim, mover) = setup_map(
                &format!("BlockedGoal={policy}"),
                &ini,
                map.clone(),
                cell(1, 2),
            );
            let symbols = compile_ini("frozen-group.ini", &ini).unwrap().symbols;
            sim.step(&[
                Command::Spawn {
                    template: symbols.template("Unit").unwrap(),
                    house: HouseId(0),
                    position: position(1, 4),
                },
                Command::Spawn {
                    template: symbols.template("Stopped").unwrap(),
                    house: HouseId(1),
                    position: position(8, 3),
                },
            ])
            .unwrap();
            let units: Vec<_> = sim
                .entities()
                .filter(|&id| sim.template(id) == symbols.template("Unit"))
                .collect();
            assert_eq!(units[0], mover);
            let starts: Vec<_> = units.iter().map(|&id| sim.position(id)).collect();
            let target = cell(8, 3);
            let order = if patrol {
                Command::Patrol {
                    house: HouseId(0),
                    entities: units.clone(),
                    points: vec![target],
                    append: false,
                }
            } else {
                Command::Move {
                    house: HouseId(0),
                    entities: units.clone(),
                    target,
                    append: false,
                }
            };
            sim.step(&[order]).unwrap();
            let mut reached = [false; 2];
            for _ in 0..250 {
                for (i, &id) in units.iter().enumerate() {
                    let at = sim.position(id).unwrap().cell_floor();
                    assert_ne!(at, target);
                    if policy == "Fail" {
                        assert_eq!(sim.position(id), starts[i]);
                    }
                    reached[i] |= (at.x - target.x).abs().max((at.y - target.y).abs()) == 1;
                }
                if policy == "Adjacent" && reached.iter().all(|&value| value) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            if policy == "Adjacent" {
                assert_eq!(reached, [true, true], "patrol={patrol}");
            }
        }
    }
}

#[test]
fn installed_path_goal_later_occupied_by_ally_respects_goal_policy() {
    let ini = format!(
        "{UNIT}\n[Status:Stopped]\nModifiers=MoveSpeed(0)\n[Entity:Stopped]\nLocomotor=Track\nStatuses=Stopped\n"
    );
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    for policy in ["Fail", "Adjacent"] {
        let (mut sim, mover) = setup_map(
            &format!("BlockedGoal={policy}"),
            &ini,
            map.clone(),
            cell(1, 3),
        );
        let target_type = compile_ini("stopped.ini", &ini)
            .unwrap()
            .symbols
            .template("Stopped")
            .unwrap();
        issue(&mut sim, mover, cell(8, 3));
        sim.step(&[Command::Spawn {
            template: target_type,
            house: HouseId(0),
            position: position(8, 3),
        }])
        .unwrap();
        let ally = sim.entities().find(|&id| id != mover).unwrap();
        let _ = finish(&mut sim, mover);
        let end = sim.position(mover).unwrap().cell_floor();
        assert_ne!(end, cell(8, 3));
        assert_eq!(sim.position(ally), Some(position(8, 3)));
        if policy == "Fail" {
            assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
        } else {
            assert_eq!((end.x - 8).abs().max((end.y - 3).abs()), 1);
            assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
        }
    }
}

#[test]
fn diagonal_contact_respects_terrain_and_occupied_corner_modes() {
    let ini = "[Pathfinding]\nPassageRules=Rule(Any,Crushable,Enemy,Any,Prospective(1))\n[Tag:Crushable]\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.25\nTurnSpeed=0.5\nMoveWhileTurningAngle=180\n\
[Entity:Unit]\nLocomotor=Track\nEvents=Touch\n\
[Entity:Victim]\nTags=Crushable\n\
[Entity:Wall]\nFootprint=Rect(1,1)\n\
[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
    for dynamic in [false, true] {
        for mode in ["Loose", "TerrainOnly", "Strict"] {
            let open = [(1, 1), (2, 2), (2, 1), (1, 2)];
            let map = StaticMap::from_cells(
                (0..4)
                    .flat_map(|y| {
                        (0..4).map(move |x| {
                            (
                                cell(x, y),
                                TerrainCell {
                                    ramp: 0,
                                    land_type: 0,
                                    height: 0,
                                    blocked: !open.contains(&(x, y))
                                        || (!dynamic && ((x, y) == (2, 1) || (x, y) == (1, 2))),
                                    edges: 15,
                                },
                            )
                        })
                    })
                    .collect(),
            )
            .unwrap();
            let (mut sim, mover) = setup_map(&format!("CornerMode={mode}"), ini, map, cell(1, 1));
            let symbols = compile_ini("contact.ini", ini).unwrap().symbols;
            let mut spawns = vec![Command::Spawn {
                template: symbols.template("Victim").unwrap(),
                house: HouseId(1),
                position: position(2, 2),
            }];
            if dynamic {
                spawns.extend([cell(2, 1), cell(1, 2)].map(|c| Command::Spawn {
                    template: symbols.template("Wall").unwrap(),
                    house: HouseId(1),
                    position: position(c.x, c.y),
                }));
            }
            sim.step(&spawns).unwrap();
            let victim = sim
                .entities()
                .find(|&id| sim.template(id) == symbols.template("Victim"))
                .unwrap();
            issue(&mut sim, mover, cell(2, 2));
            for _ in 0..80 {
                sim.step(&[]).unwrap();
            }
            let expected = mode == "Loose" || (dynamic && mode == "TerrainOnly");
            assert_eq!(
                !sim.is_alive(victim),
                expected,
                "mode={mode}, dynamic={dynamic}"
            );
        }
    }
}

#[test]
fn single_blocked_structural_goal_uses_the_reachable_wall_side() {
    let ini = format!("{UNIT}\n[Entity:Wall]\nFootprint=Rect(1,1)\n");
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    for start_x in [1, 9] {
        let (mut sim, mover) =
            setup_map("BlockedGoal=Adjacent", &ini, map.clone(), cell(start_x, 3));
        let wall = compile_ini("single-structural.ini", &ini)
            .unwrap()
            .symbols
            .template("Wall")
            .unwrap();
        let spawns: Vec<_> = (0..7)
            .map(|y| Command::Spawn {
                template: wall,
                house: HouseId(1),
                position: position(5, y),
            })
            .collect();
        sim.step(&spawns).unwrap();
        issue(&mut sim, mover, cell(5, 3));
        let _ = finish(&mut sim, mover);
        let end = sim.position(mover).unwrap().cell_floor();
        assert_eq!(end.x, if start_x == 1 { 4 } else { 6 }, "{end:?}");
        assert!((end.y - 3).abs() <= 1);
    }
}

#[test]
fn mixed_formation_keeps_contact_capable_members_authored_target() {
    let ini = format!(
        "{UNIT}\n[Pathfinding]\nPassageRules=Rule(Any,Crushable,Enemy,Any,Prospective(1))\n[Tag:Crushable]\n[Locomotor:Crusher]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Crusher]\nLocomotor=Crusher\nEvents=Touch\n[Entity:Victim]\nTags=Crushable\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n"
    );
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    let (mut sim, ordinary) = setup_map("BlockedGoal=Adjacent", &ini, map, cell(1, 2));
    let symbols = compile_ini("mixed-contact.ini", &ini).unwrap().symbols;
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Crusher").unwrap(),
            house: HouseId(0),
            position: position(1, 4),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(5, 3),
        },
    ])
    .unwrap();
    let crusher = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Crusher"))
        .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Victim"))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ordinary, crusher],
        target: cell(5, 3),
        append: false,
    }])
    .unwrap();
    for _ in 0..250 {
        if !sim.is_alive(victim) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        !sim.is_alive(victim),
        "eligible crusher lost its authored contact target"
    );
}
