// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TileResourceId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

#[path = "gather/delivery_guard.rs"]
mod delivery_guard;
mod linked_depot;
mod passengers;
mod retention;
mod reverse;
mod route_search;

const RULES: &str = "\
[Counter:OreCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:GemCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Crystal]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Tag:DepotReady]\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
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
           [Locomotor:Throw]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=0.25\nLifetime=30\n\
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
fn timed_rules() -> String {
    RULES
        .replace(
            "RouteCycle.Period=1",
            concat!(
                "RouteCycle.Period=1\nRouteCycle.SharedCapacity=4\nRouteCycle.MixResources=yes\n",
                "RouteCycle.LoadTicks=3\nRouteCycle.ContinueRadius=2\n",
                "RouteCycle.UnloadTicks=7\nRouteCycle.DockOffset=Offset(-1,0)"
            ),
        )
        .replace("Cell(4,2,40)", "Cell(4,2,2)")
}

#[test]
fn invalid_tile_service_options_are_rejected() {
    let fixed = timed_rules()
        .replace("SpeedPerTick=1", "SpeedPerTick=1\nTurnSpeed=0")
        .replace(
            "RouteCycle.Period=1",
            "RouteCycle.Period=1\nRouteCycle.ReverseApproach=Offset(1,0)",
        );
    assert!(compile_ini("stationary.ini", &fixed).is_err());
    for key in [
        "RouteCycle.ReverseApproach=Offset(1,0)",
        "RouteCycle.DockOffset=Offset(-1,0)\nRouteCycle.ReverseApproach=Offset(0,0)",
        "RouteCycle.DockOffset=Offset(-1,0)\nRouteCycle.ReverseApproach=Offset(0,2)",
        "RouteCycle.SharedCapacity=0",
        "RouteCycle.DockOffset=Offset(65,0)",
        "RouteCycle.LoadTicks=-1",
        "RouteCycle.ContinueRadius=65536",
        "RouteCycle.SearchRadius=0",
        "RouteCycle.SearchRadius=65536",
        "RouteCycle.ReturnEmpty=yes",
        "RouteCycle.RescanAfterUnload=maybe",
        "RouteCycle.SortieRadius=1",
    ] {
        let input = RULES.replace(
            "RouteCycle.Period=1",
            &format!("RouteCycle.Period=1\n{key}"),
        );
        assert!(compile_ini("invalid.ini", &input).is_err(), "{key}");
    }
}

#[test]
fn shared_capacity_limits_the_last_transfer_and_preserves_the_remainder() {
    let input = timed_rules().replace("GemCargo,1,1)", "GemCargo,1,4)");
    let (mut sim, symbols) = setup(&input);
    let worker = sim.entities().next().unwrap();
    for _ in 0..130 {
        sim.step(&[]).unwrap();
        if sim.route_delivery(worker).is_some() {
            let gem = sim.gather_resource(worker).unwrap();
            assert_eq!(sim.tile_resource(CellCoord { x: 4, y: 3 }, gem), Some(38));
            for key in ["OreCargo", "GemCargo"] {
                assert_eq!(
                    sim.counter(ScopeTarget::Entity(worker), symbols.counter(key).unwrap()),
                    Some(2)
                );
            }
            return;
        }
    }
    panic!("mixed cargo did not leave the field");
}

#[test]
fn direct_delivery_rejects_foreign_depots_and_accepts_partial_cargo() {
    let (mut sim, symbols) = setup(&timed_rules());
    let ids: Vec<_> = sim.entities().collect();
    let worker = ids[0];
    let resource = sim.gather_resource(worker).unwrap();
    let order = |x, y| Command::Gather {
        house: HouseId(0),
        entities: vec![worker],
        resource,
        target: Some(CellCoord { x, y }),
    };
    assert_eq!(sim.delivery_resource(worker, ids[2]), None);
    for _ in 0..100 {
        sim.step(&[]).unwrap();
        if sim.delivery_resource(worker, ids[2]) == Some(resource) {
            assert_eq!(sim.delivery_resource(worker, ids[1]), None);
            sim.step(&[order(5, 0)]).unwrap();
            assert_eq!(sim.route_delivery(worker), None);
            sim.step(&[order(9, 2)]).unwrap();
            assert_eq!(sim.route_delivery(worker), Some((ids[2], false)));
            for _ in 0..100 {
                sim.step(&[]).unwrap();
                if sim.counter(
                    ScopeTarget::House(HouseId(0)),
                    symbols.counter("Money").unwrap(),
                ) == Some(10)
                {
                    return;
                }
            }
            break;
        }
    }
    panic!("no partial delivery");
}

