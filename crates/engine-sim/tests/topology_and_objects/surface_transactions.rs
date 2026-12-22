// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const COMMON: &str = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=1,1\nTo=2,1\nHeight=2\nLandType=Clear\n\
[Counter:Committed]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Unit]\nLocomotor=Ground\n\
[Entity:Marker]\nOccupiesCell=no\n\
[Entity:Controller]\nEvents=Break,Repair\n\
[Event:Repair]\nEvent=OnCustomSignal(Repair)\nEffect=Eff_SetSurfaceSpan(Deck,true,Reject)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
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
        cell: CellCoord { x, y: 1 },
        template,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn(unit, 1, 7),
            spawn(marker, 2, 7),
            spawn(unit, 1, 0),
            spawn(controller, 5, 0),
        ],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
        &scene,
        &[],
    )
    .unwrap();
    (sim, unit, counter)
}

#[test]
fn reject_occupied_span_rolls_back_the_whole_bucket() {
    let ini = format!(
        "{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,false,Reject),Eff_AddCounter(OwnerHouse,Committed,1)\n"
    );
    let (sim, _, counter) = scene(&ini);
    assert_eq!(sim.entities().count(), 4);
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), counter),
        Some(0)
    );
    assert!(!sim.diagnostics().is_empty());
}

#[test]
fn destroy_then_repair_releases_both_occupancy_kinds_and_reuses_handle() {
    let ini = format!(
        "{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,false,Destroy),Eff_SignalAfter(Self,Repair,2)\n"
    );
    let (mut a, unit, _) = scene(&ini);
    let (mut b, _, _) = scene(&ini);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.entities().count(), 2);
    assert!(
        a.entities()
            .all(|id| a.spatial_pose(id).unwrap().surface_id == 0)
    );
    for _ in 0..3 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    let command = Command::SpawnOnSurface {
        template: unit,
        house: HouseId(0),
        position: center(CellCoord { x: 1, y: 1 }),
        surface_id: 7,
    };
    a.step(std::slice::from_ref(&command)).unwrap();
    b.step(&[command]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let replacement = a
        .entities()
        .find(|id| a.spatial_pose(*id).unwrap().surface_id == 7)
        .unwrap();
    assert_ne!(replacement.to_wire() >> 32, 0);
}

#[test]
fn span_reference_and_policy_are_checked_by_ini_compiler() {
    for op in [
        "Eff_SetSurfaceSpan(Missing,false,Reject)",
        "Eff_SetSurfaceSpan(Deck,false,Ignore)",
    ] {
        let ini = format!("{COMMON}[Event:Break]\nEvent=OnSpawn\nEffect={op}\n");
        assert!(compile_ini("invalid.ini", &ini).is_err());
    }
}

#[test]
fn ini_break_routes_via_second_surface_then_repair_restores_first() {
    let ini = "\
[SurfaceSpan:First]\nSurfaceId=7\nFrom=7,1\nTo=9,1\nHeight=0\nLandType=Clear\n\
[SurfaceSpan:Second]\nSurfaceId=8\nFrom=7,3\nTo=9,3\nHeight=0\nLandType=Clear\n\
[SurfaceLink:AUp]\nFrom=7,1,0\nTo=7,1,7\n\
[SurfaceLink:ADown]\nFrom=9,1,7\nTo=9,1,0\n\
[SurfaceLink:AReturnUp]\nFrom=9,1,0\nTo=9,1,7\n\
[SurfaceLink:AReturnDown]\nFrom=7,1,7\nTo=7,1,0\n\
[SurfaceLink:BUp]\nFrom=7,3,0\nTo=7,3,8\n\
[SurfaceLink:BDown]\nFrom=9,3,8\nTo=9,3,0\n\
[SurfaceLink:BReturnUp]\nFrom=9,3,0\nTo=9,3,8\n\
[SurfaceLink:BReturnDown]\nFrom=7,3,8\nTo=7,3,0\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Drive\n\
[Entity:Clock]\nOccupiesCell=no\nEvents=Arm,Break,Repair\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Break,80),Eff_SignalAfter(Self,Repair,160)\n\
[Event:Break]\nEvent=OnCustomSignal(Break)\nEffect=Eff_SetSurfaceSpan(First,false,Reject)\n\
[Event:Repair]\nEvent=OnCustomSignal(Repair)\nEffect=Eff_SetSurfaceSpan(First,true,Reject)\n";
    let compiled = compile_ini("two-bridges.ini", ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let clock = compiled.symbols.template("Clock").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..13).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: x == 8,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawn = |template, cell| InitialEntitySpawn {
        cell,
        template,
        house: HouseId(0),
        surface_id: 0,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn(mover, CellCoord { x: 5, y: 1 }),
            spawn(clock, CellCoord { x: 4, y: 4 }),
        ],
        ..InitialScene::default()
    };
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let make = || {
        Sim::try_start_on_map(
            compiled.rules.clone(),
            houses.clone(),
            Arc::clone(&map),
            &scene,
            &[],
        )
        .unwrap()
    };
    let mut a = make();
    let mut b = make();
    let id = a
        .entities()
        .find(|&id| a.template(id) == Some(mover))
        .unwrap();
    assert_eq!(
        id,
        b.entities()
            .find(|&id| b.template(id) == Some(mover))
            .unwrap()
    );
    let run = |a: &mut Sim, b: &mut Sim, destination: CellCoord, expected_surface: u16| {
        let command = Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: destination,
            append: false,
        };
        let mut seen = false;
        let mut arrived = false;
        for tick in 0..70 {
            let commands = if tick == 0 {
                std::slice::from_ref(&command)
            } else {
                &[]
            };
            a.step(commands).unwrap();
            b.step(commands).unwrap();
            assert_eq!(a.state_hash(), b.state_hash(), "frame {}", a.frame());
            let pose = a.spatial_pose(id).unwrap();
            seen |= pose.surface_id == expected_surface;
            if seen && pose.surface_id == 0 && pose.position.cell_floor() == destination {
                arrived = true;
                break;
            }
        }
        assert!(
            seen && arrived,
            "expected surface {expected_surface}, pose {:?}, diagnostics {:?}",
            a.spatial_pose(id),
            a.movement_diagnostics()
        );
    };
    let wait_until = |a: &mut Sim, b: &mut Sim, frame| {
        while a.frame() < frame {
            a.step(&[]).unwrap();
            b.step(&[]).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }
    };
    run(&mut a, &mut b, CellCoord { x: 11, y: 1 }, 7);
    wait_until(&mut a, &mut b, 85);
    run(&mut a, &mut b, CellCoord { x: 5, y: 1 }, 8);
    wait_until(&mut a, &mut b, 165);
    run(&mut a, &mut b, CellCoord { x: 11, y: 1 }, 7);
}

