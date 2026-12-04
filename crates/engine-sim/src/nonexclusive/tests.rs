// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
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
        (receiver, CellCoord { x: 2, y: 0 }),
        (first, CellCoord { x: 2, y: 0 }),
        (second, CellCoord { x: 1, y: 0 }),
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
