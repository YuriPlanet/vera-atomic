// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime acceptance of authored passage rules through actual movement.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, ScopeTarget, Sim,
};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn gate_scenario(behavior: &str) -> (Sim, Vec<engine_sim::EntityId>, engine_schema::CounterId) {
    let events = if behavior == "none" {
        ""
    } else {
        "Events=Open\n"
    };
    let effect = if behavior == "open" {
        "Eff_DestroyEntity(Target)"
    } else {
        "Eff_AddCounter(CasterHouse,Touches,1)"
    };
    let ini = format!(
        "[Counter:Touches]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Pathfinding]\nPassageRules=Rule(Any,Gate,Ally,Any,Prospective(1))\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\n{events}[Entity:Gate]\n[Event:Open]\nEvent=OnContact\nEffect={effect}\n"
    );
    let compiled = compile_ini("allied-gate.ini", &ini).unwrap();
    let touches = compiled.symbols.counter("Touches").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..5).map(|x| (cell(x, 0), terrain)).collect()).unwrap());
    let spawns = [("Mover", 0, 0), ("Gate", 1, 2)]
        .into_iter()
        .map(|(name, house, x)| InitialEntitySpawn {
            cell: cell(x, 0),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(house),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 0,
            },
        ],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let ids = sim.entities().collect();
    (sim, ids, touches)
}

#[test]
fn prospective_allied_gate_requires_contact_and_real_lease_clearance() {
    for behavior in ["none", "open", "no_op"] {
        let (mut sim, ids, touches) = gate_scenario(behavior);
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: cell(4, 0),
            append: false,
        }])
        .unwrap();
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        if behavior == "open" {
            assert!(!sim.is_alive(ids[1]), "contact must clear the gate");
            assert_eq!(
                sim.position(ids[0]).unwrap().cell_floor(),
                cell(4, 0),
                "{:?}",
                sim.movement_diagnostics()
            );
        } else {
            assert!(sim.is_alive(ids[1]));
            assert!(
                sim.position(ids[0]).unwrap().cell_floor().x < 2,
                "an unexecutable prospective rule must not admit the mover"
            );
            if behavior == "no_op" {
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), touches),
                    Some(1)
                );
            }
        }
    }
}

#[test]
fn block_on_nonexclusive_object_projects_to_reachable_surface_cell() {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\nPassageRules=Rule(Any,Blocker,Self,Any,Block)\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=5,0\nTo=5,0\nHeight=2\nLandType=Clear\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\n[Entity:Blocker]\nOccupiesCell=no\n";
    let compiled = compile_ini("project-past-block.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..6).map(|x| (cell(x, 0), terrain)).collect()).unwrap());
    let spawns = [("Mover", 0), ("Blocker", 2)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: cell(x, 0),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let mover = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: cell(4, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(mover).unwrap().cell_floor(),
        cell(1, 0),
        "{:?}",
        sim.movement_diagnostics()
    );
}

#[test]
fn block_rules_observe_only_occupants_on_the_destination_surface() {
    let ini = "[Tag:Blocked]\n[Pathfinding]\nBlockedGoal=Fail\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,0\nTo=2,0\nHeight=2\nLandType=Clear\n[Locomotor:Warp]\nMode=Teleport\n[Entity:Mover]\nOccupiesCell=no\nLocomotor=Warp\n[Entity:Gate]\nTags=Blocked\n";
    let compiled = compile_ini("block-surface.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..3).map(|x| (cell(x, 0), terrain)).collect()).unwrap());
    for surface in [0, 7] {
        let spawns = [("Mover", 0, 0), ("Gate", 2, surface)]
            .into_iter()
            .map(|(name, x, surface_id)| InitialEntitySpawn {
                cell: cell(x, 0),
                template: compiled.symbols.template(name).unwrap(),
                house: HouseId(0),
                surface_id,
                facing: 0,
                health_override: None,
            })
            .collect();
        let mut sim = Sim::try_start_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
            &InitialScene {
                spawns,
                ..InitialScene::default()
            },
            &[],
        )
        .unwrap();
        let mover = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![mover],
            target: cell(2, 0),
            append: false,
        }])
        .unwrap();
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        let reached = sim.position(mover).unwrap().cell_floor() == cell(2, 0);
        assert_eq!(reached, surface == 7);
    }
}