#[test]
fn closing_surface_cancels_a_nonexclusive_inflight_destination() {
    let ini = "\
[SurfaceSpan:Start]\nSurfaceId=7\nFrom=0,0\nTo=0,0\nHeight=0\nLandType=Clear\n\
[SurfaceSpan:End]\nSurfaceId=7\nFrom=1,0\nTo=1,0\nHeight=0\nLandType=Clear\n\
[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.125\n\
[Entity:Walker]\nLocomotor=Drive\nOccupiesCell=no\n\
[Entity:Clock]\nOccupiesCell=no\nEvents=Arm,Close,Repair\n\
[Counter:Closed]\nScope=House\nMin=0\nMax=1\nInitial=0\n\
[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Close,3),Eff_SignalAfter(Self,Repair,15)\n\
[Event:Close]\nEvent=OnCustomSignal(Close)\nEffect=Eff_SetSurfaceSpan(End,false,Reject),Eff_AddCounter(OwnerHouse,Closed,1)\n\
[Event:Repair]\nEvent=OnCustomSignal(Repair)\nEffect=Eff_SetSurfaceSpan(End,true,Reject)\n";
    let compiled = compile_ini("nonexclusive-close.ini", ini).unwrap();
    let walker = compiled.symbols.template("Walker").unwrap();
    let clock = compiled.symbols.template("Clock").unwrap();
    let closed = compiled.symbols.counter("Closed").unwrap();
    let spawn = |template, x, surface_id| InitialEntitySpawn {
        cell: CellCoord { x, y: 0 },
        template,
        house: HouseId(0),
        surface_id,
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(walker, 0, 7), spawn(clock, 2, 0)],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
        &scene,
        &[],
    )
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(walker))
        .unwrap();
    let movement = Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: engine_map::SurfaceNode {
            cell: CellCoord { x: 1, y: 0 },
            surface: engine_map::SurfaceId(7),
        },
        append: false,
    };
    let initial = sim.position(id).unwrap();
    sim.step(std::slice::from_ref(&movement)).unwrap();
    let mut departed_before_close = sim.position(id).unwrap() != initial;
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::House(HouseId(0)), closed) == Some(0) {
            departed_before_close |= sim.position(id).unwrap() != initial;
        }
    }
    assert!(
        departed_before_close,
        "the close must interrupt a moving unit"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), closed), Some(1));
    assert!(sim.is_alive(id));
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 0, y: 0 }
    );
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[movement]).unwrap();
    for _ in 0..25 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(id).unwrap().surface_id, 7);
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
}

#[test]
fn simultaneous_span_writes_reject_occupied_and_are_name_independent() {
    let build = |disable: &str, enable: &str| {
        let base = COMMON.replace(
            "Events=Break,Repair",
            &format!("Events={disable},{enable},Repair"),
        );
        let ini = format!(
            "{base}\
[Event:{disable}]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,false,Destroy),Eff_AddCounter(OwnerHouse,Committed,1)\n\
[Event:{enable}]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Deck,true,Reject),Eff_AddCounter(OwnerHouse,Committed,1)\n"
        );
        scene(&ini)
    };
    let (first, _, first_counter) = build("A", "Z");
    let (renamed, _, renamed_counter) = build("Z", "A");
    for (sim, counter) in [(&first, first_counter), (&renamed, renamed_counter)] {
        assert_eq!(sim.entities().count(), 4);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(0)
        );
        assert_eq!(
            sim.entities()
                .filter(|&id| sim.spatial_pose(id).unwrap().surface_id == 7)
                .count(),
            2
        );
        assert_eq!(sim.diagnostics().len(), 1);
        assert_eq!(
            sim.diagnostics()[0].kind,
            engine_sim::DiagnosticKind::InvalidTopology
        );
    }
}
