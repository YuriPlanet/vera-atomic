// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TileResourceId, compile_ini};
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, RuntimeUnsupported, ScopeTarget, Sim,
    StepError,
};

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

pub(super) fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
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
    )
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

pub(super) fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, y),
    }
}

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("tile-resources.ini", input).unwrap();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map()).unwrap(),
        compiled.symbols,
    )
}

#[test]
fn invalid_resource_map_is_rejected_with_its_typed_id() {
    let input = "[TileResource:Ore]\nCapacity=10\nInterval=2\nCells=Cell(9,9,5)\n";
    let compiled = compile_ini("tile-resources.ini", input).unwrap();
    let without_map = Sim::try_new(compiled.rules.clone(), 1).err().unwrap();
    assert!(
        without_map
            .unsupported_operations
            .contains(&RuntimeUnsupported::TileResource(TileResourceId(0)))
    );
    let invalid_cell = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .unwrap();
    assert!(
        invalid_cell
            .unsupported_operations
            .contains(&RuntimeUnsupported::TileResource(TileResourceId(0)))
    );
}

#[test]
fn growth_spread_and_transfer_obey_per_cell_capacity() {
    let input = include_str!("../fixtures/tile-resources.ini");
    let (mut first, symbols) = setup(input);
    let (mut second, _) = setup(input);
    second.set_rule_trace_enabled(true);
    let command = spawn(&symbols, "Worker", 0, 2, 2);
    for sim in [&mut first, &mut second] {
        sim.step(std::slice::from_ref(&command)).unwrap();
        assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), Some(6));
        sim.step(&[]).unwrap();
        let worker = sim.entities().next().unwrap();
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(worker),
                symbols.counter("Cargo").unwrap()
            ),
            Some(4)
        );
        assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), Some(3));
        assert_eq!(sim.tile_resource(cell(2, 1), TileResourceId(0)), Some(2));
        let mut views = Vec::new();
        let before = sim.state_hash();
        sim.visit_tile_resources(|view| views.push(view));
        assert_eq!(sim.state_hash(), before);
        assert!(views.iter().any(|view| view.cell == cell(2, 2)
            && view.resource == TileResourceId(0)
            && view.amount == 3
            && view.capacity == 10));
        assert!(
            views
                .iter()
                .any(|view| view.cell == cell(2, 1) && view.amount == 2)
        );
        assert!(sim.diagnostics().is_empty());
    }
    assert_eq!(first.state_hash(), second.state_hash());
    first.step(&[]).unwrap();
    second.step(&[]).unwrap();
    first.step(&[]).unwrap();
    second.step(&[]).unwrap();
    assert_eq!(first.state_hash(), second.state_hash());
    assert_eq!(first.tile_resource(cell(1, 2), TileResourceId(0)), Some(2));
}

#[test]
fn zero_initial_stock_does_not_create_or_regrow_entries() {
    let input = "[TileResource:First]\nCapacity=4\nInterval=1\nGrowth=1\nCells=Cell(2,2,0)\n\
                 [TileResource:Second]\nCapacity=8\nInterval=1\nGrowth=2\nCells=Cell(2,2,0)\n";
    let (mut sim, _) = setup(input);
    let read = |sim: &Sim| {
        let mut values = Vec::new();
        sim.visit_tile_resources(|view| values.push((view.resource, view.amount, view.capacity)));
        values
    };
    assert!(read(&sim).is_empty());
    sim.step(&[]).unwrap();
    assert!(read(&sim).is_empty());
}

