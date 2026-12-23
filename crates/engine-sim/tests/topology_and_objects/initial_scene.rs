// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TileResourceId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene,
    InitialTileResource, MAX_ACTIVE_TILE_RESOURCES, MAX_ENTITIES, Position, SceneInitError,
    SceneProblem, ScopeTarget, Sim, StepError,
};
use std::sync::Arc;

const INI: &str = "\
[Counter:Hits]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Wall]\nVitality.MaxHP=10\nBlueprint=yes\nFootprint=Rect(2,1)\nEvents=Observe\n\
[Entity:Fragile]\nVitality.MaxHP=10\nEvents=Injury,Observe\n\
[Entity:Marker]\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,6)\n\
[Event:Observe]\nEvent=OnPostTakeDamage\nEffect=Eff_AddCounter(OwnerHouse,Hits,1)\n\
[TileResource:Ore]\nCapacity=10\nInterval=100\nCells=Cell(0,0,5)\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn houses() -> Vec<HouseSetup> {
    vec![HouseSetup {
        side: 0,
        alliance: 0,
    }]
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn position(c: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(c.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(c.y) << 32) + (1 << 31)),
    }
}

const LAYER_RULES: &str = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=4,2\nHeight=2\nLandType=Clear\n\
[Counter:Contacts]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Unit]\nLocomotor=Ground\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Contacts,1),Eff_DestroyEntity(Self)\n";

#[test]
fn initial_same_cell_leases_are_independent_and_reused_by_generation() {
    let compiled = compile_ini("layers.ini", LAYER_RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let at = cell(1, 1);
    let item = |surface_id| InitialEntitySpawn {
        cell: at,
        template: unit,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![item(0), item(7)],
        ..InitialScene::default()
    };
    let mut sim =
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &[]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(sim.spatial_pose(ids[0]).unwrap().surface_id, 0);
    let upper = sim.spatial_pose(ids[1]).unwrap();
    assert_eq!(
        (upper.surface_id, upper.z),
        (7, engine_math::terrain_level_z(2))
    );
    assert!(sim.ground_subcell(ids[0]).is_some());
    assert!(sim.ground_subcell(ids[1]).is_some());
    let mut repeated =
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &[]).unwrap();
    assert_eq!(sim.state_hash(), repeated.state_hash());
    for world in [&mut sim, &mut repeated] {
        world
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![ids[1]],
                target: cell(3, 1),
                append: false,
            }])
            .unwrap();
        for _ in 0..5 {
            world.step(&[]).unwrap();
        }
        assert_eq!(world.position(ids[0]), Some(position(at)));
        assert_eq!(world.position(ids[1]), Some(position(cell(3, 1))));
        assert_eq!(world.spatial_pose(ids[1]).unwrap().surface_id, 7);
    }
    for world in [&mut sim, &mut repeated] {
        world.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
        world
            .step(&[Command::SpawnOnSurface {
                template: unit,
                house: HouseId(0),
                position: position(at),
                surface_id: 7,
            }])
            .unwrap();
    }
    assert_eq!(sim.state_hash(), repeated.state_hash());
    let replacement = sim.entities().find(|&id| id != ids[0]).unwrap();
    assert_eq!(replacement.to_wire() as u32, ids[1].to_wire() as u32);
    assert_ne!(replacement, ids[1]);
    assert!(sim.ground_subcell(replacement).is_some());
    assert!(sim.ground_subcell(ids[0]).is_some());
    let bad = InitialScene {
        spawns: vec![item(8)],
        ..InitialScene::default()
    };
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules, houses(), map(), &bad, &[]),
        Err(SceneInitError::Spawn {
            problem: SceneProblem::InvalidSurface(_),
            ..
        })
    ));
}

