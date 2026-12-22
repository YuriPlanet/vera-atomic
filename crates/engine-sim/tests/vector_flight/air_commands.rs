// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup() -> (Sim, Symbols, EntityId, EntityId, EntityId) {
    let ini = "\
[Tag:WallTag]\n\
[Counter:Hits]\nScope=Global\nMin=0\nMax=20\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nPreferredHeight=2\nLiftRate=0.5\nBlockedByTags=WallTag\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.5\n\
[Event:Arrival]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Global,Hits,1)\n\
[Entity:Plane]\nLocomotor=Air\nEvents=Arrival\n\
[Entity:Tank]\nLocomotor=Ground\n\
[Entity:Wall]\nCollider.Height=3\nTags=WallTag\n";
    let compiled = compile_ini("air-commands.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..10).map(move |x| {
                        (
                            cell(x, y),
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
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let tank = compiled.symbols.template("Tank").unwrap();
    sim.step(&[
        Command::Spawn {
            template: plane,
            house: HouseId(0),
            position: pos(1, 1),
        },
        Command::Spawn {
            template: tank,
            house: HouseId(0),
            position: pos(1, 2),
        },
        Command::Spawn {
            template: tank,
            house: HouseId(1),
            position: pos(0, 2),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    (sim, compiled.symbols, entities[0], entities[1], entities[2])
}

#[test]
fn waypoint_arrives_at_elevated_base_height_with_unrelated_topology() {
    let ini = "\
[Counter:Arrivals]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.5\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Event:Arrive]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Self,Arrivals,1)\n\
[Entity:Plane]\nLocomotor=Air\nCounters=Arrivals\nEvents=Arrive\n";
    for topology in [false, true] {
        let rules = if topology {
            format!(
                "{ini}\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=0,2\nTo=0,2\nHeight=3\nLandType=Clear\n"
            )
        } else {
            ini.to_owned()
        };
        let compiled = compile_ini("elevated-flight-waypoint.ini", &rules).unwrap();
        let plane = compiled.symbols.template("Plane").unwrap();
        let arrivals = compiled.symbols.counter("Arrivals").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .flat_map(|y| {
                        (0..4).map(move |x| {
                            (
                                cell(x, y),
                                TerrainCell {
                                    ramp: 0,
                                    land_type: 0,
                                    height: i16::from(x == 1 && y == 0) * 2,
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
            template: plane,
            house: HouseId(0),
            position: pos(0, 0),
        }])
        .unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: cell(1, 0),
            append: false,
        }])
        .unwrap();
        for _ in 0..40 {
            if sim.counter(ScopeTarget::Entity(id), arrivals) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::Entity(id), arrivals),
            Some(1),
            "topology={topology}"
        );
        assert_eq!(pose.position.cell_floor(), cell(1, 0));
        assert_eq!(
            pose.z.to_bits(),
            SimFixed::from_int(2).to_bits() + engine_math::TERRAIN_LEVEL_Q32 * 2,
            "arrival must use destination height, topology={topology}"
        );
    }
}

#[test]
fn mixed_player_orders_validate_all_owners_before_splitting_layers() {
    let (mut sim, _, plane, tank, foreign) = setup();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane, tank, foreign],
        target: cell(6, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), Some(pos(1, 1)));
    assert_eq!(sim.position(tank), Some(pos(1, 2)));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane, tank],
        target: cell(6, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(sim.position(plane), Some(pos(1, 1)));
    assert_ne!(sim.position(tank), Some(pos(1, 2)));
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![plane, tank],
        points: vec![cell(4, 1), cell(7, 1)],
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![plane, tank],
    }])
    .unwrap();
    let stopped = sim.position(plane);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), stopped);
}

#[test]
fn appended_move_is_served_after_one_patrol_cycle() {
    let (mut sim, _, plane, _, _) = setup();
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![plane],
        points: vec![cell(2, 1), cell(4, 1)],
        append: false,
    }])
    .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(7, 1),
        append: true,
    }])
    .unwrap();
    let mut reached = false;
    for _ in 0..60 {
        sim.step(&[]).unwrap();
        reached |= sim.position(plane) == Some(pos(7, 1));
    }
    assert!(
        reached,
        "appended move must be executed after one patrol cycle"
    );
}

#[test]
fn removed_obstacle_allows_a_new_order_after_one_collision_event() {
    let (mut sim, symbols, plane, _, _) = setup();
    let wall_template = symbols.template("Wall").unwrap();
    let hits = symbols.counter("Hits").unwrap();
    sim.step(&[Command::Spawn {
        template: wall_template,
        house: HouseId(1),
        position: pos(3, 1),
    }])
    .unwrap();
    let wall = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(wall_template))
        .unwrap();
    let order = || Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(6, 1),
        append: false,
    };
    sim.step(&[order()]).unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Global, hits), Some(1));
    let stopped = sim.position(plane).unwrap();
    assert!(stopped.x.to_bits() < pos(6, 1).x.to_bits());
    sim.step(&[Command::Despawn { entity: wall }, order()])
        .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), Some(pos(6, 1)));
    assert_eq!(sim.counter(ScopeTarget::Global, hits), Some(2));
}

#[test]
fn flight_can_reverse_away_from_an_obstacle_that_remains() {
    let (mut sim, symbols, plane, _, _) = setup();
    let wall_template = symbols.template("Wall").unwrap();
    let hits = symbols.counter("Hits").unwrap();
    sim.step(&[Command::Spawn {
        template: wall_template,
        house: HouseId(1),
        position: pos(3, 1),
    }])
    .unwrap();
    let wall = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(wall_template))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(6, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Global, hits), Some(1));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(0, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), Some(pos(0, 1)));
    assert!(sim.entities().any(|entity| entity == wall));
    assert_eq!(sim.counter(ScopeTarget::Global, hits), Some(2));
}
