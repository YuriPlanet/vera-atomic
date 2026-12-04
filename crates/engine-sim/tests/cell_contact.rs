// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position,
    ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str = "\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Counter:Entered]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Locomotor:Ground]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Unit]\nLocomotor=Ground\nEvents=Entered\n\
[Entity:Box]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Entered]\nEvent=OnCellEntered\nEffect=Eff_AddCounter(OwnerHouse,Entered,1)\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Credits,7),Eff_DestroyEntity(Self)\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn map(land: u8) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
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
        map(0),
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
                cell: cell(1, 1),
                template: unit,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                cell: cell(1, 1),
                template: box_type,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let sim = Sim::try_start_on_map(compiled.rules, houses(), map(0), &scene, &[]).unwrap();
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
        map(0),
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
        map(0),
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
        "Mode=GroundTrack\nSpeed=1",
        "Mode=GroundTrack\nSpeed=1\nSurfaces=Water",
    );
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
        map(3),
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
                cell: cell(0, 1),
                template: unit,
                house: HouseId(0),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                cell: cell(0, 1),
                template: unit,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
            InitialEntitySpawn {
                cell: cell(1, 1),
                template: box_type,
                house: HouseId(1),
                facing: 0,
                health_override: None,
            },
        ],
        ..InitialScene::default()
    };
    let mut sim = Sim::try_start_on_map(compiled.rules, houses(), map(0), &scene, &[]).unwrap();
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
        map(0),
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
