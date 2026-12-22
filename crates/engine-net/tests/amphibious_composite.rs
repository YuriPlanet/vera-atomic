// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, Replay};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Layer, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn composite_ini_replays_every_frame_with_observable_results() {
    let compiled = compile_ini(
        "amphibious-composite.ini",
        include_str!("fixtures/amphibious-composite.ini"),
    )
    .unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..30)
                .flat_map(|y| {
                    (0..40).map(move |x| {
                        let land_type = if y == 2 || (y == 4 && (3..=5).contains(&x)) {
                            3
                        } else {
                            0
                        };
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type,
                                height: if (x, y) == (34, 25) { 3 } else { 0 },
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
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
        HouseSetup {
            side: 2,
            alliance: 2,
        },
    ];
    let spawn = |name, house, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, y),
    };
    let setup = vec![
        spawn("LandUnit", 0, 0, 0),
        spawn("Ship", 0, 0, 2),
        spawn("Amphib", 0, 0, 4),
        spawn("Teleporter", 0, 0, 6),
        spawn("Carrier", 0, 12, 9),
        spawn("Source", 0, 17, 9),
        spawn("Destination", 0, 27, 9),
        spawn("Airplane", 1, 12, 15),
        spawn("Source", 1, 17, 15),
        spawn("Destination", 1, 27, 15),
        spawn("Tank", 0, 0, 18),
        spawn("Soldier", 2, 2, 18),
        spawn("Tank", 0, 0, 20),
        spawn("Protected", 2, 2, 20),
        spawn("Scanner", 0, 10, 23),
        spawn("Candidate", 2, 12, 23),
        spawn("Candidate", 2, 11, 24),
        spawn("Thrown", 0, 4, 27),
        spawn("Thrower", 0, 2, 27),
        spawn("WallShooter", 0, 30, 20),
        spawn("WallTarget", 2, 38, 20),
        spawn("Wall", 2, 34, 20),
        spawn("NearbyAir", 2, 34, 21),
        spawn("CliffShooter", 0, 30, 25),
        spawn("CliffVictim", 2, 38, 25),
        spawn("Pulled", 0, 12, 27),
        spawn("Puller", 0, 10, 27),
    ];
    let mut sim =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&map)).unwrap();
    sim.step(&setup).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(ids.len() >= setup.len());
    let mut recorder = Recorder::new(&compiled.rules, Arc::clone(&map), houses, setup).unwrap();
    let orders: Vec<_> = [
        (0, 8, 0),
        (1, 8, 2),
        (2, 8, 4),
        (3, 8, 6),
        // Target the crushable cell; a farther goal can validly route around it.
        (10, 2, 18),
        (12, 5, 20),
    ]
    .into_iter()
    .map(|(i, x, y)| Command::Move {
        house: HouseId(0),
        entities: vec![ids[i]],
        target: CellCoord { x, y },
        append: false,
    })
    .collect();
    let mut hashes = Vec::new();
    let mut saw_thrown_air = false;
    let mut furthest_push = position(4, 27).x;
    let mut furthest_pull = position(12, 27).x;
    for frame in 0..600 {
        recorder
            .step(&mut sim, if frame == 0 { &orders } else { &[] })
            .unwrap();
        saw_thrown_air |= sim
            .spatial_pose(ids[17])
            .is_some_and(|pose| pose.layer == Layer::Air);
        furthest_push = furthest_push.max(sim.position(ids[17]).unwrap().x);
        furthest_pull = furthest_pull.min(sim.position(ids[25]).unwrap().x);
        hashes.push(sim.state_hash());
    }
    for (index, target) in [(0, (8, 0)), (1, (8, 2)), (2, (8, 4)), (3, (8, 6))] {
        assert_eq!(
            sim.position(ids[index]).unwrap().cell_floor(),
            CellCoord {
                x: target.0,
                y: target.1
            }
        );
    }
    assert!(!sim.is_alive(ids[11]));
    assert!(sim.is_alive(ids[13]));
    let cone = compiled.symbols.tag("MarkedCone").unwrap();
    let line = compiled.symbols.tag("MarkedLine").unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(ids[15]), cone));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[15]), line));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[16]), line));
    assert!(saw_thrown_air && sim.is_alive(ids[17]));
    assert!(sim.is_alive(ids[25]));
    assert!(furthest_push > position(4, 27).x && furthest_pull < position(12, 27).x);
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            compiled.symbols.counter("WallHits").unwrap()
        ),
        Some(1)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            compiled.symbols.counter("CliffHits").unwrap()
        ),
        Some(1)
    );
    assert_eq!(sim.health(ids[20]), Some((200, 200)));
    assert!(sim.health(ids[22]).unwrap().0 < 200);
    assert_eq!(sim.health(ids[24]), Some((200, 200)));
    let delivered = compiled.symbols.counter("Delivered").unwrap();
    for house in [HouseId(0), HouseId(1)] {
        assert!(
            sim.counter(ScopeTarget::House(house), delivered).unwrap() >= 2,
            "route did not repeat for {house:?}"
        );
    }
    assert!(sim.diagnostics().is_empty());
    let replay = recorder.finish().unwrap();
    let path = std::env::temp_dir().join(format!("vera-composite-{}.vareplay", std::process::id()));
    replay.write_file(&path).unwrap();
    let loaded = Replay::read_file(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.verify_on_map(compiled.rules, map).unwrap(), hashes);
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("amphibious-composite.vareplay");
        replay.write_file(path).unwrap();
    }
    let digest = hashes.iter().fold(0xcbf29ce484222325u64, |acc, hash| {
        (acc ^ hash).wrapping_mul(0x100000001b3)
    });
    println!("600-frame composite digest {digest:016x}");
    // Both entity-source routes and the current rule/motion encodings contribute to this digest.
    assert_eq!(digest, 0x2e00_b5cb_0e3d_bcac);
}
