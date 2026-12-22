// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn authored_passage_cost_scales_and_block_remains_hard() {
    for step in [10_u32, 1000] {
        for (decision, expected) in [("Cost(3)", Some(4 * u64::from(step))), ("Block", None)] {
            let ini = format!(
                "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nEnemyOccupiedCost=1\nBlockedNeighborPenalty=0\nPassageRules=Rule(Mover,Target,Enemy,Any,{decision})\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\n[Entity:Target]\nLocomotor=Track\n"
            );
            let compiled = engine_schema::compile_ini("passage-scale.ini", &ini).unwrap();
            let mover_type = compiled.symbols.template("Mover").unwrap();
            let target_type = compiled.symbols.template("Target").unwrap();
            let terrain = engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = std::sync::Arc::new(
                StaticMap::from_cells((0..3).map(|x| (CellCoord { x, y: 0 }, terrain)).collect())
                    .unwrap(),
            );
            let mut sim = Sim::try_new_on_map(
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
            )
            .unwrap();
            sim.step(&[
                Command::Spawn {
                    template: mover_type,
                    house: HouseId(0),
                    position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
                },
                Command::Spawn {
                    template: target_type,
                    house: HouseId(1),
                    position: Position::at_cell_center(CellCoord { x: 1, y: 0 }),
                },
            ])
            .unwrap();
            let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
            let loco = &sim.rules.locomotors
                [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
            let profile = SearchProfile {
                surfaces: loco.surfaces.0,
                speed_by_land: &loco.speed_by_land,
                corner_mode: sim.rules.pathfinding.corner_mode,
                nav_clearance: loco.nav_clearance,
            };
            let context = PathCostContext {
                mover,
                excluded: &[],
                profile: &profile,
                nonexclusive: false,
                urgency: 0,
                access: sim.ground_access(mover),
            };
            let actual = sim
                .path_cell_cost(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0)
                .unwrap();
            assert_eq!(actual, expected.map(|cost| (cost, 0)));
        }
    }
}

