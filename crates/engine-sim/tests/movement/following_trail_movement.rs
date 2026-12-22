// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn trace(multiplier: u32, workers: usize, mode: u8) -> (Vec<Vec<CellCoord>>, Vec<u64>, usize) {
    let surface = match mode {
        1 => "[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=14,0\nTo=14,0\nHeight=1\nLandType=Clear\n",
        2 => "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=15,8\nHeight=1\nLandType=Clear\n",
        _ => "",
    };
    let ini = format!(
        "\
{surface}[Pathfinding]\nFollowingTrailMultiplier={multiplier}\nJamLookaheadHops=10\nDiagonalStepCost=2000\nBlockedNeighborPenalty=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.125\n\
[Entity:Unit]\nLocomotor=Ground\nSubCellSlots=3\n"
    );
    let compiled = compile_ini("following-trail.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..9)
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
    let spawn = |x, y| InitialEntitySpawn {
        template: unit,
        house: HouseId(0),
        cell: cell(x, y),
        surface_id: if mode == 2 { 7 } else { 0 },
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(2, 3), spawn(2, 5), spawn(1, 3), spawn(1, 5)],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    assert!(sim.set_pathfinding_workers(workers));
    let ids: Vec<_> = sim.entities().collect();
    let command = |id, target| Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    };
    sim.step(&[command(ids[0], cell(14, 3)), command(ids[1], cell(14, 5))])
        .unwrap();
    let commands = [command(ids[2], cell(13, 3)), command(ids[3], cell(13, 5))];
    let mut positions = Vec::new();
    let mut hashes = Vec::new();
    let mut peak = 0;
    for tick in 0..140 {
        sim.step(if tick == 0 { &commands } else { &[] }).unwrap();
        peak = peak.max(sim.movement_work().search_batch_peak);
        positions.push(
            ids[2..]
                .iter()
                .map(|&id| sim.position(id).unwrap().cell_floor())
                .collect(),
        );
        hashes.push(sim.state_hash());
    }
    (positions, hashes, peak)
}

#[test]
fn ini_trails_change_actual_route_and_preserve_worker_determinism() {
    for mode in 0..=2 {
        let disabled = trace(0, 1, mode);
        let neutral = trace(1, 1, mode);
        let serial = trace(20, 1, mode);
        let parallel = trace(20, 4, mode);
        assert!(
            disabled.0.iter().all(|p| p[0].y == 3 && p[1].y == 5),
            "disabled must stay on the original lane in mode {mode}"
        );
        assert!(
            serial.0.iter().any(|p| p[0].y != 3 || p[1].y != 5),
            "enabled trail must produce a real detour in mode {mode}"
        );
        assert_eq!(disabled.0, neutral.0, "one is a neutral multiplier");
        assert_ne!(
            disabled.0, serial.0,
            "enabled trail must affect actual follower movement"
        );
        assert!(parallel.2 >= 2, "must exercise a multi-job batch");
        assert_eq!(serial.0, parallel.0);
        assert_eq!(serial.1, parallel.1, "worker count changes state hash");
        assert_eq!(serial.0.last().unwrap(), &[cell(13, 3), cell(13, 5)]);
    }
}