#[test]
fn land_filter_preserves_explicit_stock_and_limits_growth_and_spread() {
    let input = "[TileResource:Ore]\nCapacity=10\nInterval=1\nGrowth=1\nSpread=1\nLandTypes=Clear\nCells=Cell(1,1,3),Cell(0,1,2)\n";
    let compiled = compile_ini("land-filter.ini", input).unwrap();
    let cells = (0..3)
        .flat_map(|y| {
            (0..3).map(move |x| {
                let land_type = if (x, y) == (1, 1) || (x, y) == (2, 1) {
                    0
                } else {
                    1
                };
                (
                    cell(x, y),
                    TerrainCell {
                        ramp: 0,
                        land_type,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[]).unwrap();
    let ore = TileResourceId(0);
    assert_eq!(sim.tile_resource(cell(0, 1), ore), Some(2));
    assert_eq!(sim.tile_resource(cell(1, 0), ore), None);
    assert_eq!(sim.tile_resource(cell(1, 1), ore), Some(3));
    assert_eq!(sim.tile_resource(cell(2, 1), ore), Some(1));
}

#[test]
fn explicit_stock_on_disallowed_land_remains_collectable() {
    let input = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=10\nInterval=1\nGrowth=1\nLandTypes=Clear\nCells=Cell(0,0,2)\n\
[Entity:Collector]\nCounters=Cargo\nEvents=Collect\n\
[Event:Collect]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,1)\n";
    let compiled = compile_ini("stock-on-road.ini", input).unwrap();
    let collector = compiled.symbols.template("Collector").unwrap();
    let cargo = compiled.symbols.counter("Cargo").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 1,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let world = Arc::new(StaticMap::from_cells(vec![(cell(0, 0), terrain)]).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: collector,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), cargo), Some(1));
    assert_eq!(sim.tile_resource(cell(0, 0), TileResourceId(0)), Some(1));
}

#[test]
fn default_excludes_road_water_paving_but_authored_water_can_grow_and_spread() {
    let input = "[TileResource:Default]\nCapacity=10\nInterval=1\nGrowth=1\nSpread=1\nCells=Cell(0,0,2),Cell(1,0,2),Cell(2,0,2),Cell(5,0,2)\n\
[TileResource:Water]\nCapacity=10\nInterval=1\nGrowth=1\nSpread=1\nLandTypes=Water\nCells=Cell(3,0,2)\n";
    let compiled = compile_ini("resource-default-land.ini", input).unwrap();
    let cells = [1, 3, 8, 3, 3, 0]
        .into_iter()
        .enumerate()
        .map(|(x, land_type)| {
            (
                cell(x as i32, 0),
                TerrainCell {
                    ramp: 0,
                    land_type,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )
        })
        .collect();
    let world = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[]).unwrap();
    for x in 0..3 {
        assert_eq!(sim.tile_resource(cell(x, 0), TileResourceId(0)), Some(2));
    }
    assert_eq!(sim.tile_resource(cell(5, 0), TileResourceId(0)), Some(3));
    assert_eq!(sim.tile_resource(cell(4, 0), TileResourceId(0)), None);
    assert_eq!(sim.tile_resource(cell(3, 0), TileResourceId(1)), Some(2));
    assert_eq!(sim.tile_resource(cell(4, 0), TileResourceId(1)), Some(1));
}

#[test]
fn resource_survives_entity_slot_reuse_and_keeps_house_balances_separate() {
    let input = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[TileResource:Ore]\nCapacity=9\nInterval=1\nCells=Cell(2,2,9)\nPulse=Gather\n\
[Entity:Worker]\nEvents=Gather\n\
[Event:Gather]\nEvent=OnCustomSignal(Gather)\nEffect=Eff_TransferTileCounter(Ore,OwnerHouse,Money,2,3)\n";
    let (mut sim, symbols) = setup(input);
    sim.step(&[spawn(&symbols, "Worker", 0, 2, 2)]).unwrap();
    let old = sim.entities().next().unwrap();
    let money = symbols.counter("Money").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(6));
    assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), Some(6));
    sim.step(&[
        Command::Despawn { entity: old },
        spawn(&symbols, "Worker", 1, 2, 2),
    ])
    .unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(old, replacement);
    assert!(!sim.is_alive(old));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(6));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), money), Some(6));
    assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), Some(3));
}

