// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_net::{Recorder, Replay};
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, ScopeTarget, Sim,
};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

#[test]
fn seeded_weighted_cell_contact_round_trips() {
    let ini = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Unit]\nLocomotor=Ground\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_ChooseWeighted(42,Choice(1,Seven),Choice(3,Eleven))\n\
[Effect:Seven]\nSet=PaySeven,Consume\n\
[Effect:Eleven]\nSet=PayEleven,Consume\n\
[Effect:PaySeven]\nOp=Eff_AddCounter(CasterHouse,Credits,7)\n\
[Effect:PayEleven]\nOp=Eff_AddCounter(CasterHouse,Credits,11)\n\
[Effect:Consume]\nOp=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("contact-replay.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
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
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: CellCoord { x: 0, y: 0 },
                template: unit,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: CellCoord { x: 2, y: 0 },
                template: box_type,
                house: HouseId(1),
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
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
    let box_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(box_type))
        .unwrap();
    let command = Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: CellCoord { x: 4, y: 0 },
        append: false,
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
    for frame in 0..8 {
        let commands = if frame == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        recorder.step(&mut sim, commands).unwrap();
        hashes.push(sim.state_hash());
    }
    assert!(!sim.is_alive(box_id));
    let reward = sim
        .counter(ScopeTarget::House(HouseId(0)), credits)
        .unwrap();
    assert!(reward == 7 || reward == 11);
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), credits),
        Some(0)
    );

    let path = std::env::temp_dir().join(format!(
        "vera-cell-contact-{}-{}",
        std::process::id(),
        NEXT_PATH.fetch_add(1, Ordering::Relaxed)
    ));
    recorder.finish().unwrap().write_file(&path).unwrap();
    assert_eq!(&fs::read(&path).unwrap()[..7], b"VAREPL\0");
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
    assert_eq!(
        repeated.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(reward)
    );
}
