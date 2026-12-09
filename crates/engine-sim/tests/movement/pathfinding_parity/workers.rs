// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Frame-level checks of the public worker-count option, including topology churn.
use std::sync::Arc;

use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position, Sim};

use super::{RULES, cell};

#[derive(Debug, PartialEq, Eq)]
struct Trace {
    hashes: Vec<u64>,
    pending: Vec<usize>,
    projection_checks: Vec<usize>,
    cache_hits: Vec<usize>,
    path_cost_checks: Vec<usize>,
    urgency: Vec<[usize; 3]>,
    batch_peak: Vec<usize>,
    parallel_batches: Vec<usize>,
}

fn trace(workers: usize) -> Trace {
    let rules = RULES.replace("[Pathfinding]", "[Pathfinding]\nUnreachableGoal=Project");
    let compiled = compile_ini("worker-parity.ini", &rules).unwrap();
    let tank = compiled.symbols.template("Tank").unwrap();
    let amphibious = compiled.symbols.template("Amphibious").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let map = StaticMap::from_cells(
        (0..64)
            .flat_map(|y| {
                (0..64).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            // A single clear island sits behind water: the
                            // ground profile accepts the raw target but its
                            // static zone differs from the starting zone.
                            land_type: if x >= 40 && (x, y) != (42, 10) { 3 } else { 0 },
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let spawn = |template, house, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template,
        house,
        facing: 0,
        health_override: None,
    };
    let mut scene = InitialScene::default();
    for y in 2..7 {
        for x in 2..10 {
            let index = scene.spawns.len();
            let template = if index % 2 == 0 { tank } else { amphibious };
            let house = if index % 4 < 2 {
                HouseId(0)
            } else {
                HouseId(1)
            };
            scene.spawns.push(spawn(template, house, x, y));
        }
    }
    // An incomplete wall forces the first non-projected jobs onto A* while
    // leaving a route around either end in the same connected terrain.
    for y in 2..18 {
        scene.spawns.push(spawn(wall, HouseId(1), 20, y));
    }
    scene.spawns.push(spawn(wall, HouseId(1), 20, 18));
    let owners: Vec<_> = scene.spawns.iter().map(|spawn| spawn.house).collect();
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
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let actors: Vec<_> = sim.entities().collect();
    assert_eq!(actors.len(), 57);
    let old_wall = actors[56];
    let before = sim.state_hash();
    assert!(sim.set_pathfinding_workers(workers));
    assert_eq!(
        sim.state_hash(),
        before,
        "worker count entered logical state"
    );
    let mut result = Trace {
        hashes: vec![before],
        pending: Vec::new(),
        projection_checks: Vec::new(),
        cache_hits: Vec::new(),
        path_cost_checks: Vec::new(),
        urgency: Vec::new(),
        batch_peak: Vec::new(),
        parallel_batches: Vec::new(),
    };
    let mut new_wall = None;
    let mut amphibious_reached_island = false;
    for frame in 1..=1200 {
        let commands = match frame {
            // The first jobs search in one ground zone; the rest request the
            // same isolated island. Forty orders exceed the 32-search limit.
            1 => actors[..40]
                .iter()
                .enumerate()
                .map(|(index, &entity)| Command::Move {
                    house: owners[index],
                    entities: vec![entity],
                    target: if index < 16 {
                        cell(30, 2 + i32::try_from(index).unwrap())
                    } else {
                        cell(42, 10)
                    },
                    append: false,
                })
                .collect(),
            20 => vec![Command::Despawn { entity: old_wall }],
            21 => vec![Command::Spawn {
                template: wall,
                house: HouseId(1),
                position: Position {
                    x: SimFixed::from_bits((20_i64 << 32) + (1_i64 << 31)),
                    y: SimFixed::from_bits((18_i64 << 32) + (1_i64 << 31)),
                },
            }],
            _ => Vec::new(),
        };
        sim.step(&commands).unwrap();
        amphibious_reached_island |= actors[16..40].iter().enumerate().any(|(index, &id)| {
            index % 2 == 1
                && sim
                    .movement_status(id)
                    .is_some_and(|status| status.arrivals > 0)
                && sim
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == cell(42, 10))
        });
        if frame == 20 {
            assert!(!sim.is_alive(old_wall));
        }
        if frame == 21 {
            let fresh = sim.entities().find(|id| !actors.contains(id)).unwrap();
            assert_ne!(fresh, old_wall);
            assert_eq!(
                fresh.to_wire() as u32,
                old_wall.to_wire() as u32,
                "expected slot reuse"
            );
            new_wall = Some(fresh);
        }
        let work = sim.movement_work();
        result.hashes.push(sim.state_hash());
        result.pending.push(work.pending);
        result.projection_checks.push(work.projection_checks);
        result.cache_hits.push(work.path_cost_cache_hits);
        result.path_cost_checks.push(work.path_cost_checks);
        result.urgency.push(work.searches_by_urgency);
        result.batch_peak.push(work.search_batch_peak);
        result.parallel_batches.push(work.search_parallel_batches);
        for (&entity, &owner) in actors[..40].iter().zip(&owners) {
            assert_eq!(sim.owner(entity), Some(owner));
        }
    }
    assert!(sim.is_alive(new_wall.unwrap()));
    assert!(
        result.pending.iter().any(|&n| n > 0),
        "no budget queue observed"
    );
    assert!(
        result.projection_checks.iter().any(|&n| n > 0),
        "no target projection observed"
    );
    assert!(
        result.cache_hits.iter().any(|&n| n > 0),
        "no per-request cache hit observed"
    );
    assert!(result.urgency.iter().any(|counts| counts[0] > 0));
    assert!(
        result
            .urgency
            .iter()
            .any(|counts| counts[1] > 0 || counts[2] > 0),
        "no later urgency observed"
    );
    if workers == 1 {
        assert!(result.parallel_batches.iter().all(|&count| count == 0));
    } else {
        assert!(
            result.batch_peak.iter().any(|&count| count >= 2),
            "no shared search batch"
        );
        assert!(
            result.parallel_batches.iter().any(|&count| count > 0),
            "no parallel batch"
        );
    }
    let projected: Vec<_> = actors[..40]
        .iter()
        .enumerate()
        .filter(|(index, _)| *index >= 16 && *index % 2 == 0)
        .filter(|(_, id)| {
            sim.movement_status(**id)
                .is_some_and(|status| status.arrivals > 0)
        })
        .map(|(index, &id)| (owners[index], sim.position(id).unwrap().cell_floor()))
        .collect();
    for (index, &(house, cell)) in projected.iter().enumerate() {
        assert!(
            projected[..index]
                .iter()
                .all(|&(peer, other)| peer != house || other != cell),
            "same-house projection overlap: {projected:?}"
        );
    }
    let mut arrivals: Vec<_> = projected.iter().map(|&(_, cell)| cell).collect();
    arrivals.sort_by_key(|cell| (cell.x, cell.y));
    arrivals.dedup();
    assert!(
        arrivals.len() >= 2,
        "no distinct projected arrivals: {arrivals:?}"
    );
    assert!(
        arrivals.iter().any(|cell| cell.x == 39),
        "no outer shore: {arrivals:?}"
    );
    assert!(
        arrivals.iter().all(|cell| {
            let distance = (42 - cell.x).abs() + (10 - cell.y).abs();
            // Revised weights and corner policy can place one of the
            // simultaneously claimed shore cells one grid step farther.
            cell.x <= 39 && (3..=9).contains(&distance)
        }),
        "projected arrivals outside the observed near-shore neighborhood: {arrivals:?}"
    );
    assert!(
        amphibious_reached_island,
        "amphibious profile did not reach the island target"
    );
    result
}

#[test]
fn worker_counts_preserve_every_frame_under_projection_and_topology_churn() {
    let single = trace(1);
    for workers in [2, 4, 8] {
        let parallel = trace(workers);
        assert_eq!(single.hashes, parallel.hashes, "worker count {workers}");
        assert_eq!(single.pending, parallel.pending, "worker count {workers}");
        assert_eq!(
            single.projection_checks, parallel.projection_checks,
            "worker count {workers}"
        );
        assert_eq!(
            single.path_cost_checks, parallel.path_cost_checks,
            "worker count {workers}"
        );
        assert_eq!(
            single.cache_hits, parallel.cache_hits,
            "worker count {workers}"
        );
        assert_eq!(single.urgency, parallel.urgency, "worker count {workers}");
    }
}
