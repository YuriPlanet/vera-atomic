// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TileResourceId, compile_ini};
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim};

const INI: &str = include_str!("../fixtures/cell-query.ini");

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("cell-query.ini", input).unwrap();
    let cells = (0..3)
        .flat_map(|y| {
            (0..3).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: (x, y) == (1, 0),
                        land_type: if (x, y) == (0, 0) { 3 } else { 0 },
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(symbols: &Symbols, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, y),
    }
}

#[test]
fn query_filters_prestate_and_rebinds_only_each_selected_cell() {
    let (mut sim, symbols) = setup(INI);
    sim.step(&[
        spawn(&symbols, "Emitter", 1, 1),
        spawn(&symbols, "Blocker", 0, 1),
    ])
    .unwrap();
    let ore = TileResourceId(0);
    assert_eq!(sim.tile_resource(CellCoord { x: 2, y: 0 }, ore), Some(3));
    assert_eq!(sim.tile_resource(CellCoord { x: 2, y: 1 }, ore), Some(7));
    assert_eq!(sim.tile_resource(CellCoord { x: 0, y: 2 }, ore), Some(7));
    assert_eq!(sim.tile_resource(CellCoord { x: 1, y: 2 }, ore), None);
    assert_eq!(sim.active_tile_effects(), 2);
    let emitter = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Emitter"))
        .unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(emitter),
            symbols.counter("Marks").unwrap()
        ),
        Some(2)
    );
}

#[test]
fn nested_query_can_use_the_outer_target_cell_without_losing_subject() {
    let nested = INI.replace("Set=Grow,Paint,Record", "Set=Nested,Paint,Record")
        + "\n[Effect:Nested]\nOp=Eff_SearchCells(TargetCell,Here,Grow)\n\
           [CellQuery:Here]\nRadius=0\nShape=Circle\nIncludeCenter=yes\nLandTypes=Clear\n\
           Blocked=No\nOccupancy=Empty\nResourceFilter=Empty\nMaxCandidates=1\n\
           MaxTargets=1\nOrder=RowMajor\nSeed=0\n";
    let (mut sim, symbols) = setup(&nested);
    sim.step(&[
        spawn(&symbols, "Emitter", 1, 1),
        spawn(&symbols, "Blocker", 0, 1),
    ])
    .unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 2, y: 1 }, TileResourceId(0)),
        Some(7)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 0, y: 2 }, TileResourceId(0)),
        Some(7)
    );
    let emitter = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Emitter"))
        .unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(emitter),
            symbols.counter("Marks").unwrap()
        ),
        Some(2)
    );
}

#[test]
fn resource_presence_and_circle_geometry_use_actual_map_cells() {
    let present = INI.replace("ResourceFilter=Empty", "ResourceFilter=Present(Ore)");
    let (mut sim, symbols) = setup(&present);
    sim.step(&[spawn(&symbols, "Emitter", 1, 1)]).unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 2, y: 0 }, TileResourceId(0)),
        Some(10)
    );
    assert_eq!(sim.active_tile_effects(), 1);

    let circle = INI
        .replace("Shape=Square", "Shape=Circle")
        .replace("MaxTargets=2", "MaxTargets=9");
    let (mut sim, symbols) = setup(&circle);
    sim.step(&[spawn(&symbols, "Emitter", 1, 1)]).unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 0, y: 1 }, TileResourceId(0)),
        Some(7)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 2, y: 1 }, TileResourceId(0)),
        Some(7)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 1, y: 2 }, TileResourceId(0)),
        Some(7)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 0, y: 2 }, TileResourceId(0)),
        None
    );
    assert_eq!(sim.active_tile_effects(), 3);
}

#[test]
fn empty_resource_filter_differs_from_absent_specific_resource() {
    let with_other = INI.replace("MaxTargets=2", "MaxTargets=1")
        + "\n[TileResource:Gem]\nCapacity=20\nInterval=100\nLandTypes=Clear\nCells=Cell(0,1,5)\n";
    let absent = with_other.replace("ResourceFilter=Empty", "ResourceFilter=Absent(Ore)");
    let (mut a, symbols) = setup(&absent);
    let (mut b, _) = setup(&with_other);
    let command = spawn(&symbols, "Emitter", 1, 1);
    a.step(std::slice::from_ref(&command)).unwrap();
    b.step(std::slice::from_ref(&command)).unwrap();
    // Gem sorts before Ore in the same resource namespace.
    let ore = TileResourceId(1);
    assert_eq!(a.tile_resource(CellCoord { x: 0, y: 1 }, ore), Some(7));
    assert_eq!(b.tile_resource(CellCoord { x: 0, y: 1 }, ore), None);
}