#[test]
fn simultaneous_transfers_share_one_ledger_and_conserve_the_cell() {
    let input = "\
[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Money]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=5\nInterval=1000\nCells=Cell(2,2,5)\n\
[Entity:Worker]\nCounters=Cargo\nEvents=Gather\n\
[Event:Gather]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,OwnerHouse,Money,1,4),Eff_TransferTileCounter(Ore,Self,Cargo,1,4)\n";
    let (mut sim, symbols) = setup(input);
    sim.step(&[spawn(&symbols, "Worker", 0, 2, 2)]).unwrap();
    let worker = sim.entities().next().unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(worker),
            symbols.counter("Cargo").unwrap()
        ),
        Some(4)
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Money").unwrap()
        ),
        Some(1)
    );
    assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), None);
}

#[test]
fn resource_deadline_budget_retries_in_original_order() {
    let cells: Vec<_> = (0..4097)
        .map(|index| format!("Cell({},{},1)", index % 64, index / 64))
        .collect();
    let input = format!(
        "[TileResource:Ore]\nCapacity=10\nInterval=1\nGrowth=1\nCells={}\n",
        cells.join(",")
    );
    let compiled = compile_ini("resource-deadlines.ini", &input).unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..65)
                .flat_map(|y| {
                    (0..64).map(move |x| {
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell(63, 63), TileResourceId(0)), Some(2));
    assert_eq!(sim.tile_resource(cell(0, 64), TileResourceId(0)), Some(1));
    assert_eq!(sim.tile_resource_diagnostic().unwrap().frame, 1);
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell(0, 64), TileResourceId(0)), Some(2));
    assert_eq!(sim.tile_resource(cell(63, 63), TileResourceId(0)), Some(2));
    assert_eq!(sim.tile_resource_diagnostic().unwrap().frame, 2);
}

#[test]
fn insufficient_bucket_budget_preserves_the_whole_resource_transfer() {
    let mut input = String::from(
        "[Counter:Load]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
         [TileResource:Ore]\nCapacity=10\nInterval=1000\nCells=Cell(2,2,10)\n",
    );
    let mut counters = vec!["Load".to_string()];
    let mut effects = vec!["Eff_TransferTileCounter(Ore,Self,Load,1,1)".to_string()];
    for index in 0..256 {
        let name = format!("C{index:03}");
        input.push_str(&format!(
            "[Counter:{name}]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n"
        ));
        counters.push(name.clone());
        effects.push(format!("Eff_AddCounter(Self,{name},1)"));
    }
    input.push_str(&format!(
        "[Entity:Worker]\nCounters={}\nEvents=Gather\n[Event:Gather]\nEvent=OnSpawn\nEffect={}\n",
        counters.join(","),
        effects.join(",")
    ));
    let (mut sim, symbols) = setup(&input);
    sim.step(&[spawn(&symbols, "Worker", 0, 2, 2)]).unwrap();
    let worker = sim.entities().next().unwrap();
    assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), Some(10));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(worker),
            symbols.counter("Load").unwrap()
        ),
        Some(0)
    );
    assert!(
        sim.diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::EventLimit)
    );
}

