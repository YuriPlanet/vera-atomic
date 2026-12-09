// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TileResourceId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

#[path = "gather/delivery_guard.rs"]
mod delivery_guard;
mod route_search;

const RULES: &str = "\
[Counter:OreCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:GemCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Crystal]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Tag:DepotReady]\n\
[Locomotor:Ground]\nMode=Ground\nSpeed=64\n\
[Entity:Worker]\nLocomotor=Ground\nCounters=OreCargo,GemCargo\nEvents=MineOre,MineGem,Deliver\n\
RouteCycle.Resources=Ore,Gem\nRouteCycle.Counters=OreCargo,GemCargo\nRouteCycle.DepotFilter=OwnDepot\nRouteCycle.Signal=Deliver\nRouteCycle.Period=1\nRouteCycle.AutoStart=yes\n\
[Entity:Depot]\nTags=DepotReady\nFootprint=Rect(2,2)\n\
[TileResource:Ore]\nCapacity=100\nInterval=1\nCells=Cell(4,2,40)\nPulse=MineOre\n\
[TileResource:Gem]\nCapacity=100\nInterval=1\nCells=Cell(4,3,40)\nPulse=MineGem\n\
[Filter:OwnDepot]\nRequireTags=DepotReady\nCondition=Cond_SameOwner(Self,Target)\n\
[Event:MineOre]\nEvent=OnCustomSignal(MineOre)\nEffect=Eff_TransferTileCounter(Ore,Self,OreCargo,1,1)\n\
[Event:MineGem]\nEvent=OnCustomSignal(MineGem)\nEffect=Eff_TransferTileCounter(Gem,Self,GemCargo,1,1)\n\
[Event:Deliver]\nEvent=OnCustomSignal(Deliver)\nEffect=Eff_TransferCounterScaled(Self,OreCargo,OwnerHouse,Money,10),Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5)\n";
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("cycle.ini", input).unwrap();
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
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let worker = compiled.symbols.template("Worker").unwrap();
    let depot = compiled.symbols.template("Depot").unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker,
            house: HouseId(0),
            position: pos(1, 2),
        },
        Command::Spawn {
            template: depot,
            house: HouseId(1),
            position: pos(5, 0),
        },
        Command::Spawn {
            template: depot,
            house: HouseId(0),
            position: pos(9, 2),
        },
    ])
    .unwrap();
    (sim, compiled.symbols)
}

#[test]
fn an_accepted_move_replaces_the_cycle_but_a_rejected_move_does_not() {
    let (mut sim, _) = setup(RULES);
    let worker = sim.entities().next().unwrap();
    let route = sim.gather_resource(worker);
    assert!(route.is_some());
    for target in [CellCoord { x: -1, y: 0 }, CellCoord { x: 2, y: 1 }] {
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![worker],
            target,
            append: false,
        }])
        .unwrap();
        assert_eq!(
            sim.gather_resource(worker),
            if target.x < 0 { route } else { None }
        );
    }
}

