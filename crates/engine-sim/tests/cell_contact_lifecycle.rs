// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, InitialScene, Layer, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn pos(c: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(c.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(c.y) << 32) + (1 << 31)),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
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
fn houses() -> Vec<HouseSetup> {
    vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ]
}

#[test]
fn landing_nonexclusive_receiver_keeps_occupied_cell_and_triggers_contact() {
    let ini = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeed=0.5\nMinSpeed=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Locomotor:Fall]\nMode=Flight\nSpeed=0.5\nGravity=0.5\n\
[Status:Falling]\nOverrideLocomotor=Fall\n\
[Entity:Unit]\n\
[Entity:Plane]\nOccupiesCell=no\nLocomotor=Air\nEvents=Fall,Touch\n\
[Event:Fall]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,Falling)\n\
[Event:Touch]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Credits,7)\n";
    let compiled = compile_ini("landing-contact.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let plane_type = compiled.symbols.template("Plane").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(2, 2)),
        },
        Command::Spawn {
            template: plane_type,
            house: HouseId(1),
            position: pos(cell(2, 2)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let plane = sim
        .entities()
        .find(|&id| sim.template(id) == Some(plane_type))
        .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Ground);
    assert_eq!(
        sim.position(plane).map(Position::cell_floor),
        Some(cell(2, 2))
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
}

#[test]
fn container_exit_emits_contact_as_a_derived_event() {
    let ini = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Host]\nContainer.Capacity=1\n\
[Entity:Unit]\nEvents=Board,Exit\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[SearchArea:FindHost]\nRadius=4\nMaxTargets=1\nIndexTag=Host\n\
[Event:Board]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,FindHost,Load)\n\
[Effect:Load]\nOp=Eff_EnterContainer(Self,Target)\n\
[Event:Exit]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ExitContainer(Self)\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("exit-contact.ini", ini).unwrap();
    let host = compiled.symbols.template("Host").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let setup = [
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: pos(cell(2, 2)),
        },
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(0, 2)),
        },
        Command::Spawn {
            template: box_type,
            house: HouseId(1),
            position: pos(cell(2, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
    let crate_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(box_type))
        .unwrap();
    assert!(sim.spatial_pose(actor).is_none());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(actor),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(
        sim.position(actor).map(Position::cell_floor),
        Some(cell(2, 1))
    );
    assert!(!sim.is_alive(crate_id));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
}

#[test]
fn destroyed_receiver_slot_reuse_does_not_keep_stale_membership() {
    let ini = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Move]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Unit]\nLocomotor=Move\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("reuse-contact.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(0, 1)),
        },
        Command::Spawn {
            template: box_type,
            house: HouseId(1),
            position: pos(cell(1, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (actor, old_box) = (ids[0], ids[1]);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: cell(2, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(old_box));
    sim.step(&[Command::Spawn {
        template: box_type,
        house: HouseId(1),
        position: pos(cell(3, 1)),
    }])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == Some(box_type))
        .unwrap();
    assert_ne!(old_box, replacement);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: cell(4, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(replacement));
    assert!(!sim.is_alive(old_box));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(14)
    );
}
