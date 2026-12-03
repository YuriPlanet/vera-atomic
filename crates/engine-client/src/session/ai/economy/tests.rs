// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TileResourceId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};

use super::{Economy, Order, Work};
use crate::session::ai::{Context, Unit};

const RULES: &str = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Ground]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Worker]\nComponents=Transform,CommandQueue\nLocomotor=Ground\nEvents=Gather\n\
[Entity:Depot]\nComponents=Transform\nFootprint=Offset(0,0)\n\
[TileResource:Ore]\nCapacity=10\nInterval=1\nCells=Cell(3,1,2),Cell(5,1,10)\nPulse=Gather\n\
[Event:Gather]\nEvent=OnCustomSignal(Gather)\nEffect=Eff_TransferTileCounter(Ore,OwnerHouse,Money,1,1)\n";

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn depleted_cell_is_replaced_after_patrol_cycle() {
    let compiled = compile_ini("patrol.ini", RULES).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(3, 1),
        },
        Command::Spawn {
            template: depot_template,
            house: HouseId(0),
            position: pos(0, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let worker = ids[0];
    let order = Order::Patrol {
        unit: compiled.symbols.tag("Worker").unwrap(),
        resource: TileResourceId(0),
        depot: compiled.symbols.tag("Depot").unwrap(),
        radius: 12,
    };
    let mut economy = Economy::default();
    let mut first_cycle = None;
    let mut replaced = false;
    for _ in 0..120 {
        let units = vec![vec![
            Unit {
                id: worker,
                template: worker_template,
                cell: sim.position(worker).unwrap().cell_floor(),
                blueprint: false,
            },
            Unit {
                id: ids[1],
                template: depot_template,
                cell: CellCoord { x: 0, y: 1 },
                blueprint: false,
            },
        ]];
        let ctx = Context {
            sim: &sim,
            rules: &compiled.rules,
            map: &map,
            house: HouseId(0),
            units: &units,
            frame: sim.frame() + 1,
            claimed: &[],
            may_start: true,
            cast: None,
        };
        let command = economy.plan(&ctx, &order, &mut Work(20_000));
        if let Some(Command::Patrol { points, .. }) = &command {
            if let Some(initial_cycle) = first_cycle {
                assert_eq!(
                    sim.tile_resource(CellCoord { x: 3, y: 1 }, TileResourceId(0)),
                    Some(0)
                );
                assert!(sim.movement_status(worker).unwrap().cycles > initial_cycle);
                assert_eq!(points[0], CellCoord { x: 5, y: 1 });
                replaced = true;
            } else {
                assert_eq!(points[0], CellCoord { x: 3, y: 1 });
                first_cycle = Some(sim.movement_status(worker).unwrap().cycles);
            }
        }
        sim.step(&command.into_iter().collect::<Vec<_>>()).unwrap();
        if replaced {
            break;
        }
    }
    assert!(
        replaced,
        "the worker never switched to the remaining ore cell"
    );
}

#[test]
fn rally_skips_non_factory_with_same_tag() {
    let rules = "\
[Tag:Selected]\n\
[Entity:Decoy]\nTags=Selected\n\
[Entity:Factory]\nComponents=Abilities\nTags=Selected\nAbilities=Build\n\
[Entity:Depot]\n\
[Entity:Product]\n\
[QueueManager:Queue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=2\nProduceEntity=Product\n";
    let compiled = compile_ini("rally.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
    let names = [("Decoy", 0, 0), ("Factory", 2, 0), ("Depot", 5, 2)];
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    let spawn: Vec<_> = names
        .iter()
        .map(|&(name, x, y)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: pos(x, y),
        })
        .collect();
    sim.step(&spawn).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let units = vec![
        names
            .iter()
            .zip(&ids)
            .map(|(&(name, x, y), &id)| Unit {
                id,
                template: compiled.symbols.template(name).unwrap(),
                cell: CellCoord { x, y },
                blueprint: false,
            })
            .collect(),
    ];
    let context = Context {
        sim: &sim,
        rules: &compiled.rules,
        map: &map,
        house: HouseId(0),
        units: &units,
        frame: sim.frame() + 1,
        claimed: &[],
        may_start: true,
        cast: None,
    };
    let order = Order::Rally {
        caster: compiled.symbols.tag("Selected").unwrap(),
        target: compiled.symbols.tag("Depot").unwrap(),
        radius: 4,
    };
    let command = Economy::default()
        .plan(&context, &order, &mut Work(20_000))
        .unwrap();
    let Command::SetRallyPoint {
        ref factories,
        target,
        ..
    } = command
    else {
        panic!("expected rally")
    };
    assert_eq!(factories, &[ids[1]]);
    sim.step(&[command]).unwrap();
    assert_eq!(sim.factory_rally_point(ids[1]), Some(target));
    assert!(sim.production_diagnostics().is_empty());
}

#[test]
fn patrol_finds_resource_spread_from_an_exhausted_seed() {
    let input = RULES.replace(
        "Cells=Cell(3,1,2),Cell(5,1,10)",
        "Spread=1\nCells=Cell(3,1,2)",
    );
    let compiled = compile_ini("spread.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(3, 1),
        },
        Command::Spawn {
            template: depot_template,
            house: HouseId(0),
            position: pos(2, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 3, y: 1 }, TileResourceId(0)),
        Some(0)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 3, y: 0 }, TileResourceId(0)),
        Some(1)
    );
    let units = vec![vec![
        Unit {
            id: ids[0],
            template: worker_template,
            cell: CellCoord { x: 3, y: 1 },
            blueprint: false,
        },
        Unit {
            id: ids[1],
            template: depot_template,
            cell: CellCoord { x: 2, y: 1 },
            blueprint: false,
        },
    ]];
    let context = Context {
        sim: &sim,
        rules: &compiled.rules,
        map: &map,
        house: HouseId(0),
        units: &units,
        frame: sim.frame() + 1,
        claimed: &[],
        may_start: true,
        cast: None,
    };
    let order = Order::Patrol {
        unit: compiled.symbols.tag("Worker").unwrap(),
        resource: TileResourceId(0),
        depot: compiled.symbols.tag("Depot").unwrap(),
        radius: 12,
    };
    let command = Economy::default()
        .plan(&context, &order, &mut Work(20_000))
        .unwrap();
    assert!(
        matches!(command, Command::Patrol { ref points, .. } if points[0] == (CellCoord { x: 3, y: 0 }))
    );
    sim.step(&[command]).unwrap();
}