#[test]
fn two_workers_clear_the_same_dock_after_the_last_pickup() {
    let input = timed_rules()
        .replace("Cell(4,3,40)", "Cell(4,3,2)")
        .replace("SharedCapacity=4", "SharedCapacity=2");
    let (mut sim, symbols) = setup(&input);
    sim.step(&[Command::Spawn {
        template: symbols.template("Worker").unwrap(),
        house: HouseId(0),
        position: pos(2, 3),
    }])
    .unwrap();
    let workers: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == symbols.template("Worker"))
        .collect();
    let mut seen = Vec::new();
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        for &worker in &workers {
            if sim.route_service_ticks(worker).is_some() && !seen.contains(&worker) {
                seen.push(worker);
            }
        }
    }
    assert_eq!(seen.len(), 2);
    assert!(
        workers
            .iter()
            .all(|&id| sim.position(id).unwrap().cell_floor() != CellCoord { x: 8, y: 2 })
    );
    for (name, amount) in [("Money", 20), ("Crystal", 10)] {
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter(name).unwrap()
            ),
            Some(amount)
        );
    }
}

#[test]
fn timed_route_fills_across_cells_and_waits_at_the_authored_dock() {
    let (mut sim, symbols) = setup(&timed_rules());
    let worker = sim.entities().next().unwrap();
    let cargo = |sim: &Sim, name: &str| {
        sim.counter(ScopeTarget::Entity(worker), symbols.counter(name).unwrap())
            .unwrap()
    };
    let cash = |sim: &Sim, name: &str| {
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter(name).unwrap(),
        )
        .unwrap()
    };
    let mut first = None;
    let mut last_load = 0;
    let mut total = 0;
    for tick in 1..=180 {
        sim.step(&[]).unwrap();
        let carried = cargo(&sim, "OreCargo") + cargo(&sim, "GemCargo");
        if carried > total {
            assert!(tick - last_load >= 3);
            last_load = tick;
            total = carried;
        }
        assert!(carried <= 4);
        if let Some(age) = sim.route_service_ticks(worker) {
            assert_eq!(
                sim.position(worker).unwrap().cell_floor(),
                CellCoord { x: 8, y: 2 }
            );
            let arrival = *first.get_or_insert(tick);
            assert_eq!(age, tick - arrival);
            if age < 7 {
                assert_eq!((cargo(&sim, "OreCargo"), cargo(&sim, "GemCargo")), (2, 2));
                assert_eq!((cash(&sim, "Money"), cash(&sim, "Crystal")), (0, 0));
            } else {
                assert_eq!(age, 7);
                assert_eq!((cash(&sim, "Money"), cash(&sim, "Crystal")), (20, 10));
                assert_eq!(carried, 0);
                return;
            }
        }
    }
    panic!("worker did not deliver its mixed load");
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
        "{RULES}\n[Entity:Factory]\nAbilities=BuildWorker\n[QueueManager:BuildQueue]\nCapacity=1\nExitOffsets=Offset(1,0),Offset(0,1)\n[Ability:BuildWorker]\nTriggerMode=Active\nQueueManager=BuildQueue\nChargeTime=1\nProduceEntity=Worker\n"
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
        caster: factory.into(),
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

#[test]
fn cargo_capacity_does_not_imply_permission_to_switch_resources() {
    let (mut sim, symbols) = setup(&timed_rules().replace("MixResources=yes", "MixResources=no"));
    let worker = sim.entities().next().unwrap();
    for _ in 0..130 {
        sim.step(&[]).unwrap();
        if sim.route_delivery(worker).is_some() {
            for (key, value) in [("OreCargo", 2), ("GemCargo", 0)] {
                assert_eq!(
                    sim.counter(ScopeTarget::Entity(worker), symbols.counter(key).unwrap()),
                    Some(value)
                );
            }
            return;
        }
    }
    panic!("expected partial delivery");
}

#[test]
fn counter_transfers_observe_net_shared_capacity() {
    for (source, factor, expected) in [
        ("Stock", 1, (3, 1)),
        ("OreCargo", 1, (0, 3)),
        ("OreCargo", 2, (2, 2)),
    ] {
        let input = timed_rules()
            .replace(
                "[Counter:OreCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0",
                "[Counter:OreCargo]\nScope=Entity\nMin=0\nMax=4\nInitial=3",
            )
            .replace(
                "Counters=OreCargo,GemCargo\nEvents=MineOre",
                "Counters=Stock,OreCargo,GemCargo\nEvents=Load,MineOre",
            )
            .replace("AutoStart=yes", "AutoStart=no");
        let input = format!(
            "{input}\n[Counter:Stock]\nScope=Entity\nMin=0\nMax=6\nInitial=6\n[Event:Load]\nEvent=OnSpawn\nEffect=Eff_TransferCounterScaled(Self,{source},Self,GemCargo,{factor})\n"
        );
        let (sim, symbols) = setup(&input);
        let worker = sim.entities().next().unwrap();
        let amount = |key| {
            sim.counter(ScopeTarget::Entity(worker), symbols.counter(key).unwrap())
                .unwrap()
        };
        assert_eq!((amount("OreCargo"), amount("GemCargo")), expected);
    }
}