#[test]
fn additive_costs_use_whole_orthogonal_steps() {
    for step in [10_u32, 1000] {
        for units in [1_u64, 4, 8, 20, 60, 1000, u64::from(u32::MAX)] {
            assert_eq!(scale_cost(units, step), units * u64::from(step));
        }
    }
}
#[test]
fn ini_enemy_and_prospective_costs_scale_and_only_contact_destroys() {
    for step in [10_u32, 1000] {
        for (name, expected, destroyed) in [("Mobile", 20_u64, false), ("Crushable", 60, true)] {
            let ini = format!(
                "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nEnemyOccupiedCost=20\nPassageRules=Rule(Mover,Crush,Enemy,Any,Prospective(60))\nBlockedNeighborPenalty=0\n[Tag:Crush]\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Mobile]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Track\nEvents=Touch\n[Entity:Mobile]\nLocomotor=Mobile\n[Entity:Crushable]\nTags=Crush\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n"
            );
            let compiled = engine_schema::compile_ini("enemy-cost.ini", &ini).unwrap();
            let mover_type = compiled.symbols.template("Mover").unwrap();
            let target_type = compiled.symbols.template(name).unwrap();
            let terrain = engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = std::sync::Arc::new(
                StaticMap::from_cells(
                    (0..3)
                        .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
                        .collect(),
                )
                .unwrap(),
            );
            let houses = vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ];
            let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
            let point = |x| Position::at_cell_center(CellCoord { x, y: 0 });
            sim.step(&[
                Command::Spawn {
                    template: mover_type,
                    house: HouseId(0),
                    position: point(0),
                },
                Command::Spawn {
                    template: target_type,
                    house: HouseId(1),
                    position: point(1),
                },
            ])
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            let mover = sim.registry.get(ids[0]).unwrap();
            let locomotor = &sim.rules.locomotors
                [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
                corner_mode: sim.rules.pathfinding.corner_mode,
                nav_clearance: locomotor.nav_clearance,
            };
            let context = PathCostContext {
                mover,
                excluded: &[],
                profile: &profile,
                nonexclusive: false,
                urgency: 0,
                access: sim.ground_access(mover),
            };
            assert_eq!(
                sim.path_cell_cost(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0)
                    .unwrap(),
                Some((expected * u64::from(step), 0))
            );
            assert_eq!(
                sim.path_goal_blocked(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0),
                Ok(false)
            );
            sim.step(&[Command::Move {
                house: HouseId(0),
                entities: vec![ids[0]],
                target: CellCoord { x: 1, y: 0 },
                append: false,
            }])
            .unwrap();
            for _ in 0..8 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(!sim.entities().any(|id| id == ids[1]), destroyed);
            if !destroyed {
                assert_ne!(
                    sim.position(ids[0]).unwrap().cell_floor(),
                    CellCoord { x: 1, y: 0 }
                );
            }
        }
    }
}
#[test]
fn moving_teleporter_respects_zero_and_smallest_positive_modifier() {
    let rules = engine_schema::compile_ini(
        "teleporter.ini",
        "[Locomotor:Warp]\nMode=Teleport\n[Entity:Warp]\nLocomotor=Warp\n",
    )
    .unwrap();
    let id = rules.rules.templates()[0].locomotor.unwrap();
    let locomotor = &rules.rules.locomotors[id.0 as usize];
    assert_eq!(locomotor.speed_per_tick, Some(1_i64 << 32));
    assert!(can_advance(locomotor, 1));
    assert!(!can_advance(locomotor, 0));
    let ground = engine_schema::compile_ini(
        "ground.ini",
        "[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.0000000003125\n",
    )
    .unwrap();
    assert!(!can_advance(&ground.rules.locomotors[0], 1));
}
#[test]
fn ini_ally_costs_scale_in_all_urgency_stages() {
    for step in [10_u32, 1000] {
        for (weights, idle, moving, jammed, route) in [
            ("", 7_u64, 0_u64, 3_u64, 999_u64),
            (
                "MovingAllyCost=1\nJammedAllyCost=4\nIdleAllyCost=8\nRouteAroundAllyCost=1000\n",
                8,
                1,
                4,
                1000,
            ),
        ] {
            let ini = format!(
                "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\n{weights}BlockedNeighborPenalty=0\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Track\n"
            );
            let compiled = engine_schema::compile_ini("ally-cost.ini", &ini).unwrap();
            let template = compiled.symbols.template("Unit").unwrap();
            let ground = engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = std::sync::Arc::new(
                StaticMap::from_cells(
                    (0..3)
                        .flat_map(|y| (0..4).map(move |x| (CellCoord { x, y }, ground)))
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
            let point = |x| Position::at_cell_center(CellCoord { x, y: 0 });
            sim.step(&[
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: point(0),
                },
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: point(1),
                },
            ])
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            let mover = sim.registry.get(ids[0]).unwrap();
            let ally = sim.registry.get(ids[1]).unwrap();
            let evaluate = |sim: &Sim, urgency| {
                let locomotor = &sim.rules.locomotors
                    [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    speed_by_land: &locomotor.speed_by_land,
                    corner_mode: sim.rules.pathfinding.corner_mode,
                    nav_clearance: locomotor.nav_clearance,
                };
                let context = PathCostContext {
                    mover,
                    excluded: &[],
                    profile: &profile,
                    nonexclusive: false,
                    urgency,
                    access: sim.ground_access(mover),
                };
                sim.path_cell_cost(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0)
                    .unwrap()
            };
            assert_eq!(evaluate(&sim, 0), Some((idle * u64::from(step), 0)));
            sim.install_movement_order(
                ally,
                vec![CellCoord { x: 3, y: 0 }],
                false,
                OrderKind::Move,
            );
            sim.movement
                .units
                .get_mut(ally.slot)
                .unwrap()
                .path
                .set_single_node(engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: CellCoord { x: 2, y: 0 },
                });
            assert_eq!(evaluate(&sim, 0), Some((moving * u64::from(step), 0)));
            assert_eq!(evaluate(&sim, 1), Some((jammed * u64::from(step), 0)));
            assert_eq!(evaluate(&sim, 2), Some((route * u64::from(step), 0)));
        }
    }
}
#[test]
fn ini_blocked_neighbor_penalty_scales_by_orthogonal_step() {
    for step in [10_u32, 1000] {
        let ini = format!(
            "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nBlockedNeighborPenalty=3\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Status:Stop]\nModifiers=MoveSpeed(0)\n[Event:ApplyStop]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Stop)\n[Entity:Mover]\nLocomotor=Track\n[Entity:Stopped]\nLocomotor=Track\nEvents=ApplyStop\n"
        );
        let compiled = engine_schema::compile_ini("blocked-neighbor.ini", &ini).unwrap();
        let mover_type = compiled.symbols.template("Mover").unwrap();
        let blocker_type = compiled.symbols.template("Stopped").unwrap();
        let ground = engine_map::TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = std::sync::Arc::new(
            StaticMap::from_cells(
                (0..4)
                    .flat_map(|y| (0..4).map(move |x| (CellCoord { x, y }, ground)))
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
        sim.step(&[
            Command::Spawn {
                template: mover_type,
                house: HouseId(0),
                position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
            },
            Command::Spawn {
                template: blocker_type,
                house: HouseId(0),
                position: Position::at_cell_center(CellCoord { x: 1, y: 2 }),
            },
        ])
        .unwrap();
        let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
        let locomotor = &sim.rules.locomotors
            [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
        let profile = SearchProfile {
            surfaces: locomotor.surfaces.0,
            speed_by_land: &locomotor.speed_by_land,
            corner_mode: sim.rules.pathfinding.corner_mode,
            nav_clearance: locomotor.nav_clearance,
        };
        let context = PathCostContext {
            mover,
            excluded: &[],
            profile: &profile,
            nonexclusive: false,
            urgency: 0,
            access: sim.ground_access(mover),
        };
        assert_eq!(
            sim.path_goal_blocked(&context, CellCoord { x: 1, y: 2 }, &mut 1000, &mut 0),
            Ok(true)
        );
        assert_eq!(
            sim.path_cell_cost(&context, CellCoord { x: 1, y: 1 }, &mut 1000, &mut 0)
                .unwrap(),
            Some((0, 3 * u64::from(step)))
        );
        let blocker = sim.registry.get(sim.entities().nth(1).unwrap()).unwrap();
        let excluded = [blocker];
        let selected = PathCostContext {
            excluded: &excluded,
            ..context
        };
        assert_eq!(
            sim.path_goal_blocked(&selected, CellCoord { x: 1, y: 2 }, &mut 1000, &mut 0),
            Ok(false)
        );
    }
}
