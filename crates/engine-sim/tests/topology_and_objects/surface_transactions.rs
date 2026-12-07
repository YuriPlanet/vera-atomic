// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position, ScopeTarget, Sim};
use std::sync::Arc;

const COMMON: &str = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,1\nTo=2,1\nHeight=2\nLandType=Clear\n\
[Counter:Committed]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Ground]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Unit]\nLocomotor=Ground\n\
[Entity:Marker]\nOccupiesCell=no\n\
[Entity:Controller]\nEvents=Break,Repair\n\
[Event:Repair]\nEvent=OnCustomSignal(Repair)\nEffect=Eff_SetSurfaceSpan(Deck,true,Reject)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(StaticMap::from_cells((0..4).flat_map(|y| (0..6).map(move |x| (
        CellCoord { x, y }, TerrainCell { height: 0, blocked: false, edges: 15, land_type: 0 }
    ))).collect()).unwrap())
}

fn center(cell: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

fn scene(ini: &str) -> (Sim, engine_schema::TemplateId, engine_schema::CounterId) {
    let compiled = compile_ini("surface-transactions.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let marker = compiled.symbols.template("Marker").unwrap();
    let controller = compiled.symbols.template("Controller").unwrap();
    let counter = compiled.symbols.counter("Committed").unwrap();
    let spawn = |template, x, surface_id| InitialEntitySpawn {
        cell: CellCoord { x, y: 1 }, template, house: HouseId(0), surface_id,
        facing: 0, health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(unit, 1, 7), spawn(marker, 2, 7), spawn(unit, 1, 0), spawn(controller, 5, 0)],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, vec![HouseSetup { side: 0, alliance: 0 }], map(), &scene, &[]).unwrap();
    (sim, unit, counter)
}

#[test]
fn reject_occupied_span_rolls_back_the_whole_bucket() {
    let ini = format!("{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,false,Reject),Eff_AddCounter(OwnerHouse,Committed,1)\n");
    let (sim, _, counter) = scene(&ini);
    assert_eq!(sim.entities().count(), 4);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), counter), Some(0));
    assert!(!sim.diagnostics().is_empty());
}

#[test]
fn destroy_then_repair_releases_both_occupancy_kinds_and_reuses_handle() {
    let ini = format!("{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,false,Destroy),Eff_SignalAfter(Self,Repair,2)\n");
    let (mut a, unit, _) = scene(&ini);
    let (mut b, _, _) = scene(&ini);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.entities().count(), 2);
    assert!(a.entities().all(|id| a.spatial_pose(id).unwrap().surface_id == 0));
    for _ in 0..3 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    let command = Command::SpawnOnSurface { template: unit, house: HouseId(0), position: center(CellCoord { x: 1, y: 1 }), surface_id: 7 };
    a.step(std::slice::from_ref(&command)).unwrap();
    b.step(&[command]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let replacement = a.entities().find(|id| a.spatial_pose(*id).unwrap().surface_id == 7).unwrap();
    assert_ne!(replacement.to_wire() >> 32, 0);
}

#[test]
fn span_reference_and_policy_are_checked_by_ini_compiler() {
    for op in ["Eff_SetSurfaceSpan(Missing,false,Reject)", "Eff_SetSurfaceSpan(Deck,false,Ignore)"] {
        let ini = format!("{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect={op}\n");
        assert!(compile_ini("invalid.ini", &ini).is_err());
    }
}
