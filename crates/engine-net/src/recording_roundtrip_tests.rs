// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::TileResourceId;
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, InitialTileResource, Position,
    ScopeTarget, Sim,
};

use super::{Replay, ReplayError, ReplayWorld};

fn synthetic_map(altered: bool) -> StaticMap {
    let cells = (-10..55)
        .flat_map(|y| {
            (-10..55).map(move |x| {
                let blocked = (x == 9 && y < 1) || (x == -10 && y == -10 && altered);
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        blocked,
                        height: 0,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    StaticMap::from_cells(cells).unwrap()
}

static NEXT_RECORDING: AtomicUsize = AtomicUsize::new(0);

fn recording_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "vera-atomic-replay-{}-{}",
        std::process::id(),
        NEXT_RECORDING.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn surface_spawn_and_initial_scene_round_trip_from_disk() {
    let compiled = compile_ini("layers.ini", "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n[Entity:Unit]\n").unwrap();
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let template = compiled.symbols.template("Unit").unwrap();
    let scene = InitialScene {
        spawns: vec![InitialEntitySpawn {
            cell: CellCoord { x: 1, y: 0 },
            template,
            house: HouseId(0),
            surface_id: 7,
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let setup = vec![Command::SpawnOnSurface {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1_i64 << 31),
            y: SimFixed::from_bits(1_i64 << 31),
        },
        surface_id: 7,
    }];
    let mut sim = Sim::try_start_on_map(
        compiled.rules.clone(),
        houses.clone(),
        Arc::clone(&map),
        &scene,
        &setup,
    )
    .unwrap();
    let mut recorder = super::Recorder::new_with_scene(
        &compiled.rules,
        Arc::clone(&map),
        houses,
        scene.clone(),
        setup.clone(),
    )
    .unwrap();
    recorder.step(&mut sim, &[]).unwrap();
    let path = recording_path();
    recorder.finish().unwrap().write_file(&path).unwrap();
    let saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(saved.world.as_ref().unwrap().scene, scene);
    assert_eq!(saved.input.setup, setup);
    assert_eq!(
        saved
            .verify_on_map(compiled.rules, map)
            .unwrap()
            .last()
            .copied(),
        Some(sim.state_hash())
    );
}

#[test]
fn room_fog_mode_round_trip_rejects_invalid_modes_and_diverges_on_tampering() {
    use engine_schema::FogMode;
    let rules = compile_ini(
        "visibility.ini",
        "[FogOfWar]\nEnabled=yes\nMode=ShroudOnly\n",
    )
    .unwrap()
    .rules;
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    for mode in [
        None,
        Some(FogMode::ShroudOnly),
        Some(FogMode::ShroudAndFog),
        Some(FogMode::FogOnly),
    ] {
        let scene = InitialScene {
            fog_mode: mode,
            ..Default::default()
        };
        let mut sim =
            Sim::try_start_on_map(rules.clone(), houses.clone(), Arc::clone(&map), &scene, &[])
                .unwrap();
        assert_eq!(sim.fog_mode(), mode.or(Some(FogMode::ShroudOnly)));
        let mut recorder = super::Recorder::new_with_scene(
            &rules,
            Arc::clone(&map),
            houses.clone(),
            scene.clone(),
            vec![],
        )
        .unwrap();
        let mut owned = super::RecordedSim::new(
            Sim::try_start_on_map(rules.clone(), houses.clone(), Arc::clone(&map), &scene, &[])
                .unwrap(),
        );
        owned.attach(recorder.clone()).unwrap();
        owned.record_step(&[], false).unwrap();
        let snapshot = owned.snapshot_recording().unwrap();
        assert_eq!(snapshot.frame_count(), 1);
        assert_eq!(
            snapshot
                .verify_on_map(rules.clone(), Arc::clone(&map))
                .unwrap(),
            vec![owned.state_hash()]
        );
        owned.record_step(&[], true).unwrap();
        owned.record_step(&[], false).unwrap();
        let complete = owned.finish_recording().unwrap();
        assert_eq!(complete.frame_count(), 3);
        assert_eq!(
            complete
                .verify_on_map(rules.clone(), Arc::clone(&map))
                .unwrap()
                .last(),
            Some(&owned.state_hash())
        );
        recorder.step(&mut sim, &[]).unwrap();
        let path = recording_path();
        recorder.finish().unwrap().write_file(&path).unwrap();
        let mut loaded = Replay::read_file(&path).unwrap();
        assert_eq!(loaded.world.as_ref().unwrap().scene, scene);
        assert_eq!(
            loaded
                .verify_on_map(rules.clone(), Arc::clone(&map))
                .unwrap(),
            vec![sim.state_hash()]
        );
        loaded.world.as_mut().unwrap().scene.fog_mode = if mode == Some(FogMode::ShroudAndFog) {
            None
        } else {
            Some(FogMode::ShroudAndFog)
        };
        assert!(matches!(
            loaded.verify_on_map(rules.clone(), Arc::clone(&map)),
            Err(ReplayError::Diverged { frame: 1, .. })
        ));
        let mut bytes = fs::read(&path).unwrap();
        let scene_offset = b"VAREPL\0".len() + 2 * 8 + 4 + 8 * houses.len();
        bytes[scene_offset] = u8::MAX;
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            Replay::read_file(&path).unwrap_err().to_string(),
            "invalid scene fog mode"
        );
        fs::remove_file(path).unwrap();
    }
    let disabled = compile_ini("no-fog.ini", "[FogOfWar]\nEnabled=no\n")
        .unwrap()
        .rules;
    let scene = InitialScene {
        fog_mode: Some(FogMode::ShroudOnly),
        ..Default::default()
    };
    assert!(matches!(
        Sim::try_start_on_map(disabled, houses, map, &scene, &[]),
        Err(engine_sim::SceneInitError::Rules(_))
    ));
}

#[test]
fn scene_round_trip_and_changed_initial_health_diverges() {
    let compiled = compile_ini("scene.ini", "[Entity:Wall]\nVitality.MaxHP=10\nBlueprint=yes\nFootprint=Rect(1,1)\n[TileResource:Ore]\nCapacity=10\nInterval=100\nCells=Cell(0,0,1)\n").unwrap();
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let scene = InitialScene {
        fog_mode: None,
        replace_resource_cells: vec![TileResourceId(0)],
        resources: vec![InitialTileResource {
            cell: CellCoord { x: 1, y: 1 },
            resource: TileResourceId(0),
            amount: 3,
        }],
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: CellCoord { x: 3, y: 3 },
            template: compiled.symbols.template("Wall").unwrap(),
            house: HouseId(0),
            facing: 16384,
            health_override: Some(4),
        }],
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules.clone(),
        houses.clone(),
        Arc::clone(&map),
        &scene,
        &[],
    )
    .unwrap();
    let mut recorder = super::Recorder::new_with_scene(
        &compiled.rules,
        Arc::clone(&map),
        houses,
        scene.clone(),
        vec![],
    )
    .unwrap();
    recorder.step(&mut sim, &[]).unwrap();
    recorder.step(&mut sim, &[]).unwrap();
    let replay = recorder.finish().unwrap();
    let path = recording_path();
    replay.write_file(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..7], b"VAREPL\0");
    let mut saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(saved.world.as_ref().unwrap().scene, scene);
    assert_eq!(
        saved
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        2
    );
    saved.world.as_mut().unwrap().scene.spawns[0].health_override = Some(5);
    assert!(matches!(
        saved.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}

#[test]
fn batched_events_round_trip_through_recording_and_report_first_changed_frame() {
    let ini = "\
[Tag:Gate]
[Tag:Ready]
[Counter:Progress]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Drone]
Events=Grow,Rebate,Mark
[Event:Grow]
Event=OnSpawn
Condition=Cond_HasTag(Self,Gate,false)
Effect=Eff_SetTag(Self,Gate,true),Eff_AddCounter(Self,Progress,3)
[Event:Rebate]
Event=OnSpawn
Condition=Cond_HasTag(Self,Gate,false)
Effect=Eff_AddCounter(Self,Progress,-1)
[Event:Mark]
Event=OnCounterChanged(Progress)
Condition=Cond_ValueGTE(Counter(Self,Progress),3)
Effect=Eff_SetTag(Self,Ready,true)
";
    let compiled = compile_ini("event-replay.ini", ini).unwrap();
    let rules = compiled.rules;
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let center = SimFixed::from_bits((1 << 32) + (1 << 31));
    let spawn = Command::Spawn {
        template: compiled.symbols.template("Drone").unwrap(),
        house: HouseId(0),
        position: Position {
            x: center,
            y: center,
        },
    };
    let counter = compiled.symbols.counter("Progress").unwrap();
    let ready = compiled.symbols.tag("Ready").unwrap();
    let setup = vec![spawn.clone()];
    let mut sim = Sim::try_new_on_map(rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let first = sim.entities().next().unwrap();
    let mut frames = vec![vec![], vec![Command::Despawn { entity: first }, spawn]];
    let mut expected = Vec::new();
    for frame in &frames {
        sim.step(frame).unwrap();
        expected.push(sim.state_hash());
    }
    let replacement = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(replacement);
    assert_ne!(replacement, first);
    assert!(!sim.is_alive(first));
    assert_eq!(sim.counter(target, counter), Some(2));
    assert!(!sim.has_tag(target, ready));

    frames.push(vec![Command::AddCounter {
        target,
        counter,
        delta: 1,
    }]);
    sim.step(&frames[2]).unwrap();
    assert!(sim.has_tag(target, ready));
    expected.push(sim.state_hash());

    let mut replay = Replay::new(&rules, 1, setup, frames);
    replay.world = Some(ReplayWorld {
        map_fingerprint: map.fingerprint(),
        houses,
        scene: InitialScene::default(),
        expected: expected.clone(),
    });
    let path = recording_path();
    replay.write_file(&path).unwrap();
    let mut saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        saved
            .verify_on_map(rules.clone(), Arc::clone(&map))
            .unwrap(),
        expected
    );

    let Command::AddCounter { delta, .. } = &mut saved.frame_commands_mut(2).unwrap()[0] else {
        panic!("expected a counter command");
    };
    *delta = -1;
    assert!(matches!(
        saved.verify_on_map(rules, map),
        Err(ReplayError::Diverged { frame: 3, .. })
    ));
}

#[test]
fn historical_input_reports_divergence_if_it_depends_on_unbounded_formation_fallback() {
    let compiled = compile_ini(
        "legacy.ini",
        "[Locomotor:Ground]\nMode=Ground\n[Entity:Scout]\nLocomotor=Ground\n",
    )
    .unwrap();
    let origin = CellCoord { x: 0, y: 0 };
    let opposite = CellCoord { x: 511, y: 511 };
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(StaticMap::from_cells(vec![(origin, ground), (opposite, ground)]).unwrap());
    let houses = (0..2)
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect::<Vec<_>>();
    let template = compiled.symbols.template("Scout").unwrap();
    let center = |axis| SimFixed::from_bits((i64::from(axis) << 32) + (1 << 31));
    let spawn = |house, cell: CellCoord| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: center(cell.x),
            y: center(cell.y),
        },
    };
    let setup = vec![spawn(0, origin), spawn(1, opposite)];
    let mut simulation =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    simulation.step(&setup).unwrap();
    let entity = simulation.entities().next().unwrap();
    let movement = |target| Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target,
        append: false,
    };

    // The old unbounded scan found only the issuing unit's own origin. The
    // resulting order is identical to moving directly to that origin.
    simulation.step(&[movement(origin)]).unwrap();
    let mut replay = Replay::new(&compiled.rules, 2, setup, vec![vec![movement(opposite)]]);
    replay.world = Some(ReplayWorld {
        map_fingerprint: map.fingerprint(),
        houses,
        scene: InitialScene::default(),
        expected: vec![simulation.state_hash()],
    });
    assert!(matches!(
        replay.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}

#[test]
fn threat_avoidance_order_replay_round_trips_and_detects_changed_coefficient() {
    let compiled = compile_ini(
        "threat-replay.ini",
        "[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Unit]\nLocomotor=Drive\n",
    )
    .unwrap();
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let setup = vec![Command::Spawn {
        template: compiled.symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }];
    let mut sim =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let id = sim.entities().next().unwrap();
    let frames = vec![
        vec![Command::MoveWithThreatAvoidance {
            house: HouseId(0),
            entities: vec![id],
            target: CellCoord { x: 6, y: 0 },
            append: false,
            attack_move: false,
            coefficient: std::num::NonZeroU32::new(7).unwrap(),
        }],
        vec![],
        vec![],
    ];
    let expected: Vec<_> = frames
        .iter()
        .map(|commands| {
            sim.step(commands).unwrap();
            sim.state_hash()
        })
        .collect();
    let mut replay = Replay::new(&compiled.rules, 1, setup, frames);
    replay.world = Some(ReplayWorld {
        map_fingerprint: map.fingerprint(),
        houses,
        scene: InitialScene::default(),
        expected: expected.clone(),
    });
    let path = recording_path();
    replay.write_file(&path).unwrap();
    assert_eq!(&fs::read(&path).unwrap()[..7], b"VAREPL\0");
    let mut saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        saved
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap(),
        expected
    );
    let Command::MoveWithThreatAvoidance { coefficient, .. } =
        &mut saved.frame_commands_mut(0).unwrap()[0]
    else {
        panic!("expected threat-aware move")
    };
    *coefficient = std::num::NonZeroU32::new(8).unwrap();
    assert!(matches!(
        saved.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}

#[test]
fn layered_move_and_surface_events_round_trip_with_each_frame_hash() {
    let ini = "\
[SurfaceSpan:Gate]\nSurfaceId=7\nFrom=1,0\nTo=1,0\nHeight=0\nLandType=Clear\n\
[SurfaceSpan:Arrival]\nSurfaceId=7\nFrom=2,0\nTo=2,0\nHeight=0\nLandType=Clear\n\
[SurfaceLink:Tunnel]\nFrom=0,0,0\nTo=2,0,7\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Drive\n\
[Entity:Clock]\nOccupiesCell=no\nEvents=Arm,Close,Open\n\
[Counter:Changes]\nScope=House\nMin=0\nMax=2\nInitial=0\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Close,2),Eff_SignalAfter(Self,Open,7)\n\
[Event:Close]\nEvent=OnCustomSignal(Close)\nEffect=Eff_SetSurfaceSpan(Gate,false,Reject),Eff_AddCounter(OwnerHouse,Changes,1)\n\
[Event:Open]\nEvent=OnCustomSignal(Open)\nEffect=Eff_SetSurfaceSpan(Gate,true,Reject),Eff_AddCounter(OwnerHouse,Changes,1)\n";
    let compiled = compile_ini("layered-replay.ini", ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let clock = compiled.symbols.template("Clock").unwrap();
    let changes = compiled.symbols.counter("Changes").unwrap();
    let spawn = |template, x| InitialEntitySpawn {
        cell: CellCoord { x, y: 0 },
        template,
        house: HouseId(0),
        surface_id: 0,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(mover, 0), spawn(clock, 4)],
        ..InitialScene::default()
    };
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut sim = Sim::try_start_on_map(
        compiled.rules.clone(),
        houses.clone(),
        Arc::clone(&map),
        &scene,
        &[],
    )
    .unwrap();
    let entity = sim
        .entities()
        .find(|&id| sim.template(id) == Some(mover))
        .unwrap();
    let command = Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![entity],
        target: engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(7),
            cell: CellCoord { x: 2, y: 0 },
        },
        append: false,
    };
    let mut recorder =
        super::Recorder::new_with_scene(&compiled.rules, Arc::clone(&map), houses, scene, vec![])
            .unwrap();
    let mut expected = Vec::new();
    for frame in 0..15 {
        let commands = if frame == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        recorder.step(&mut sim, commands).unwrap();
        expected.push(sim.state_hash());
    }
    assert_eq!(sim.spatial_pose(entity).unwrap().surface_id, 7);
    assert_eq!(
        sim.position(entity).unwrap().cell_floor(),
        CellCoord { x: 2, y: 0 }
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), changes),
        Some(2)
    );
    let path = recording_path();
    recorder.finish().unwrap().write_file(&path).unwrap();
    let saved = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(saved.input.frames[0], [command]);
    assert_eq!(saved.verify_on_map(compiled.rules, map).unwrap(), expected);
}

