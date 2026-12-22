// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Independent one-cell sidesteps on a full 32-player, 20,000-unit map.

use super::{FRAMES, MAX_ENTITIES, MAX_PLAYERS, PER_HOUSE, center, offset, spawn, write_hashes};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Sim};
use std::{error::Error, io, path::Path, sync::Arc, time::Instant};

const LANES: usize = 16;
const RULES: &str =
    "[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1.5625\n[Entity:Unit]\nLocomotor=Track\n";

pub(super) fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    let compiled = compile_ini("scale-yielding.ini", RULES)
        .map_err(|errors| io::Error::other(format!("yielding rules: {errors:?}")))?;
    let template = compiled.symbols.template("Unit").unwrap();
    let rules_hash = compiled.rules.fingerprint();
    let map = Arc::new(StaticMap::from_cells(
        (-128_i32..128)
            .flat_map(|y| {
                (-128_i32..128).map(move |x| {
                    let local_x = (x + 128) % 32;
                    let local_y = (y + 128) % 64;
                    // Each horizontal lane has one dead-end pocket, so neither
                    // pathfinding nor sidesteps can enter an adjacent lane.
                    let mut edges = if local_y >= 32 && local_y % 2 == 0 {
                        if local_x == 3 { 7 } else { 5 }
                    } else if local_y >= 33 && local_x == 3 {
                        8
                    } else {
                        15
                    };
                    if local_y >= 32 && local_x == 0 {
                        edges &= !4;
                    }
                    if local_y >= 32 && local_x == 31 {
                        edges &= !1;
                    }
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges,
                        },
                    )
                })
            })
            .collect(),
    )?);
    let houses: Vec<_> = (0..MAX_PLAYERS)
        .map(|house| HouseSetup {
            side: house % 2,
            alliance: house,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, Arc::clone(&map))
        .map_err(|error| io::Error::other(format!("yielding initialization: {error:?}")))?;
    let mut setup = Vec::with_capacity(MAX_ENTITIES);
    for house in 0..MAX_PLAYERS as usize {
        for lane in 0..LANES {
            let y = 32 + 2 * lane as i32;
            setup.push(spawn(template, house, offset(house, 2, y)));
            setup.push(spawn(template, house, offset(house, 3, y)));
        }
        for i in 0..(PER_HOUSE - 2 * LANES) {
            setup.push(spawn(
                template,
                house,
                offset(house, 4 + (i % 25) as i32, 2 + (i / 25) as i32),
            ));
        }
    }
    assert_eq!(setup.len(), MAX_ENTITIES);
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("yielding setup: {error:?}")))?;
    let mut movers = Vec::with_capacity(LANES * MAX_PLAYERS as usize);
    let mut blockers = Vec::with_capacity(LANES * MAX_PLAYERS as usize);
    for entity in sim.entities() {
        let house = sim.owner(entity).unwrap().0 as usize;
        let cell = sim.position(entity).unwrap().cell_floor();
        let origin = offset(house, 0, 0);
        let (x, y) = (cell.x - origin.x, cell.y - origin.y);
        if y >= 32 && y % 2 == 0 {
            match x {
                2 => movers.push((entity, house, y)),
                3 => blockers.push((entity, house, y)),
                _ => {}
            }
        }
    }
    let expected = LANES * MAX_PLAYERS as usize;
    assert_eq!(movers.len(), expected);
    assert_eq!(blockers.len(), expected);
    let orders: Vec<_> = movers
        .iter()
        .map(|&(entity, house, y)| Command::Move {
            house: HouseId(house as u32),
            entities: vec![entity],
            target: offset(house, 5, y),
            append: false,
        })
        .collect();
    let mut hashes = Vec::with_capacity(FRAMES);
    let mut times = Vec::with_capacity(FRAMES);
    let mut requests = 0;
    let mut checks = 0;
    let mut awarded = 0;
    for frame in 1..=FRAMES {
        let start = Instant::now();
        sim.step(if frame == 1 { &orders } else { &[] })
            .map_err(|error| io::Error::other(format!("yielding frame {frame}: {error:?}")))?;
        times.push(start.elapsed().as_nanos());
        hashes.push(sim.state_hash());
        let work = sim.movement_work();
        assert!(
            work.yield_candidate_checks <= 4 * work.yield_requests,
            "frame {frame}: {work:?}"
        );
        requests += work.yield_requests;
        checks += work.yield_candidate_checks;
        awarded += work.yields_awarded;
    }
    assert_eq!(sim.entities().count(), MAX_ENTITIES);
    assert_eq!(awarded, expected);
    for &(entity, house, y) in &movers {
        let cell = offset(house, 5, y);
        assert_eq!(sim.position(entity), Some(center(cell.x, cell.y)));
        assert!(sim.movement_status(entity).unwrap().arrivals > 0);
    }
    for &(entity, house, y) in &blockers {
        let cell = offset(house, 3, y + 1);
        assert_eq!(sim.position(entity), Some(center(cell.x, cell.y)));
    }
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    let nanos = |percent| times[(FRAMES * percent / 100) - 1];
    println!(
        "profile=yielding frames={FRAMES} players={MAX_PLAYERS} live={MAX_ENTITIES} map={:016x} rules={rules_hash:016x} final_hash={:016x}",
        map.fingerprint(),
        hashes[FRAMES - 1]
    );
    println!(
        "step_p50_ns={} step_p95_ns={} step_p99_ns={} yield_requests={requests} yield_candidate_checks={checks} yields_awarded={awarded} movers_arrived={expected}",
        nanos(50),
        nanos(95),
        nanos(99)
    );
    Ok(())
}
