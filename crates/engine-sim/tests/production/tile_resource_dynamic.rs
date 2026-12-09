// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TileResourceId, compile_ini};
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, InitialEntitySpawn, InitialScene,
    InitialTileResource, MAX_ACTIVE_TILE_RESOURCES, Position, SceneInitError, SceneProblem,
    ScopeTarget, Sim,
};

fn world() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..3).map(move |x| {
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
    )
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(template: engine_schema::TemplateId) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: position(1, 1),
    }
}

fn setup(ini: &str) -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("dynamic-resource.ini", ini).unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

#[test]
fn late_dynamic_insert_uses_absolute_due_and_caps_additions() {
    let ini = "[TileResource:Ore]\nCapacity=5\nInterval=3\nGrowth=1\n\
[Entity:Seeder]\nEvents=Arm,Seed\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Seed,5)\n\
[Event:Seed]\nEvent=OnCustomSignal(Seed)\nEffect=Eff_AddTileResource(Self,Ore,2),Eff_AddTileResource(Self,Ore,2)\n";
    let (mut first, symbols) = setup(ini);
    let (mut replay, _) = setup(ini);
    let command = spawn(symbols.template("Seeder").unwrap());
    let cell = CellCoord { x: 1, y: 1 };
    for frame in 1..=10 {
        let commands = if frame == 1 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        first.step(commands).unwrap();
        replay.step(commands).unwrap();
        assert_eq!(first.state_hash(), replay.state_hash());
        let expected = match frame {
            1..=5 => None,
            6..=8 => Some(4),
            _ => Some(5),
        };
        assert_eq!(
            first.tile_resource(cell, TileResourceId(0)),
            expected,
            "frame {frame}"
        );
    }
}

#[test]
fn depletion_removes_entry_then_reseeding_arms_a_new_deadline() {
    let ini = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=10\nInterval=5\nGrowth=1\nCells=Cell(1,1,2)\n\
[Entity:Worker]\nCounters=Cargo\nEvents=Gather,Arm,Seed\n\
[Event:Gather]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,2)\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Seed,2)\n\
[Event:Seed]\nEvent=OnCustomSignal(Seed)\nEffect=Eff_AddTileResource(Self,Ore,3)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[spawn(symbols.template("Worker").unwrap())])
        .unwrap();
    let cell = CellCoord { x: 1, y: 1 };
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), None);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(3));
    for _ in 4..=7 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(3));
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(4));
}

#[test]
fn adding_to_existing_stock_keeps_its_original_due() {
    let ini = "[TileResource:Ore]\nCapacity=10\nInterval=3\nGrowth=1\n\
[Entity:Seeder]\nEvents=Start,Boost\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_AddTileResource(Self,Ore,1),Eff_SignalAfter(Self,Boost,2)\n\
[Event:Boost]\nEvent=OnCustomSignal(Boost)\nEffect=Eff_AddTileResource(Self,Ore,2)\n";
    let (mut sim, symbols) = setup(ini);
    let cell = CellCoord { x: 1, y: 1 };
    sim.step(&[spawn(symbols.template("Seeder").unwrap())])
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(3));
    sim.step(&[]).unwrap();
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(4));
}

#[test]
fn seeded_resource_outlives_its_source() {
    let ini = "[TileResource:Ore]\nCapacity=10\nInterval=3\nGrowth=1\n\
[Entity:Seeder]\nEvents=Seed\n\
[Event:Seed]\nEvent=OnSpawn\nEffect=Eff_AddTileResource(Self,Ore,2),Eff_DestroyEntity(Self)\n";
    let (mut sim, symbols) = setup(ini);
    let cell = CellCoord { x: 1, y: 1 };
    sim.step(&[spawn(symbols.template("Seeder").unwrap())])
        .unwrap();
    assert!(sim.entities().next().is_none());
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(2));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.tile_resource(cell, TileResourceId(0)), Some(3));
}

#[test]
fn same_bucket_harvest_uses_prestate_then_adds_and_clamps() {
    let ini = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=5\nInterval=100\nCells=Cell(1,1,3)\n\
[Entity:Worker]\nCounters=Cargo\nEvents=Act\n\
[Event:Act]\nEvent=OnSpawn\nEffect=Eff_AddTileResource(Self,Ore,4),Eff_TransferTileCounter(Ore,Self,Cargo,1,5)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[spawn(symbols.template("Worker").unwrap())])
        .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(entity),
            symbols.counter("Cargo").unwrap()
        ),
        Some(3)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 1, y: 1 }, TileResourceId(0)),
        Some(4)
    );
}

#[test]
fn same_bucket_addition_cannot_be_harvested_and_rule_names_do_not_order_effects() {
    let ini = |gather: &str, seed: &str| {
        format!(
            "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=5\nInterval=100\n\
[Entity:Worker]\nCounters=Cargo\nEvents={gather},{seed}\n\
[Event:{gather}]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,5)\n\
[Event:{seed}]\nEvent=OnSpawn\nEffect=Eff_AddTileResource(Self,Ore,4)\n"
        )
    };
    for text in [ini("A", "Z"), ini("Z", "A")] {
        let (mut sim, symbols) = setup(&text);
        sim.step(&[spawn(symbols.template("Worker").unwrap())])
            .unwrap();
        let worker = sim.entities().next().unwrap();
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(worker),
                symbols.counter("Cargo").unwrap()
            ),
            Some(0)
        );
        assert_eq!(
            sim.tile_resource(CellCoord { x: 1, y: 1 }, TileResourceId(0)),
            Some(4)
        );
    }
}