#[test]
fn owned_recording_rechecks_replaced_state_even_at_the_same_frame() {
    let compiled = compile_ini("record.ini", "[FogOfWar]\nEnabled=yes\n[Entity:Unit]\n").unwrap();
    let map = Arc::new(synthetic_map(false));
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let start = || {
        Sim::try_start_on_map(
            compiled.rules.clone(),
            houses.clone(),
            Arc::clone(&map),
            &InitialScene::default(),
            &[],
        )
        .unwrap()
    };
    let mut session = super::RecordedSim::new(start());
    let recorder =
        super::Recorder::new(&compiled.rules, Arc::clone(&map), houses.clone(), vec![]).unwrap();
    session.attach(recorder).unwrap();
    session.record_step(&[], false).unwrap();
    session.record_step(&[], true).unwrap();
    let mut other = start();
    other
        .step(&[Command::Spawn {
            house: HouseId(0),
            template: compiled.symbols.template("Unit").unwrap(),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
    other.step(&[]).unwrap();
    assert_eq!(session.frame(), other.frame());
    assert_ne!(session.state_hash(), other.state_hash());
    std::mem::swap(&mut *session, &mut other);
    assert_eq!(
        session.record_step(&[], false).err().unwrap().kind(),
        std::io::ErrorKind::InvalidInput
    );
    std::mem::swap(&mut *session, &mut other);
    session.record_step(&[], false).unwrap();
    let replay = session.finish_recording().unwrap();
    assert_eq!(replay.input.frames.len(), 3);
    assert_eq!(
        replay.verify_on_map(compiled.rules, map).unwrap().last(),
        Some(&session.state_hash())
    );
}
