// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn run(setting: &str, coefficient: u32, workers: usize) -> (Vec<u64>, usize, usize, bool) {
    let ini = format!(
        "\
[Pathfinding]\n{setting}\nCornerMode=Strict\nDiagonalStepCost=2000\nBlockedNeighborPenalty=0\n\
[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=31,39\nTo=31,39\nHeight=1\nLandType=Clear\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Ground\nThreatAvoidanceCoefficient={coefficient}\n\
[Entity:Wall]\n\
[Entity:Tower]\nOccupiesCell=no\nThreat.Strength=1\nThreat.Range=0\n"
    );
    let compiled = compile_ini("corridor-retry.ini", &ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let tower = compiled.symbols.template("Tower").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..40)
                .flat_map(|y| {
                    (0..32).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                land_type: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawn = |template, house, cell| InitialEntitySpawn {
        template,
        house,
        cell,
        surface_id: 0,
        facing: 0,
        health_override: None,
    };
    let mut spawns = vec![
        spawn(mover, HouseId(0), cell(1, 12)),
        spawn(tower, HouseId(1), cell(2, 1)),
    ];
    spawns.extend((0..24).map(|y| spawn(wall, HouseId(0), cell(8, y))));
    let scene = InitialScene {
        spawns,
        ..InitialScene::default()
    };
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
        &scene,
        &[],
    )
    .unwrap();
    assert!(sim.set_pathfinding_workers(workers));
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(mover))
        .unwrap();
    let command = Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: cell(30, 12),
        append: false,
    };
    let mut hashes = Vec::new();
    let mut detached = 0;
    let mut successful = 0;
    for tick in 0..100 {
        sim.step(if tick == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        })
        .unwrap();
        detached += sim.movement_work().corridor_detach_retries;
        successful += sim.movement_work().corridor_detach_successes;
        hashes.push(sim.state_hash());
    }
    (
        hashes,
        detached,
        successful,
        sim.position(id).unwrap().cell_floor() == cell(30, 12),
    )
}

#[test]
fn true_corridor_retry_detaches_a_failed_cross_chunk_edge() {
    let serial = run("CorridorRetry=yes", 1, 1);
    let parallel = run("CorridorRetry=yes", 1, 4);
    assert!(serial.1 > 0, "must observe a real failed-edge retry");
    assert!(
        serial.2 > 0,
        "the locally retried corridor must succeed before full search"
    );
    assert!(serial.3, "mover must reach the original destination");
    assert_eq!(serial.0, parallel.0);
}

#[test]
fn missing_and_disabled_corridor_retry_preserve_raw_hashes() {
    let implicit = run("", 0, 1);
    let explicit = run("CorridorRetry=no", 0, 1);
    assert_eq!(implicit.0, explicit.0);
    assert_eq!(implicit.1, 0);
    assert_eq!(explicit.1, 0);
}