#[test]
fn docked_worker_retries_after_house_storage_space_returns() {
    let input = "\
[Counter:Cargo]\nScope=Entity\nMin=0\nMax=4\nInitial=0\n\
[Counter:Money]\nScope=House\nMin=0\nMax=10\nInitial=10\n\
[Tag:Dock]\n\
[TileResource:Ore]\nCapacity=1\nInterval=1\nCells=Cell(2,2,1)\nPulse=Gather\n\
[Entity:Worker]\nCounters=Cargo\nEvents=Gather,Arrive,LoadChanged,Retry\n\
[Entity:Refinery]\nTags=Dock\n\
[Event:Gather]\nEvent=OnCustomSignal(Gather)\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,1)\n\
[Event:Arrive]\nEvent=OnCellEntered\nCondition=Cond_ValueGT(Counter(Self,Cargo),0)\nEffect=Eff_SearchArea(Self,Nearby,Unload)\n\
[Event:LoadChanged]\nEvent=OnCounterChanged(Cargo)\nCondition=Cond_ValueGT(Counter(Self,Cargo),0)\nEffect=Eff_SearchArea(Self,Nearby,Unload)\n\
[Event:Retry]\nEvent=OnCustomSignal(Retry)\nCondition=Cond_ValueGT(Counter(Self,Cargo),0)\nEffect=Eff_SearchArea(Self,Nearby,Unload)\n\
[SearchArea:Nearby]\nRadius=2\nMaxTargets=1\nIndexTag=Dock\nTargetFilter=OwnedDock\n\
[Filter:OwnedDock]\nRequireTags=Dock\nCondition=Cond_SameOwner(Self,Target)\n\
[Effect:Unload]\nSet=Transfer,Reschedule\n\
[Effect:Transfer]\nOp=Eff_TransferCounterScaled(Self,Cargo,OwnerHouse,Money,2)\n\
[Effect:Reschedule]\nOp=Eff_SignalAfter(Self,Retry,8)\n";
    let (mut sim, symbols) = setup(input);
    sim.step(&[
        spawn(&symbols, "Worker", 0, 2, 2),
        spawn(&symbols, "Refinery", 1, 3, 2),
        spawn(&symbols, "Refinery", 0, 4, 2),
    ])
    .unwrap();
    let worker = sim.entities().next().unwrap();
    let cargo = symbols.counter("Cargo").unwrap();
    let money = symbols.counter("Money").unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(worker), cargo), Some(1));
    assert_eq!(sim.tile_resource(cell(2, 2), TileResourceId(0)), None);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(10));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: money,
        delta: -2,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(worker), cargo), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(10));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), money), Some(10));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn wall_occupancy_is_released_when_a_normal_weapon_destroys_it() {
    let input = "\
[Entity:Wall]\nVitality.MaxHP=10\nFootprint=Rect(1,1)\n\
[Entity:Shooter]\nAbilities=Fire\n\
[Entity:Unit]\n\
[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut blocked, blocked_symbols) = setup(input);
    blocked
        .step(&[spawn(&blocked_symbols, "Wall", 1, 2, 2)])
        .unwrap();
    assert_eq!(
        blocked.step(&[spawn(&blocked_symbols, "Unit", 0, 2, 2)]),
        Err(StepError::InvalidPosition)
    );
    let (mut sim, symbols) = setup(input);
    sim.step(&[spawn(&symbols, "Wall", 1, 2, 2)]).unwrap();
    let wall = sim.entities().next().unwrap();
    sim.step(&[spawn(&symbols, "Shooter", 0, 0, 2)]).unwrap();
    assert!(!sim.is_alive(wall));
    sim.step(&[spawn(&symbols, "Unit", 0, 2, 2)]).unwrap();
    assert_eq!(sim.entities().count(), 2);
}

#[test]
fn batch_renewal_uses_independent_clocks_and_leaves_other_resources_alone() {
    let (mut sim, _) = setup(
        "[TileResource:Ore]
Capacity=3
Interval=1
Growth=1
GrowthBatch=Batch(5,6,1,1)
Spread=1
SpreadBatch=Batch(12,6,1,1)
Cells=Cell(2,2,2)
[TileResource:Ruby]
Capacity=3
Interval=1
Cells=Cell(0,0,1)",
    );
    for i in 1..=14 {
        sim.step(&[]).unwrap();
        let mut v = Vec::new();
        sim.visit_tile_resources(|t| v.push((t.cell, t.amount)));
        assert!(v.contains(&(cell(0, 0), 1)));
        if i < 5 {
            assert!(v.contains(&(cell(2, 2), 2)));
        }
        if i > 5 {
            assert!(v.contains(&(cell(2, 2), 3)));
        }
        if i < 12 {
            assert_eq!(v.len(), 2);
        } else if i > 12 {
            assert_eq!(v.len(), 3);
        }
    }
}