#[test]
fn newly_matching_block_stops_nonexclusive_teleport_and_ground_motion() {
    for (mode, occupier_nonexclusive) in [("Teleport", false), ("Teleport", true), ("Ground", true)]
    {
        for blocked in [false, true] {
            let gate_occupancy = if occupier_nonexclusive {
                "OccupiesCell=no\n"
            } else {
                ""
            };
            let (mover_events, release, speed) = if mode == "Teleport" {
                ("Events=Hold,Release\n", true, "")
            } else {
                ("", false, "SpeedPerTick=0.390625\n")
            };
            let ini = format!(
                "[Tag:Blocked]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Pathfinding]\nBlockedGoal=Fail\nPassageRules=Rule(Any,Blocked,Self,Any,Block)\n[Locomotor:Move]\nMode={mode}\n{speed}[Status:Hold]\nModifiers=MoveSpeed(0)\n[Entity:Mover]\nOccupiesCell=no\nLocomotor=Move\nCounters=Switch\n{mover_events}[Entity:Gate]\n{gate_occupancy}Counters=Switch\nEvents=Close\n[Event:Hold]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Hold)\n[Event:Release]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Hold)\n[Event:Close]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Blocked,true)\n"
            );
            let compiled = compile_ini("entry-block.ini", &ini).unwrap();
            let switch = compiled.symbols.counter("Switch").unwrap();
            let terrain = TerrainCell {
                ramp: 0,
                height: 0,
                edges: 15,
                land_type: 0,
                blocked: false,
            };
            let map = Arc::new(
                StaticMap::from_cells((0..5).map(|x| (cell(x, 0), terrain)).collect()).unwrap(),
            );
            let spawns = [("Mover", 0), ("Gate", 2)]
                .into_iter()
                .map(|(name, x)| InitialEntitySpawn {
                    cell: cell(x, 0),
                    template: compiled.symbols.template(name).unwrap(),
                    house: HouseId(0),
                    surface_id: 0,
                    facing: 0,
                    health_override: None,
                })
                .collect();
            let mut sim = Sim::try_start_on_map(
                compiled.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                map,
                &InitialScene {
                    spawns,
                    ..InitialScene::default()
                },
                &[],
            )
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            let target = if mode == "Teleport" {
                cell(2, 0)
            } else {
                cell(4, 0)
            };
            sim.step(&[Command::Move {
                house: HouseId(0),
                entities: vec![ids[0]],
                target,
                append: false,
            }])
            .unwrap();
            let mut actions = Vec::new();
            if blocked {
                actions.push(Command::AddCounter {
                    target: ScopeTarget::Entity(ids[1]),
                    counter: switch,
                    delta: 1,
                });
            }
            if release {
                actions.push(Command::AddCounter {
                    target: ScopeTarget::Entity(ids[0]),
                    counter: switch,
                    delta: 1,
                });
            }
            sim.step(&actions).unwrap();
            for _ in 0..40 {
                sim.step(&[]).unwrap();
            }
            let end = sim.position(ids[0]).unwrap().cell_floor();
            if blocked {
                assert!(end.x < 2, "{mode} entered a newly blocked node: {end:?}");
            } else {
                assert_eq!(end, target, "{mode} control must pass the same open node");
            }
        }
    }
}

#[test]
fn mixed_outside_permissions_assign_only_reachable_legal_cells_atomically() {
    let ini = "[Tag:Explorer]\n[Pathfinding]\nOutsidePlayableTag=Explorer\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Scout]\nTags=Explorer\nLocomotor=Track\n[Entity:Ordinary]\nLocomotor=Track\n";
    let compiled = compile_ini("outside-formation.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = Arc::new(
        StaticMap::from_cells_with_playability(
            (0..5)
                .map(|x| (cell(x, 0), terrain, x == 0 || x >= 3))
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [("Scout", 0), ("Ordinary", 4)]
        .into_iter()
        .map(|(name, x)| InitialEntitySpawn {
            cell: cell(x, 0),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.clone(),
        target: cell(2, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 0);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(0, 0));
    assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(4, 0));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.clone(),
        target: cell(3, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?}",
        sim.movement_diagnostics()
    );
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(ids[0]).unwrap().cell_floor(),
        cell(3, 0),
        "{:?}",
        sim.movement_diagnostics()
    );
    assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(4, 0));
}

#[test]
fn prospective_enemy_wall_is_removed_by_authored_contact_effect() {
    let ini = "[Pathfinding]\nPassageRules=Rule(Any,Wall,Enemy,Any,Prospective(3))\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\nEvents=Break\n[Entity:Wall]\nBlueprint=yes\nFootprint=Rect(1,1)\n[Event:Break]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
    let compiled = compile_ini("prospective-wall.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..5).map(|x| (cell(x, 0), terrain)).collect()).unwrap());
    let spawns = [("Mover", 0, 0), ("Wall", 1, 2)]
        .into_iter()
        .map(|(name, house, x)| InitialEntitySpawn {
            cell: cell(x, 0),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(house),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(4, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(ids[1]));
    assert_eq!(
        sim.position(ids[0]).unwrap().cell_floor(),
        cell(4, 0),
        "{:?}",
        sim.movement_diagnostics()
    );
}

#[test]
fn hidden_hostile_authored_cost_selects_a_real_detour() {
    let ini = "[Tag:Cloaked]\n[Tag:Detector]\n[Pathfinding]\nOrthogonalStepCost=1000\nDiagonalStepCost=2000\nBlockedNeighborPenalty=0\nEnemyOccupiedCost=1\nPassageRules=Rule(Any,Enemy,Enemy,Hidden,Cost(1000))\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\n[Entity:Enemy]\nLocomotor=Track\nTags=Cloaked\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\n[Entity:Sensor]\nTags=Detector\nVisibility.DetectorArea=Detection\n[SearchArea:Detection]\nRadius=8\n";
    let compiled = compile_ini("hidden-cost.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..5).map(move |x| (cell(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let spawns = [("Mover", 0, 0), ("Enemy", 1, 2)]
        .into_iter()
        .map(|(name, house, x)| InitialEntitySpawn {
            cell: cell(x, 1),
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(house),
            surface_id: 0,
            facing: 0,
            health_override: None,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
        &InitialScene {
            spawns,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(4, 1),
        append: false,
    }])
    .unwrap();
    let mut detour = false;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        detour |= sim.position(ids[0]).unwrap().cell_floor().y != 1;
    }
    assert!(
        detour,
        "the hidden hostile's authored cost must affect the chosen route"
    );
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(4, 1));
    assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(2, 1));
}