#[test]
fn explicit_gather_does_not_probe_unseen_deposits_or_cancel_existing_route() {
    let input = format!(
        "[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n{RULES}[Entity:Scout]\nVision.Radius=1\n"
    );
    let (mut sim, symbols) = setup(&input);
    let worker = sim.entities().next().unwrap();
    let id = |name| {
        TileResourceId(
            symbols
                .iter()
                .find(|entry| {
                    entry.name == name && entry.kind == engine_schema::RuleKind::TileResource
                })
                .unwrap()
                .id,
        )
    };
    let ore = id("Ore");
    let gem = id("Gem");
    assert_eq!(sim.gather_resource(worker), Some(ore));
    for cell in [CellCoord { x: 4, y: 3 }, CellCoord { x: 4, y: 4 }] {
        sim.step(&[Command::Gather {
            house: HouseId(0),
            entities: vec![worker],
            resource: gem,
            target: Some(cell),
        }])
        .unwrap();
        assert_eq!(sim.gather_resource(worker), Some(ore));
    }
    sim.step(&[Command::Spawn {
        template: symbols.template("Scout").unwrap(),
        house: HouseId(0),
        position: pos(3, 3),
    }])
    .unwrap();
    sim.step(&[Command::Gather {
        house: HouseId(0),
        entities: vec![worker],
        resource: gem,
        target: Some(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.gather_resource(worker), Some(gem));

    let (mut sim, symbols) = setup(RULES);
    let worker = sim.entities().next().unwrap();
    let gem = TileResourceId(
        symbols
            .iter()
            .find(|entry| {
                entry.name == "Gem" && entry.kind == engine_schema::RuleKind::TileResource
            })
            .unwrap()
            .id,
    );
    sim.step(&[Command::Gather {
        house: HouseId(0),
        entities: vec![worker],
        resource: gem,
        target: Some(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.gather_resource(worker), Some(gem));
}

#[test]
fn temporary_airborne_worker_cancels_and_rejects_ground_gather_routes() {
    let input = RULES
        .replace(
            "\nCounters=OreCargo,GemCargo\n",
            "\nCounters=OreCargo,GemCargo,Lift\n",
        )
        .replace(
            "Events=MineOre,MineGem,Deliver\n",
            "Events=MineOre,MineGem,Deliver,LiftOff\n",
        )
        + "[Counter:Lift]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
           [Locomotor:Throw]\nMode=Ballistic\nSpeed=100\nGravity=0.25\nLifetime=30\n\
           [Event:LiftOff]\nEvent=OnCounterChanged(Lift)\nEffect=Eff_ApplyImpulse(Self,Self,0,0,2,0,Throw)\n";
    let (mut sim, symbols) = setup(&input);
    let worker = sim.entities().next().unwrap();
    let lift = symbols.counter("Lift").unwrap();
    let ore = symbols
        .iter()
        .find(|s| s.name == "Ore" && s.kind == engine_schema::RuleKind::TileResource)
        .unwrap()
        .id;
    assert!(sim.gather_resource(worker).is_some());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(worker),
        counter: lift,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(
        sim.spatial_pose(worker).unwrap().layer,
        engine_sim::Layer::Air
    );
    assert_eq!(sim.gather_resource(worker), None);
    sim.step(&[Command::Gather {
        house: HouseId(0),
        entities: vec![worker],
        resource: TileResourceId(ore),
        target: Some(CellCoord { x: 4, y: 2 }),
    }])
    .unwrap();
    assert_eq!(sim.gather_resource(worker), None);
}
#[test]
fn auto_cycle_visits_ore_and_credits_only_at_owned_depot_then_returns() {
    let (mut sim, symbols) = setup(RULES);
    let worker = sim.entities().next().unwrap();
    let money = symbols.counter("Money").unwrap();
    let mut credited = false;
    let mut returned = false;
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        let balance = sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap();
        let cell = sim.position(worker).unwrap().cell_floor();
        if balance > 0 && !credited {
            assert!(
                [
                    (8, 2),
                    (8, 3),
                    (9, 1),
                    (10, 1),
                    (11, 2),
                    (11, 3),
                    (9, 4),
                    (10, 4)
                ]
                .contains(&(cell.x, cell.y))
            );
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), money), Some(0));
            credited = true;
        }
        if credited && cell == (CellCoord { x: 4, y: 2 }) {
            returned = true;
            break;
        }
    }
    assert!(credited && returned);
}
#[test]
fn full_account_keeps_cargo_until_capacity_is_freed() {
    let input = RULES.replace(
        "Max=100\nInitial=0\n[Counter:Crystal]",
        "Max=100\nInitial=100\n[Counter:Crystal]",
    );
    let (mut sim, symbols) = setup(&input);
    let worker = sim.entities().next().unwrap();
    let money = symbols.counter("Money").unwrap();
    let cargo = symbols.counter("OreCargo").unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(worker), cargo), Some(4));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: money,
        delta: -100,
    }])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            break;
        }
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
    assert_eq!(sim.counter(ScopeTarget::Entity(worker), cargo), Some(0));
}
#[test]
fn explicit_gather_switches_resource_type() {
    let (mut sim, symbols) = setup(RULES);
    let worker = sim.entities().next().unwrap();
    let gem = symbols
        .iter()
        .find(|s| s.name == "Gem" && s.kind == engine_schema::RuleKind::TileResource)
        .unwrap()
        .id;
    sim.step(&[Command::Gather {
        house: HouseId(0),
        entities: vec![worker],
        resource: TileResourceId(gem),
        target: Some(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    let crystal = symbols.counter("Crystal").unwrap();
    for _ in 0..250 {
        sim.step(&[]).unwrap();
        if sim
            .counter(ScopeTarget::House(HouseId(0)), crystal)
            .unwrap()
            > 0
        {
            break;
        }
    }
    assert!(
        sim.counter(ScopeTarget::House(HouseId(0)), crystal)
            .unwrap()
            > 0
    );
}

#[test]
fn drained_field_returns_partial_load_and_delivers_it() {
    let input = RULES.replace("Cells=Cell(4,2,40)", "Cells=Cell(4,2,2)");
    let (mut sim, symbols) = setup(&input);
    let money = symbols.counter("Money").unwrap();
    for _ in 0..200 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            break;
        }
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(20));
}

#[test]
fn invalid_other_house_order_cannot_replace_existing_cycle() {
    let (mut sim, symbols) = setup(RULES);
    let worker = sim.entities().next().unwrap();
    let initial = sim.gather_resource(worker);
    let gem = symbols
        .iter()
        .find(|s| s.name == "Gem" && s.kind == engine_schema::RuleKind::TileResource)
        .unwrap()
        .id;
    sim.step(&[Command::Gather {
        house: HouseId(1),
        entities: vec![worker],
        resource: TileResourceId(gem),
        target: Some(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.gather_resource(worker), initial);
}

#[test]
fn produced_worker_starts_the_same_cycle() {
    let input = format!(
        "{RULES}\n[Entity:Factory]\nAbilities=BuildWorker\n[QueueManager:BuildQueue]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0),Offset(0,1)\n[Ability:BuildWorker]\nTriggerMode=Active\nQueueManager=BuildQueue\nChargeTime=1\nProduceEntity=Worker\n"
    );
    let (mut sim, symbols) = setup(&input);
    let factory_template = symbols.template("Factory").unwrap();
    let worker_template = symbols.template("Worker").unwrap();
    sim.step(&[Command::Spawn {
        template: factory_template,
        house: HouseId(0),
        position: pos(0, 4),
    }])
    .unwrap();
    let factory = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(factory_template))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory,
        ability: symbols.ability("BuildWorker").unwrap(),
    }])
    .unwrap();
    let mut produced = None;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        let workers: Vec<_> = sim
            .entities()
            .filter(|&id| sim.template(id) == Some(worker_template))
            .collect();
        if workers.len() == 2 {
            produced = Some(workers[1]);
            break;
        }
    }
    let worker = produced.expect("worker produced");
    assert!(sim.gather_resource(worker).is_some());
}

