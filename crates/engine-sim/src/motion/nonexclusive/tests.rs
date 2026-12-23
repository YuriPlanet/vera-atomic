// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{SurfaceId, SurfaceNode, TerrainCell};
fn node(cell: CellCoord, id: u16) -> SurfaceNode {
    SurfaceNode {
        cell,
        surface: SurfaceId(id),
    }
}
use engine_schema::compile_ini;

#[test]
fn batch_contacts_use_all_new_cells_and_charge_before_publishing() {
    let ini = "[Counter:Score]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Receiver]\nOccupiesCell=no\nEvents=Touch\n\
[Entity:Unit]\n\
[Event:Touch]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Score,1)\n";
    let compiled = compile_ini("batch-contact.ini", ini).unwrap();
    let receiver = compiled.symbols.template("Receiver").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let spawn = |x, template| InitialEntitySpawn {
        surface_id: 0,
        cell: CellCoord { x, y: 0 },
        template,
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(1, receiver), spawn(0, unit), spawn(3, unit)],
        ..InitialScene::default()
    };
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
    let handles: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let (receiver, first, second) = (handles[0], handles[1], handles[2]);
    let departures = [receiver, first, second];
    let arrivals = [
        (receiver, node(CellCoord { x: 2, y: 0 }, 0)),
        (first, node(CellCoord { x: 2, y: 0 }, 0)),
        (second, node(CellCoord { x: 1, y: 0 }, 0)),
    ];
    let mut work = 1000;
    let events = sim
        .cell_contact_batch(&departures, &arrivals, None, &mut work)
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].subject, SlotTarget::Entity(receiver));
    assert_eq!(events[0].source, Some(first));
    assert_eq!(events[0].target_cell, Some(CellCoord { x: 2, y: 0 }));
    let mut reversed = arrivals;
    reversed.reverse();
    let mut work = 1000;
    let again = sim
        .cell_contact_batch(&departures, &reversed, None, &mut work)
        .unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(
        (again[0].subject, again[0].source, again[0].target_cell),
        (events[0].subject, events[0].source, events[0].target_cell)
    );
    let before = sim.state_hash();
    let mut exhausted = 1;
    assert!(
        sim.cell_contact_batch(&departures, &arrivals, None, &mut exhausted)
            .is_err()
    );
    assert_eq!(sim.state_hash(), before);
}

#[test]
fn nonexclusive_arrival_contacts_every_actual_subcell_in_slot_order() {
    let ini = "[Counter:Score]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Foot]\nMode=Ground\nSpeedPerTick=1.5625\n\
[Entity:Receiver]\nOccupiesCell=no\nEvents=Touch\n\
[Entity:Unit]\nLocomotor=Foot\nSubCellSlots=5\n\
[Event:Touch]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Score,1)\n";
    let compiled = compile_ini("subcell-contact.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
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
    let cell = CellCoord { x: 1, y: 0 };
    let mut commands: Vec<_> = (0..5)
        .map(|_| Command::Spawn {
            template: compiled.symbols.template("Unit").unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(cell),
        })
        .collect();
    commands.push(Command::Spawn {
        template: compiled.symbols.template("Receiver").unwrap(),
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
    });
    sim.step(&commands).unwrap();
    let handles: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    assert_eq!(handles.len(), 6);
    let actor = handles[5];
    let events = sim
        .cell_contact_events(actor, cell, None, &mut 100)
        .unwrap();
    assert_eq!(
        events
            .iter()
            .map(|event| event.source.unwrap())
            .collect::<Vec<_>>(),
        handles[..5]
    );
    let batch = sim
        .cell_contact_batch(&[actor], &[(actor, node(cell, 0))], None, &mut 100)
        .unwrap();
    assert_eq!(
        batch
            .iter()
            .map(|event| event.source.unwrap())
            .collect::<Vec<_>>(),
        handles[..5]
    );
    assert!(sim.cell_contact_events(actor, cell, None, &mut 4).is_err());
}

#[test]
fn contact_queries_and_batch_use_surface_node_identity() {
    let ini = "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=1,0\nHeight=2\nLandType=Clear\n\
[Counter:Score]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Receiver]\nOccupiesCell=no\nEvents=Touch\n[Entity:Unit]\n\
[Event:Touch]\nEvent=OnCellContact\nEffect=Eff_AddCounter(CasterHouse,Score,1)\n";
    let compiled = compile_ini("contact-layers.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = Arc::new(
        StaticMap::from_cells((0..2).map(|x| (CellCoord { x, y: 0 }, terrain)).collect()).unwrap(),
    );
    let cell = CellCoord { x: 0, y: 0 };
    let unit = compiled.symbols.template("Unit").unwrap();
    let receiver = compiled.symbols.template("Receiver").unwrap();
    let spawn = |surface_id, template| InitialEntitySpawn {
        cell,
        surface_id,
        template,
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![spawn(0, unit), spawn(7, unit), spawn(7, receiver)],
        ..InitialScene::default()
    };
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
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    let ground = entities[0];
    let deck = entities[1];
    let receiver = entities[2];
    assert!(
        sim.cell_contact_events(ground, cell, None, &mut 100)
            .unwrap()
            .is_empty()
    );
    let events = sim.cell_contact_events(deck, cell, None, &mut 100).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].subject, events[0].source),
        (SlotTarget::Entity(receiver), Some(deck))
    );
    let events = sim
        .cell_contact_batch(
            &entities,
            &[
                (ground, node(cell, 0)),
                (deck, node(cell, 7)),
                (receiver, node(cell, 7)),
            ],
            None,
            &mut 1000,
        )
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].subject, events[0].source),
        (SlotTarget::Entity(receiver), Some(deck))
    );
}
