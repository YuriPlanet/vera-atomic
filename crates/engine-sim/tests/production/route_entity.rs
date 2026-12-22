// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const INPUT: &str = include_str!("../fixtures/route-entity.ini");

fn with_flight(input: &str, flight: &str) -> Box<str> {
    let normalized = input.replace("\r\n", "\n");
    let ground = "Mode=Ground\nSpeedPerTick=1";
    assert_eq!(normalized.matches(ground).count(), 1);
    normalized
        .replacen(ground, flight.trim_end_matches('\n'), 1)
        .into_boxed_str()
}

#[test]
fn earlier_entity_service_filling_another_actor_cancels_its_stale_load() {
    for input in [
        INPUT.replace("\r\n", "\n"),
        INPUT.replace("\r\n", "\n").replace('\n', "\r\n"),
    ] {
        check_earlier_entity_service(&input);
    }
}

fn check_earlier_entity_service(input: &str) {
    let ini = with_flight(input, "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5")
        .replace("Eff_AddCounter(Self,Cargo,1),Eff_AddCounter(Source,Stock,-1)",
            "Eff_AddCounter(Self,Cargo,1),Eff_AddCounter(Source,Stock,-1),Eff_SearchArea(Self,FillArea,FillActor)")
        + "[SearchArea:FillArea]\nRadius=2\nIndexTag=Carrier\nMaxTargets=2\n[Effect:FillActor]\nOp=Eff_SetCounter(Target,Cargo,1)\n";
    let compiled = compile_ini("route-revalidate-cargo.ini", &ini).unwrap();
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| (0..12).map(move |x| (CellCoord { x, y }, ground)))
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
    let spawn = |name, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, 1),
    };
    sim.step(&[
        spawn("Carrier", 4),
        spawn("Carrier", 4),
        spawn("Source", 4),
        spawn("Destination", 9),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let stock = compiled.symbols.counter("Stock").unwrap();
    let cargo = compiled.symbols.counter("Cargo").unwrap();
    for _ in 0..20 {
        if sim.counter(ScopeTarget::Entity(ids[2]), stock) == Some(19) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[2]), stock), Some(19));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), cargo), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), cargo), Some(1));
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn entity_source_and_destination_reuse_one_route_with_source_binding() {
    let compiled = compile_ini("route-entity.ini", INPUT).unwrap();
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..12).map(move |x| (CellCoord { x, y }, ground)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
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
    )
    .unwrap();
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, 1),
    };
    sim.step(&[
        spawn("Carrier", 0, 0),
        spawn("Source", 1, 2),
        spawn("Source", 0, 4),
        spawn("Destination", 0, 9),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let delivered = compiled.symbols.counter("Delivered").unwrap();
    let stock = compiled.symbols.counter("Stock").unwrap();
    for _ in 0..80 {
        if sim
            .counter(ScopeTarget::House(HouseId(0)), delivered)
            .unwrap()
            >= 2
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.counter(ScopeTarget::House(HouseId(0)), delivered)
            .unwrap()
            >= 2
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), stock), Some(20));
    assert!(sim.counter(ScopeTarget::Entity(ids[2]), stock).unwrap() <= 18);
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn hover_and_fixed_wing_share_the_entity_endpoint_route() {
    for input in [
        INPUT.replace("\r\n", "\n"),
        INPUT.replace("\r\n", "\n").replace('\n', "\r\n"),
    ] {
        check_flight_routes(&input);
    }
}

#[test]
fn hovering_entity_route_services_endpoints_above_a_deck() {
    let rules = with_flight(
        INPUT,
        "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n",
    )
    .to_string()
        + "\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=19,4\nHeight=2\nLandType=Clear\n";
    let compiled = compile_ini("flight-route-deck.ini", &rules).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| (0..20).map(move |x| (CellCoord { x, y }, terrain)))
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
    let spawn = |name, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, 2),
    };
    sim.step(&[
        spawn("Carrier", 2),
        spawn("Source", 6),
        spawn("Destination", 14),
    ])
    .unwrap();
    let delivered = compiled.symbols.counter("Delivered").unwrap();
    for _ in 0..200 {
        if sim
            .counter(ScopeTarget::House(HouseId(0)), delivered)
            .unwrap()
            >= 2
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.counter(ScopeTarget::House(HouseId(0)), delivered)
            .unwrap()
            >= 2
    );
}

