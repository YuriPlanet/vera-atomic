// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn bounded_empty_search_waits_without_signalling_and_keeps_explicit_orders() {
    for radius in [2, 3] {
        let rules = RULES.replace(
            "RouteCycle.Period=1",
            &format!(
                "RouteCycle.Period=1\nRouteCycle.SearchRadius={radius}\nRouteCycle.LoadTicks=1"
            ),
        );
        let (mut sim, s) = setup(&rules);
        let worker = sim.entities().next().unwrap();
        let source = sim.gather_resource(worker).unwrap();
        let cell = CellCoord { x: 4, y: 2 };
        if radius == 2 {
            for _ in 0..80 {
                sim.step(&[]).unwrap();
                assert!(sim.route_delivery(worker).is_none());
            }
            assert_eq!(sim.tile_resource(cell, source), Some(40));
            assert_eq!(sim.position(worker), Some(pos(1, 2)));
            sim.step(&[Command::Gather {
                house: HouseId(0),
                entities: vec![worker],
                resource: source,
                target: Some(cell),
            }])
            .unwrap();
        }
        for _ in 0..80 {
            sim.step(&[]).unwrap();
            if sim.route_delivery(worker).is_some() {
                break;
            }
        }
        let stock = s.counter("OreCargo").unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(worker), stock), Some(4));
        assert_eq!(sim.tile_resource(cell, source), Some(36));
    }
}

#[test]
fn departure_policy_changes_only_the_next_outbound_search_after_settlement() {
    for (policy, next) in [
        ("", 4),
        ("RouteCycle.RescanAfterUnload=no", 4),
        ("RouteCycle.RescanAfterUnload=yes", 7),
    ] {
        let rules = RULES
            .replace("Cells=Cell(4,2,40)", "Cells=Cell(4,2,40),Cell(7,2,40)")
            .replace(
                "RouteCycle.Period=1",
                &format!("RouteCycle.Period=1\nRouteCycle.DockOffset=Offset(-1,0)\nRouteCycle.LoadTicks=1\nRouteCycle.UnloadTicks=2\n{policy}"),
            );
        let (mut sim, s) = setup(&rules);
        let worker = sim.entities().next().unwrap();
        let ore = sim.gather_resource(worker).unwrap();
        let money = s.counter("Money").unwrap();
        let balance = |sim: &Sim| sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap();
        for _ in 0..120 {
            sim.step(&[]).unwrap();
            if balance(&sim) > 0 && sim.route_activity(worker).is_some_and(|(_, loaded)| loaded) {
                break;
            }
        }
        assert_eq!(balance(&sim), 40, "{policy}");
        assert_eq!(
            sim.position(worker).unwrap().cell_floor(),
            CellCoord { x: next, y: 2 }
        );
        assert_eq!(
            sim.tile_resource(CellCoord { x: 4, y: 2 }, ore),
            Some(if next == 4 { 35 } else { 36 })
        );
        assert_eq!(
            sim.tile_resource(CellCoord { x: 7, y: 2 }, ore),
            Some(if next == 7 { 39 } else { 40 })
        );
    }
}

#[test]
fn unreachable_mine_is_retried_and_alternate_is_reached() {
    let input = RULES.replace("Cells=Cell(4,2,40)", "Cells=Cell(4,2,40),Cell(2,5,40)");
    let compiled = compile_ini("unreachable.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 3,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Worker").unwrap(),
        house: HouseId(0),
        position: pos(1, 2),
    }])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    for _ in 0..250 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0 {
            break;
        }
    }
    assert!(sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0);
    assert_eq!(
        sim.position(worker).unwrap().cell_floor(),
        CellCoord { x: 2, y: 5 }
    );
}

#[test]
fn nearby_spread_cell_is_preferred_to_far_authored_seed() {
    let input = RULES
        .replace(
            "Interval=1\nCells=Cell(4,2,40)\nPulse=MineOre",
            "Interval=100\nSpread=1\nCells=Cell(6,6,1),Cell(127,127,20)\nPulse=MineOre",
        )
        .replace("RouteCycle.Period=1", "RouteCycle.Period=4");
    let compiled = compile_ini("near-spread.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..128)
                .flat_map(|y| {
                    (0..128).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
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
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    let ore = TileResourceId(
        compiled
            .symbols
            .iter()
            .find(|symbol| {
                symbol.name == "Ore" && symbol.kind == engine_schema::RuleKind::TileResource
            })
            .unwrap()
            .id,
    );
    assert_eq!(sim.tile_resource(CellCoord { x: 6, y: 6 }, ore), None);
    assert_eq!(sim.tile_resource(CellCoord { x: 6, y: 5 }, ore), Some(1));
    assert!(
        sim.tile_resource(CellCoord { x: 127, y: 127 }, ore)
            .unwrap()
            > 0
    );
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Worker").unwrap(),
        house: HouseId(0),
        position: pos(6, 6),
    }])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let mut reached = false;
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.gather_diagnostic(), None);
        if sim.position(worker).unwrap().cell_floor() == (CellCoord { x: 6, y: 5 }) {
            reached = true;
            break;
        }
    }
    assert!(
        reached,
        "nearby spread resource was not selected within 20 frames"
    );
}

#[test]
fn resource_ring_resumes_across_work_slices() {
    let input = RULES
        .replace("Cells=Cell(4,2,40)", "Cells=Cell(20,10,40)")
        .replace("RouteCycle.Period=1", "RouteCycle.Period=4");
    let compiled = compile_ini("resume-ring.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| {
                    (0..64).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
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
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Worker").unwrap(),
        house: HouseId(0),
        position: pos(10, 10),
    }])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let mut reached = false;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.gather_diagnostic(), None);
        if sim.position(worker).unwrap().cell_floor() == (CellCoord { x: 20, y: 10 }) {
            reached = true;
            break;
        }
    }
    assert!(reached, "ring search did not resume and reach its resource");
}

#[test]
fn stalled_nearest_depot_rotates_to_reachable_owned_depot() {
    let compiled = compile_ini("depot-rotation.ini", RULES).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..10).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 5,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let depot = compiled.symbols.template("Depot").unwrap();
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Worker").unwrap(),
            house: HouseId(0),
            position: pos(4, 2),
        },
        Command::Spawn {
            template: depot,
            house: HouseId(0),
            position: pos(6, 2),
        },
        Command::Spawn {
            template: depot,
            house: HouseId(0),
            position: pos(0, 5),
        },
    ])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let mut delivered = false;
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            let cell = sim.position(worker).unwrap().cell_floor();
            assert!(
                [(0, 4), (1, 4), (2, 5), (2, 6)].contains(&(cell.x, cell.y)),
                "delivery at {cell:?}"
            );
            delivered = true;
            break;
        }
    }
    assert!(
        delivered,
        "unreachable nearest depot prevented reaching the second depot"
    );
}

#[test]
fn search_continues_past_two_unreachable_resource_cells() {
    let input = RULES.replace(
        "Cells=Cell(4,2,40)",
        "Cells=Cell(2,2,10),Cell(2,3,10),Cell(0,6,10)",
    );
    let compiled = compile_ini("mine-rotation.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 1,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Worker").unwrap(),
        house: HouseId(0),
        position: pos(0, 2),
    }])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0 {
            break;
        }
    }
    assert!(sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0);
    assert_eq!(
        sim.position(worker).unwrap().cell_floor(),
        CellCoord { x: 0, y: 6 }
    );
}