#[test]
fn contacts_are_filtered_by_surface_with_positive_control() {
    let compiled = compile_ini("layers.ini", LAYER_RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let counter = compiled.symbols.counter("Contacts").unwrap();
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: cell(2, 1),
            template: box_type,
            house: HouseId(0),
            surface_id: 7,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(cell(0, 1)),
        },
        Command::Spawn {
            template: box_type,
            house: HouseId(0),
            position: position(cell(3, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &setup).unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
    let upper_box = sim
        .entities()
        .find(|&id| sim.spatial_pose(id).unwrap().surface_id == 7)
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: cell(4, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.spatial_pose(upper_box).is_some(),
        "upper box must not receive ground contact"
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), counter),
        Some(1)
    );
}

#[test]
fn shared_leases_are_independent_per_surface_and_release_exact_slot() {
    let rules = LAYER_RULES.replace("[Entity:Unit]", "[Entity:Unit]\nSubCellSlots=3");
    let compiled = compile_ini("layered-subcells.ini", &rules).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let at = cell(1, 1);
    let spawn = |surface_id| InitialEntitySpawn {
        cell: at,
        template: unit,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(0), spawn(0), spawn(7), spawn(7)],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(
        sim.ground_subcell(ids[0]).unwrap().1,
        sim.ground_subcell(ids[2]).unwrap().1
    );
    assert_ne!(
        sim.ground_subcell(ids[2]).unwrap().1,
        sim.ground_subcell(ids[3]).unwrap().1
    );
    sim.step(&[Command::Despawn { entity: ids[2] }]).unwrap();
    sim.step(&[Command::SpawnOnSurface {
        template: unit,
        house: HouseId(0),
        position: position(at),
        surface_id: 7,
    }])
    .unwrap();
    assert!(sim.ground_subcell(ids[0]).is_some());
    assert!(sim.ground_subcell(ids[1]).is_some());
    assert!(sim.ground_subcell(ids[3]).is_some());
}

#[test]
fn initial_health_precedes_spawn_events_and_blueprints_arrive_placed() {
    let compiled = compile_ini("initial.ini", INI).unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let fragile = compiled.symbols.template("Fragile").unwrap();
    let marker = compiled.symbols.template("Marker").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 1),
                template: wall,
                house: HouseId(0),
                facing: 16384,
                health_override: Some(7),
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(4, 1),
                template: fragile,
                house: HouseId(0),
                facing: 0,
                health_override: Some(5),
            },
        ],
        ..InitialScene::default()
    };
    let setup = vec![Command::Spawn {
        template: marker,
        house: HouseId(0),
        position: position(cell(0, 4)),
    }];
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(ids.len(), 2); // Six damage kills the five-HP unit during OnSpawn.
    assert_eq!(sim.template(ids[0]), Some(marker));
    assert_eq!(sim.template(ids[1]), Some(wall));
    assert_eq!(sim.health(ids[1]), Some((7, 10)));
    assert_eq!(sim.facing(ids[1]), Some(16384));
    assert_eq!(sim.is_blueprint_pending(ids[1]), Some(false));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), hits), Some(1));
    let blocked = Command::Spawn {
        template: marker,
        house: HouseId(0),
        position: position(cell(2, 1)),
    };
    assert!(matches!(
        sim.step(&[blocked]),
        Err(StepError::InvalidPosition)
    ));
}

#[test]
fn plain_health_override_emits_no_damage_and_resource_replacement_accepts_empty() {
    let compiled = compile_ini("initial.ini", INI).unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let scene = InitialScene {
        replace_resource_cells: vec![TileResourceId(0)],
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: cell(1, 1),
            template: wall,
            house: HouseId(0),
            facing: 99,
            health_override: Some(4),
        }],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((4, 10)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), hits), Some(0));
    assert_eq!(sim.tile_resource(cell(0, 0), TileResourceId(0)), None);
}

