// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Layer,
    Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Entered]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Unit]\nLocomotor=Ground\nEvents=Entered\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Entered]\nEvent=OnCellEntered\nEffect=Eff_AddCounter(OwnerHouse,Entered,1)\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self)\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn map(width: i32, land: u8) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: land,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn pos(c: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(c.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(c.y) << 32) + (1 << 31)),
    }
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
fn cross_cell_contact_awards_entering_house_once_and_keeps_cell_entered() {
    let compiled = compile_ini("cell-contact.ini", INI).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let entered = compiled.symbols.counter("Entered").unwrap();
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(0, 1)),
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
        map(8, 0),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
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
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), credits),
        Some(0)
    );
    assert!(
        sim.counter(ScopeTarget::House(HouseId(0)), entered)
            .unwrap()
            > 0
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(box_type)));
}

#[test]
fn authored_spawn_shares_a_cell_without_counting_as_a_crossing() {
    let compiled = compile_ini("cell-contact.ini", INI).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 1),
                template: unit,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 1),
                template: box_type,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, houses(), map(8, 0), &scene, &[]).unwrap();
    assert_eq!(sim.entities().count(), 2);
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(0)
    );
}

#[test]
fn moving_nonexclusive_receiver_crosses_occupied_cell() {
    let ini = INI.replace(
        "[Entity:Box]\nOccupiesCell=no",
        "[Entity:Box]\nOccupiesCell=no\nLocomotor=Ground",
    );
    let compiled = compile_ini("moving-receiver.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(2, 1)),
        },
        Command::Spawn {
            template: box_type,
            house: HouseId(1),
            position: pos(cell(0, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(8, 0),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(box_type))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![actor],
        target: cell(4, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), credits),
        Some(0)
    );
}

#[test]
fn nonexclusive_move_accepts_the_occupied_cell_as_its_destination() {
    let ini = INI.replace(
        "[Entity:Box]\nOccupiesCell=no",
        "[Entity:Box]\nOccupiesCell=no\nLocomotor=Ground",
    );
    let compiled = compile_ini("moving-direct-contact.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let setup = [
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: pos(cell(2, 1)),
        },
        Command::Spawn {
            template: box_type,
            house: HouseId(1),
            position: pos(cell(0, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(8, 0),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(box_type))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![actor],
        target: cell(2, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        if !sim.is_alive(actor) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(actor));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
}

#[test]
fn water_crate_uses_data_driven_water_surface() {
    let ini = INI.replace(
        "Mode=Ground\nSpeedPerTick=1",
        "Mode=Ground\nSpeedPerTick=1\nSurfaces=Water",
    );
    let ini = ini.replace("[Entity:Box]", "[Entity:Box]\nFootprint.Surfaces=Water");
    let compiled = compile_ini("water-contact.ini", &ini).unwrap();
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
            position: pos(cell(2, 1)),
        },
    ];
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        houses(),
        map(8, 3),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let actor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .unwrap();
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
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
}

#[test]
fn same_frame_entrants_compete_for_one_reward() {
    let ini = INI.replace(
        "[Entity:Unit]\nLocomotor=Ground",
        "[Entity:Unit]\nOccupiesCell=no\nLocomotor=Ground",
    );
    let compiled = compile_ini("competing-contact.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let box_type = compiled.symbols.template("Box").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let scene = InitialScene {
        spawns: vec![
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(0, 1),
                template: unit,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(0, 1),
                template: unit,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                surface_id: 0,
                cell: cell(1, 1),
                template: box_type,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(8, 0), &scene, &[]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let old_box = ids[2];
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: cell(1, 1),
            append: false,
        },
        Command::Move {
            house: HouseId(1),
            entities: vec![ids[1]],
            target: cell(1, 1),
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..8 {
        if !sim.is_alive(old_box) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(old_box));
    assert_eq!(
        sim.position(ids[0]).map(Position::cell_floor),
        Some(cell(1, 1))
    );
    assert_eq!(
        sim.position(ids[1]).map(Position::cell_floor),
        Some(cell(1, 1))
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(7)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), credits),
        Some(0)
    );
}

#[test]
fn derived_event_budget_rejects_entire_contact_bucket() {
    let counters = (0..257)
        .map(|i| format!("[Counter:C{i:03}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect::<String>();
    let extra = (0..257)
        .map(|i| format!("Eff_AddCounter(Self,C{i:03},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "{counters}{}",
        INI.replace(
            "Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self)",
            &format!("Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self),{extra}")
        )
    );
    let compiled = compile_ini("contact-budget.ini", &ini).unwrap();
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
        map(8, 0),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(1, 1),
        append: false,
    }])
    .unwrap();
    let mut rejected = sim
        .diagnostics()
        .iter()
        .any(|d| d.kind == DiagnosticKind::EventLimit);
    for _ in 0..8 {
        if rejected {
            break;
        }
        sim.step(&[]).unwrap();
        rejected = sim
            .diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit);
    }
    assert!(rejected);
    assert!(sim.is_alive(ids[1]));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(0)
    );
}

#[test]
fn landing_nonexclusive_receiver_keeps_occupied_cell_and_triggers_contact() {
    let ini = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Locomotor:Fall]\nMode=Flight\nSpeedPerTick=0.78125\nGravity=0.5\n\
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
        map(5, 0),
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
        map(5, 0),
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
[Locomotor:Move]\nMode=Ground\nSpeedPerTick=1\n\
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
        map(5, 0),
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