fn check_flight_routes(input: &str) {
    for (kind, flight) in [
        (
            "hover",
            "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n",
        ),
        (
            "fixed wing",
            "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0.390625\nSteeringGain=0.1\nCirclingRadius=2\nPreferredHeight=2\nLiftRate=0.5\n",
        ),
    ] {
        let ini = with_flight(input, flight);
        let compiled = compile_ini("flight-route.ini", &ini).unwrap();
        let ground = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..15)
                    .flat_map(|y| (0..40).map(move |x| (CellCoord { x, y }, ground)))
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
        let spawn = |name, x| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: position(x, 7),
        };
        sim.step(&[
            spawn("Carrier", 12),
            spawn("Source", 17),
            spawn("Destination", 27),
        ])
        .unwrap();
        let carrier = sim.entities().next().unwrap();
        assert_eq!(
            sim.spatial_pose(carrier).unwrap().layer,
            engine_sim::Layer::Air
        );
        let delivered = compiled.symbols.counter("Delivered").unwrap();
        for _ in 0..600 {
            if sim
                .counter(ScopeTarget::House(HouseId(0)), delivered)
                .unwrap()
                >= 2
            {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(
            sim.counter(ScopeTarget::House(HouseId(0)), delivered)
                .unwrap()
                >= 2,
            "{kind} could not repeat source-to-destination route: {:?}",
            sim.spatial_pose(carrier)
        );
    }
}

#[test]
fn automatic_resource_search_skips_water_and_zero_speed_road() {
    let compiled = compile_ini(
        "route-ground-terrain.ini",
        include_str!("../fixtures/route-ground-terrain.ini"),
    )
    .unwrap();
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        let terrain = TerrainCell {
                            land_type: match (x, y) {
                                (1, 0) => 3,
                                (2, 0) => 1,
                                _ => 0,
                            },
                            ..ground
                        };
                        (CellCoord { x, y }, terrain)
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
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Worker").unwrap(),
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: compiled.symbols.template("Depot").unwrap(),
            house: HouseId(0),
            position: position(6, 1),
        },
    ])
    .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    for _ in 0..40 {
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0);
    assert_eq!(
        sim.tile_resource(CellCoord { x: 1, y: 0 }, engine_schema::TileResourceId(0)),
        Some(4)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 2, y: 0 }, engine_schema::TileResourceId(0)),
        Some(4)
    );
    assert!(
        sim.tile_resource(CellCoord { x: 3, y: 0 }, engine_schema::TileResourceId(0))
            .unwrap()
            < 4
    );
}

#[test]
fn depot_search_skips_approaches_forbidden_by_the_active_locomotor() {
    let input =
        include_str!("../fixtures/route-ground-terrain.ini").replacen("Initial=0", "Initial=1", 1);
    let compiled = compile_ini("depot-ground-terrain.ini", &input).unwrap();
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..11).map(move |x| {
                        let land_type = match (x, y) {
                            (2, 1) | (4, 1) => 3,
                            (3, 0) | (3, 2) => 1,
                            _ => 0,
                        };
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type,
                                ..ground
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
    let spawn = |name, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, y),
    };
    sim.step(&[
        spawn("Worker", 0, 1),
        spawn("Depot", 3, 1),
        spawn("Depot", 8, 1),
    ])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    for _ in 0..45 {
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0);
    let cell = sim.position(worker).unwrap().cell_floor();
    assert!(
        cell.x >= 7,
        "delivery must use the accessible farther depot: {cell:?}"
    );
}