#[test]
fn typed_scene_rejects_overlapping_footprints_and_bad_inputs() {
    let compiled = compile_ini("initial.ini", INI).unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let spawn = InitialEntitySpawn {
        surface_id: 0,
        cell: cell(1, 1),
        template: wall,
        house: HouseId(0),
        facing: 0,
        health_override: Some(10),
    };
    let mut scene = InitialScene {
        spawns: vec![
            spawn,
            InitialEntitySpawn {
                cell: cell(2, 1),
                ..spawn
            },
        ],
        ..InitialScene::default()
    };
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &[]),
        Err(SceneInitError::Spawn {
            index: 1,
            problem: SceneProblem::InvalidFootprint(_)
        })
    ));
    scene.spawns.truncate(1);
    scene.spawns[0].health_override = Some(11);
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &[]),
        Err(SceneInitError::Spawn {
            index: 0,
            problem: SceneProblem::InvalidHealth(_, 11)
        })
    ));
    scene.spawns.clear();
    scene.resources.push(InitialTileResource {
        cell: cell(0, 0),
        resource: TileResourceId(0),
        amount: 1,
    });
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]),
        Err(SceneInitError::Resource {
            index: 0,
            problem: SceneProblem::DuplicateResource(_, _)
        })
    ));
}

#[test]
fn setup_and_scene_conflicts_report_the_scene_index() {
    let compiled = compile_ini("initial.ini", INI).unwrap();
    let marker = compiled.symbols.template("Marker").unwrap();
    let spawn = InitialEntitySpawn {
        surface_id: 0,
        cell: cell(1, 1),
        template: marker,
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn],
        ..InitialScene::default()
    };
    let setup = vec![Command::Spawn {
        template: marker,
        house: HouseId(0),
        position: position(spawn.cell),
    }];
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &setup),
        Err(SceneInitError::Spawn {
            index: 0,
            problem: SceneProblem::Commit(StepError::InvalidPosition)
        })
    ));
    let too_many = InitialScene {
        spawns: vec![spawn; MAX_ENTITIES + 1],
        ..InitialScene::default()
    };
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules, houses(), map(), &too_many, &[]),
        Err(SceneInitError::Spawn {
            index: MAX_ENTITIES,
            problem: SceneProblem::EntityCapacity
        })
    ));
}

#[test]
fn stationary_aircraft_preserves_initial_heading_and_does_not_claim_ground() {
    let ini = "[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n[Entity:Plane]\nLocomotor=Air\n[Entity:Ground]\n";
    let compiled = compile_ini("initial-air.ini", ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let ground = compiled.symbols.template("Ground").unwrap();
    let spawn = |template, facing| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(1, 1),
        template,
        house: HouseId(0),
        facing,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(plane, 16384), spawn(ground, 0)],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let entity = sim
        .entities()
        .find(|id| sim.template(*id) == Some(plane))
        .unwrap();
    assert_eq!(sim.facing(entity), Some(16384));
    sim.step(&[]).unwrap();
    assert_eq!(sim.facing(entity), Some(16384));
}

#[test]
fn stationary_aircraft_keeps_diagonal_and_arbitrary_scene_headings() {
    let ini = "[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n[Entity:Plane]\nLocomotor=Air\n";
    let compiled = compile_ini("initial-air-headings.ini", ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    for facing in [8192_u16, 12345, 40000, 60000] {
        let scene = InitialScene {
            spawns: vec![InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 1),
                template: plane,
                house: HouseId(0),
                facing,
                health_override: None,
            }],
            ..InitialScene::default()
        };
        let sim =
            Sim::try_start_on_map(compiled.rules.clone(), houses(), map(), &scene, &[]).unwrap();
        let entity = sim.entities().next().unwrap();
        let actual = sim.facing(entity).unwrap();
        let error = (actual.wrapping_sub(facing) as i16).unsigned_abs();
        assert!(error <= 8, "initial heading {facing}, observed {actual}");
    }
}

