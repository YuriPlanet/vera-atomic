// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure INI checks of actual threat-aware ground movement and worker parity.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn trace(coefficient: u32, workers: usize, topology: bool) -> (Vec<u64>, bool, bool, usize, usize) {
    let surface = if topology {
        "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=14,0\nTo=14,0\nHeight=1\nLandType=Clear\n"
    } else {
        ""
    };
    let ini = format!(
        "\
{surface}[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Ground\nThreatAvoidanceCoefficient={coefficient}\n\
[Entity:Tower]\nOccupiesCell=no\nThreat.Strength=100\nThreat.Range=0\n"
    );
    let compiled = compile_ini("threat-movement.ini", &ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let tower = compiled.symbols.template("Tower").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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
    let scene = InitialScene {
        spawns: vec![
            spawn(mover, HouseId(0), cell(1, 5)),
            spawn(mover, HouseId(0), cell(1, 6)),
            spawn(tower, HouseId(1), cell(6, 6)),
        ],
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
    let movers: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(mover))
        .collect();
    let targets = [cell(14, 5), cell(14, 6)];
    let commands: Vec<_> = movers
        .iter()
        .zip(targets)
        .map(|(&id, target)| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target,
            append: false,
        })
        .collect();
    let mut hashes = Vec::new();
    let mut entered = false;
    let mut peak = 0;
    let mut corridors = 0;
    for tick in 0..80 {
        sim.step(if tick == 0 { &commands } else { &[] }).unwrap();
        hashes.push(sim.state_hash());
        peak = peak.max(sim.movement_work().search_batch_peak);
        corridors += sim.movement_work().corridor_searches;
        entered |= movers.iter().any(|&id| {
            let p = sim.position(id).unwrap().cell_floor();
            (4..8).contains(&p.x) && (4..8).contains(&p.y)
        });
    }
    let arrived = movers
        .iter()
        .zip(targets)
        .all(|(&id, target)| sim.position(id).unwrap().cell_floor() == target);
    (hashes, entered, arrived, peak, corridors)
}

#[test]
fn ini_threat_changes_route_and_is_worker_count_deterministic() {
    for topology in [false, true] {
        let baseline = trace(0, 1, topology);
        assert!(
            baseline.1,
            "zero coefficient should traverse the uncongested threatened region"
        );
        assert!(baseline.2);
        let serial = trace(1, 1, topology);
        let parallel = trace(1, 4, topology);
        assert!(
            !serial.1,
            "enabled threat should route around the source region; topology={topology}"
        );
        assert!(serial.2);
        assert!(serial.4 > 0, "must exercise the real weighted corridor");
        assert!(parallel.3 >= 2, "must exercise a shared multi-job batch");
        assert_eq!(serial.0, parallel.0, "worker count changes a frame hash");
    }
}

fn interleaved_batches(coefficient: u32, workers: usize) -> (Vec<u64>, usize, usize) {
    let ini = format!(
        "\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.25\n\
[Locomotor:Warp]\nMode=Teleport\n\
[Entity:Walker]\nLocomotor=Ground\nThreatAvoidanceCoefficient={coefficient}\n\
[Entity:Warper]\nLocomotor=Warp\n\
[Entity:Tower]\nOccupiesCell=no\nThreat.Strength=10\nThreat.Range=0\n"
    );
    let compiled = compile_ini("interleaved-threat.ini", &ini).unwrap();
    let walker = compiled.symbols.template("Walker").unwrap();
    let warper = compiled.symbols.template("Warper").unwrap();
    let tower = compiled.symbols.template("Tower").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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
    let scene = InitialScene {
        spawns: vec![
            spawn(walker, HouseId(0), cell(1, 1)),
            spawn(warper, HouseId(0), cell(1, 3)),
            spawn(walker, HouseId(0), cell(1, 5)),
            spawn(warper, HouseId(0), cell(1, 7)),
            spawn(walker, HouseId(0), cell(1, 9)),
            spawn(tower, HouseId(1), cell(8, 6)),
        ],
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
    let ids: Vec<_> = sim.entities().collect();
    let commands: Vec<_> = ids[..5]
        .iter()
        .enumerate()
        .map(|(i, &id)| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(14, 1 + i as i32 * 2),
            append: false,
        })
        .collect();
    let mut hashes = Vec::new();
    let mut first_batches = 0;
    let mut first_builds = 0;
    for tick in 0..24 {
        sim.step(if tick == 0 { &commands } else { &[] }).unwrap();
        let work = sim.movement_work();
        if tick == 0 {
            first_batches = work.search_batches;
            first_builds = work.threat_snapshot_builds;
        }
        assert!(
            work.threat_snapshot_builds <= 1,
            "one snapshot at most per ground stage"
        );
        hashes.push(sim.state_hash());
    }
    (hashes, first_batches, first_builds)
}

#[test]
fn interleaved_teleports_share_one_lazy_threat_snapshot_per_stage() {
    let zero = interleaved_batches(0, 1);
    assert!(zero.1 >= 3, "teleports must cause distinct search batches");
    assert_eq!(
        zero.2, 0,
        "disabled coefficients must not build a threat grid"
    );
    let serial = interleaved_batches(1, 1);
    let parallel = interleaved_batches(1, 4);
    assert!(
        serial.1 >= 3,
        "teleports must cause distinct search batches"
    );
    assert_eq!(serial.2, 1);
    assert_eq!(serial.0, parallel.0);
}