#[test]
fn empty_occupancy_includes_indexed_nonexclusive_entities() {
    let fixture = INI.replace("\r\n", "\n");
    assert_eq!(fixture.matches("[Entity:Blocker]\n").count(), 1);
    let input = fixture.replace("[Entity:Blocker]\n", "[Entity:Blocker]\nOccupiesCell=no\n");
    let compiled = compile_ini("nonexclusive-probe.ini", &input).unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    assert_eq!(
        compiled.rules.templates()[blocker.0 as usize].occupancy,
        engine_schema::CellOccupancy::NonExclusive
    );
    let (mut sim, symbols) = setup(&input);
    sim.step(&[
        spawn(&symbols, "Emitter", 1, 1),
        spawn(&symbols, "Blocker", 0, 1),
    ])
    .unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 0, y: 1 }, TileResourceId(0)),
        None
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 2, y: 1 }, TileResourceId(0)),
        Some(7)
    );
}

#[test]
fn local_candidate_limit_truncates_but_global_budget_rejects_the_whole_bucket() {
    let limited = INI.replace("MaxCandidates=9", "MaxCandidates=3");
    let (mut sim, symbols) = setup(&limited);
    sim.step(&[spawn(&symbols, "Emitter", 1, 1)]).unwrap();
    assert_eq!(sim.active_tile_effects(), 0);
    assert!(sim.diagnostics().is_empty());

    let fixture = INI.replace("\r\n", "\n");
    assert_eq!(fixture.matches("LandTypes=Clear\nBlocked=No").count(), 1);
    let huge = fixture.replace("Radius=1", "Radius=64")
        .replace("LandTypes=Clear\nBlocked=No", "LandTypes=Water\nBlocked=Yes")
        .replace("MaxCandidates=9", "MaxCandidates=16641")
        .replace("Effect=Eff_SearchCells(Self,Near,Mark),Eff_AddTileResource(TargetCell,Ore,3)",
            "Effect=Eff_SearchCells(Self,Near,Mark),Eff_SearchCells(Self,Near,Mark),Eff_SearchCells(Self,Near,Mark),Eff_SearchCells(Self,Near,Mark),Eff_AddCounter(Global,Pulses,1)");
    let compiled = compile_ini("large-query-probe.ini", &huge).unwrap();
    let query = compiled.rules.cell_queries[0];
    assert_eq!(query.radius, 64);
    assert_eq!(query.max_candidates, 16641);
    assert_eq!(query.blocked, engine_schema::CellBlockFilter::Yes);
    assert!(query.land_types.contains(engine_schema::LandType::Water));
    assert!(!query.land_types.contains(engine_schema::LandType::Clear));
    assert_eq!(huge.matches("Eff_SearchCells(Self,Near,Mark)").count(), 4);
    let (mut sim, symbols) = setup(&huge);
    sim.step(&[spawn(&symbols, "Emitter", 1, 1)]).unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EffectWorkLimit)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Global, symbols.counter("Pulses").unwrap()),
        Some(0)
    );
    assert_eq!(sim.active_tile_effects(), 0);
}

#[test]
fn same_seed_replays_and_sequence_children_are_rejected() {
    let random = INI.replace("Order=RowMajor", "Order=DeterministicRandom");
    let (mut a, symbols) = setup(&random);
    let (mut b, _) = setup(&random);
    let command = spawn(&symbols, "Emitter", 1, 1);
    for frame in 0..8 {
        let commands = if frame == 0 {
            std::slice::from_ref(&command)
        } else {
            &[]
        };
        a.step(commands).unwrap();
        b.step(commands).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    let staged = INI.replace("Set=Grow,Paint,Record", "Sequence=Grow,Paint,Record");
    let compiled = compile_ini("cell-query-sequence.ini", &staged).unwrap();
    let cells = (0..3)
        .flat_map(|y| {
            (0..3).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        land_type: 0,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let err = match Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    ) {
        Ok(_) => panic!("staged cell-query child must be rejected"),
        Err(err) => err,
    };
    assert!(err.details.iter().any(|detail| matches!(
        detail.reason,
        engine_sim::RuntimeUnsupportedReason::Effect(engine_sim::RuntimeUnsupportedEffect::Graph(
            _
        ))
    )));
}