#[test]
fn aircraft_initialization_preserves_world_relative_launch_velocity() {
    let ini = "[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0.390625\nPreferredHeight=2\nLiftRate=0.5\nLaunchVelocity=Vector3(0.25,0,0)\n[Entity:Plane]\nLocomotor=Air\n";
    let compiled = compile_ini("initial-air-moving.ini", ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: cell(1, 1),
            template: plane,
            house: HouseId(0),
            facing: 16384,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let entity = sim.entities().next().unwrap();
    let moved = sim.position(entity).unwrap();
    assert!(moved.x > position(cell(1, 1)).x);
    assert_eq!(moved.y, position(cell(1, 1)).y);
    assert_eq!(sim.facing(entity), Some(0));
}

#[test]
fn resource_quota_counts_retained_and_replacement_entries() {
    let compiled = compile_ini("initial.ini", INI).unwrap();
    let large = Arc::new(
        StaticMap::from_cells(
            (0..256)
                .flat_map(|y| {
                    (0..257).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let resources = (0..=MAX_ACTIVE_TILE_RESOURCES)
        .map(|n| InitialTileResource {
            cell: cell((n % 257) as i32, (n / 257) as i32),
            resource: TileResourceId(0),
            amount: 1,
        })
        .collect();
    let scene = InitialScene {
        replace_resource_cells: vec![TileResourceId(0)],
        resources,
        ..InitialScene::default()
    };
    assert!(matches!(
        Sim::try_start_on_map(compiled.rules, houses(), large, &scene, &[]),
        Err(SceneInitError::Resource {
            index: MAX_ACTIVE_TILE_RESOURCES,
            problem: SceneProblem::ResourceCapacity
        })
    ));
}

#[test]
fn map_and_player_walls_share_the_placed_blueprint_template() {
    let ini = "[Entity:Wall]\nBlueprint=yes\nFootprint=Rect(2,1)\nAbilities=Place\n\
[Ability:Place]\nTriggerMode=Active\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Placement\n\
[Effect:Placement]\nOp=Eff_PlaceBlueprintAt(Self,TargetCell)\n";
    let compiled = compile_ini("map-player-wall.ini", ini).unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let place = compiled.symbols.ability("Place").unwrap();
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: cell(1, 1),
            template: wall,
            house: HouseId(0),
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let setup = [Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(cell(0, 4)),
    }];
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (blueprint, map_wall) = (ids[0], ids[1]);
    assert_eq!(sim.template(blueprint), Some(wall));
    assert_eq!(sim.template(map_wall), Some(wall));
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(true));
    assert_eq!(sim.is_blueprint_pending(map_wall), Some(false));
    assert!(
        !sim.preview_blueprint_at(HouseId(0), blueprint, cell(1, 1))
            .unwrap()
            .valid
    );
    assert!(
        sim.preview_blueprint_at(HouseId(0), blueprint, cell(3, 3))
            .unwrap()
            .valid
    );
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: blueprint.into(),
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(blueprint)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: blueprint.into(),
        cast,
        target: AbilityTarget::Cell(cell(3, 3)),
    }])
    .unwrap();
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(false));
    assert_eq!(sim.position(blueprint), Some(position(cell(3, 3))));
}

#[test]
fn initial_host_heading_rotates_an_on_spawn_attachment() {
    let ini = "[Entity:Host]\nContainer.Capacity=1\n\
[Entity:Child]\nAttachment.Offset=Offset3(1,0,0)\nEvents=Attach\n\
[SearchArea:FindHost]\nRadius=2\nMaxTargets=1\nIndexTag=Host\n\
[Event:Attach]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,FindHost,Mount)\n\
[Effect:Mount]\nOp=Eff_AttachEntity(Self,Target)\n";
    let compiled = compile_ini("initial-attachment.ini", ini).unwrap();
    let host = compiled.symbols.template("Host").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(2, 2),
                template: host,
                house: HouseId(0),
                facing: 16384,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 2),
                template: child,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let attached = sim
        .entities()
        .find(|id| sim.template(*id) == Some(child))
        .unwrap();
    assert_eq!(sim.facing(attached), Some(16384));
    assert_eq!(sim.position(attached), Some(position(cell(2, 3))));
}

#[test]
fn explicit_surface_move_reaches_same_layer_destination() {
    let compiled = compile_ini("layers.ini", LAYER_RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: cell(1, 1),
            template: unit,
            house: HouseId(0),
            surface_id: 7,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(), &scene, &[]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(7),
            cell: cell(3, 1),
        },
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(id), Some(position(cell(3, 1))));
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
}