#[test]
fn event_budget_rejection_does_not_place_resource_or_counters() {
    let mut ini = String::from("[TileResource:Ore]\nCapacity=10\nInterval=10\n");
    let mut names = Vec::new();
    let mut ops = vec!["Eff_AddTileResource(Self,Ore,1)".to_owned()];
    for n in 0..256 {
        let name = format!("C{n:03}");
        ini.push_str(&format!(
            "[Counter:{name}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"
        ));
        names.push(name.clone());
        ops.push(format!("Eff_AddCounter(Self,{name},1)"));
    }
    ini.push_str(&format!(
        "[Entity:Seeder]\nCounters={}\nEvents=Seed\n[Event:Seed]\nEvent=OnSpawn\nEffect={}\n",
        names.join(","),
        ops.join(",")
    ));
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[spawn(symbols.template("Seeder").unwrap())])
        .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 1, y: 1 }, TileResourceId(0)),
        None
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(entity),
            symbols.counter("C000").unwrap()
        ),
        Some(0)
    );
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit)
    );
}

#[test]
fn full_resource_quota_rejects_whole_bucket_and_reuses_depleted_slot() {
    let ini = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Award]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=10\nInterval=1000\n\
[Entity:Seeder]\nEvents=Seed,Retry\n\
[Event:Seed]\nEvent=OnSpawn\nEffect=Eff_AddTileResource(Self,Ore,1),Eff_AddCounter(OwnerHouse,Award,1)\n\
[Event:Retry]\nEvent=OnPeriodicTick(1)\nEffect=Eff_AddTileResource(Self,Ore,1),Eff_AddCounter(OwnerHouse,Award,1)\n\
[Entity:Worker]\nCounters=Cargo\nEvents=Gather\n\
[Event:Gather]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,1)\n";
    let compiled = compile_ini("quota.ini", ini).unwrap();
    let resources = (0..MAX_ACTIVE_TILE_RESOURCES)
        .map(|n| InitialTileResource {
            cell: CellCoord {
                x: (n % 257) as i32,
                y: (n / 257) as i32,
            },
            resource: TileResourceId(0),
            amount: 1,
        })
        .collect();
    let empty = CellCoord { x: 1, y: 255 };
    let scene = InitialScene {
        resources,
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: empty,
            template: compiled.symbols.template("Seeder").unwrap(),
            house: HouseId(0),
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..256)
                .flat_map(|y| {
                    (0..257).map(move |x| {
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
    let award = compiled.symbols.counter("Award").unwrap();
    let worker = compiled.symbols.template("Worker").unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    assert_eq!(sim.tile_resource(empty, TileResourceId(0)), None);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), award), Some(0));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::TileCapacityLimit)
    );
    sim.step(&[Command::Spawn {
        template: worker,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 0, y: 0 }, TileResourceId(0)),
        None
    );
    assert_eq!(sim.tile_resource(empty, TileResourceId(0)), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), award), Some(1));
}

#[test]
fn full_quota_can_recycle_a_slot_within_the_same_bucket() {
    let ini = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=10\nInterval=1000\n\
[CellQuery:EmptyNearby]\nRadius=1\nShape=Square\nIncludeCenter=no\nLandTypes=Clear\n\
Blocked=No\nOccupancy=Any\nResourceFilter=Empty\nMaxCandidates=9\nMaxTargets=1\nOrder=RowMajor\nSeed=0\n\
[Effect:Seed]\nOp=Eff_AddTileResource(TargetCell,Ore,1)\n\
[Entity:Worker]\nCounters=Cargo\nEvents=MoveOre\n\
[Event:MoveOre]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Cargo,1,1),Eff_SearchCells(Self,EmptyNearby,Seed)\n";
    let compiled = compile_ini("net-quota.ini", ini).unwrap();
    let resources = (0..MAX_ACTIVE_TILE_RESOURCES)
        .map(|n| InitialTileResource {
            cell: CellCoord {
                x: (n % 257) as i32,
                y: (n / 257) as i32,
            },
            resource: TileResourceId(0),
            amount: 1,
        })
        .collect();
    let source = CellCoord { x: 0, y: 255 };
    let destination = CellCoord { x: 1, y: 255 };
    let scene = InitialScene {
        resources,
        spawns: vec![InitialEntitySpawn {
            surface_id: 0,
            cell: source,
            template: compiled.symbols.template("Worker").unwrap(),
            house: HouseId(0),
            facing: 0,
            health_override: None,
        }],
        ..InitialScene::default()
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..256)
                .flat_map(|y| {
                    (0..257).map(move |x| {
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
    let cargo = compiled.symbols.counter("Cargo").unwrap();
    let sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
        &scene,
        &[],
    )
    .unwrap();
    let worker = sim.entities().next().unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(worker), cargo), Some(1));
    assert_eq!(sim.tile_resource(source, TileResourceId(0)), None);
    assert_eq!(sim.tile_resource(destination, TileResourceId(0)), Some(1));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn zero_initial_resource_still_participates_in_duplicate_validation() {
    let compiled = compile_ini(
        "duplicate.ini",
        "[TileResource:Ore]\nCapacity=5\nInterval=4\nCells=Cell(1,1,0)\n",
    )
    .unwrap();
    let scene = InitialScene {
        resources: vec![InitialTileResource {
            cell: CellCoord { x: 1, y: 1 },
            resource: TileResourceId(0),
            amount: 1,
        }],
        ..InitialScene::default()
    };
    let result = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(),
        &scene,
        &[],
    );
    assert!(matches!(
        result,
        Err(SceneInitError::Resource {
            index: 0,
            problem: SceneProblem::DuplicateResource(TileResourceId(0), _)
        })
    ));
}
