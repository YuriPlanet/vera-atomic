// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, Replay};
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position, Sim,
    SurfaceTarget,
};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

const Q: i64 = 1_i64 << 32;

#[test]
fn recorded_surface_target_replays_without_pointer_picking() {
    let ini = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,2\nTo=4,2\nHeight=2\nLandType=Clear\n\
[SearchArea:AnyRange]\nRadius=20\n\
[Effect:Direct]\nOp=Eff_DealDamage(Target,20)\n\
[Ability:FireAny]\nSearchArea=AnyRange\nTriggerMode=Auto\nCooldown=100\n\
Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)\n\
[SearchArea:Here]\nRadius=0.05\nMaxTargets=1\n\
[Entity:Tower]\nAbilities=FireAny\n\
[Entity:Victim]\nVitality.MaxHP=100\n";
    let compiled = compile_ini("surface-replay.ini", ini).unwrap();
    let tower_template = compiled.symbols.template("Tower").unwrap();
    let victim_template = compiled.symbols.template("Victim").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            CellCoord { x, y },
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
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: CellCoord { x: 0, y: 0 },
                template: tower_template,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 7,
                cell: CellCoord { x: 2, y: 2 },
                template: victim_template,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules.clone(),
        houses.clone(),
        Arc::clone(&map),
        &scene,
        &[],
    )
    .unwrap();
    let tower = sim
        .entities()
        .find(|&id| sim.template(id) == Some(tower_template))
        .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == Some(victim_template))
        .unwrap();
    let command = Command::ForceAttack {
        house: HouseId(0),
        entities: vec![tower],
        target: AbilityTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: CellCoord { x: 2, y: 2 },
            },
            position: Position {
                x: SimFixed::from_bits(2 * Q + (1_i64 << 31)),
                y: SimFixed::from_bits(2 * Q + (1_i64 << 31)),
            },
        }),
    };
    let mut recorder = Recorder::new_with_scene(
        &compiled.rules,
        Arc::clone(&map),
        houses.clone(),
        scene.clone(),
        vec![],
    )
    .unwrap();
    let mut hashes = Vec::new();
    for frame in 0..5 {
        let commands = if frame == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        recorder.step(&mut sim, commands).unwrap();
        hashes.push(sim.state_hash());
    }
    assert_eq!(sim.health(victim), Some((80, 100)));

    let path = std::env::temp_dir().join(format!(
        "vera-surface-replay-{}-{}",
        std::process::id(),
        NEXT_PATH.fetch_add(1, Ordering::Relaxed)
    ));
    recorder.finish().unwrap().write_file(&path).unwrap();
    let replay = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(
        replay
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap(),
        hashes
    );

    let mut repeated = Sim::try_start_on_map(compiled.rules, houses, map, &scene, &[]).unwrap();
    for (frame, expected) in hashes.iter().enumerate() {
        let commands = if frame == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        repeated.step(commands).unwrap();
        assert_eq!(repeated.state_hash(), *expected);
    }
}