#[test]
fn adjacent_delivery_rechecks_depot_after_prior_signal_destroys_it() {
    let input = RULES.replace("Footprint=Rect(2,2)", "Footprint=Offset(0,0)")
        .replace("Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5)", "Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5),Eff_DestroyEntity(Source)");
    let compiled = compile_ini("delivery-recheck.ini", &input).unwrap();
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
    let worker_template = compiled.symbols.template("Worker").unwrap();
    let depot_template = compiled.symbols.template("Depot").unwrap();
    sim.step(&[
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(2, 3),
        },
        Command::Spawn {
            template: worker_template,
            house: HouseId(0),
            position: pos(4, 3),
        },
        Command::Spawn {
            template: depot_template,
            house: HouseId(0),
            position: pos(3, 3),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(ids[0]),
            counter: cargo,
            delta: 4,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(ids[1]),
            counter: cargo,
            delta: 4,
        },
    ])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        if !sim.is_alive(ids[2]) {
            break;
        }
    }
    assert!(!sim.is_alive(ids[2]));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), cargo), Some(4));
}

#[test]
fn supported_complex_depot_filter_is_not_limited_to_128_work() {
    let conditions = std::iter::repeat_n("Cond_SameOwner(Self,Target)", 300)
        .collect::<Vec<_>>()
        .join(",");
    let input = RULES.replace(
        "Condition=Cond_SameOwner(Self,Target)",
        &format!("Condition={conditions}"),
    );
    let (mut sim, symbols) = setup(&input);
    let money = symbols.counter("Money").unwrap();
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0 {
            break;
        }
    }
    assert!(sim.counter(ScopeTarget::House(HouseId(0)), money).unwrap() > 0);
}

#[test]
fn oversized_depot_filter_is_rejected_at_initialization() {
    let conditions = std::iter::repeat_n("Cond_SameOwner(Self,Target)", 5000)
        .collect::<Vec<_>>()
        .join(",");
    let input = RULES.replace(
        "Condition=Cond_SameOwner(Self,Target)",
        &format!("Condition={conditions}"),
    );
    let compiled = compile_ini("filter-limit.ini", &input).unwrap();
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
    let error = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .err()
    .expect("oversized filter must fail");
    assert!(error.to_string().contains("depot filter"), "{error}");
}