#[test]
fn stalled_patrol_tries_another_resource_cell() {
    let input = RULES.replace(
        "Cells=Cell(3,1,2),Cell(5,1,10)",
        "Cells=Cell(2,2,10),Cell(0,5,10)",
    );
    let compiled = compile_ini("stalled.ini", &input).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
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
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(0, 2),
        },
        Command::Spawn {
            template: depot_template,
            house: HouseId(0),
            position: pos(0, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let order = Order::Patrol {
        unit: compiled.symbols.tag("Worker").unwrap(),
        resource: TileResourceId(0),
        depot: compiled.symbols.tag("Depot").unwrap(),
        radius: 12,
    };
    let mut economy = Economy::default();
    let mut first = true;
    let mut switched = false;
    for _ in 0..200 {
        let units = vec![vec![
            Unit {
                id: ids[0],
                template: worker_template,
                cell: sim.position(ids[0]).unwrap().cell_floor(),
                blueprint: false,
            },
            Unit {
                id: ids[1],
                template: depot_template,
                cell: CellCoord { x: 0, y: 0 },
                blueprint: false,
            },
        ]];
        let context = Context {
            sim: &sim,
            rules: &compiled.rules,
            map: &map,
            house: HouseId(0),
            units: &units,
            frame: sim.frame() + 1,
            claimed: &[],
            may_start: true,
            cast: None,
        };
        let command = economy.plan(&context, &order, &mut Work(20_000));
        if let Some(Command::Patrol { points, .. }) = &command {
            if first {
                assert_eq!(points[0], CellCoord { x: 2, y: 2 });
                first = false;
            } else {
                assert_eq!(points[0], CellCoord { x: 0, y: 5 });
                switched = true;
            }
        }
        sim.step(&command.into_iter().collect::<Vec<_>>()).unwrap();
        if switched {
            break;
        }
    }
    assert!(
        switched,
        "unreachable resource prevented selecting the reachable cell"
    );
}
