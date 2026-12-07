// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime coverage for nonexclusive members of blocked-goal formations.
use super::{UNIT, cell, position, setup_map};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId};

#[test]
fn shared_members_use_no_ground_lease_and_do_not_consume_exclusive_destination() {
    let ini = format!(
        "{UNIT}\n[Entity:Ghost]\nLocomotor=Track\nOccupiesCell=no\nComponents=Transform,CommandQueue\n"
    );
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            blocked: x == 5,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let (mut sim, ground) = setup_map("", &ini, map, cell(1, 3));
    let ghost = compile_ini("ghost.ini", &ini)
        .unwrap()
        .symbols
        .template("Ghost")
        .unwrap();
    sim.step(&[
        Command::Spawn {
            template: ghost,
            house: HouseId(0),
            position: position(1, 2),
        },
        Command::Spawn {
            template: ghost,
            house: HouseId(0),
            position: position(1, 4),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    assert_eq!(units.len(), 3);
    assert_eq!(units[0], ground);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: cell(5, 3),
        append: false,
    }])
    .unwrap();
    for _ in 0..250 {
        if units
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let cells: Vec<_> = units
        .iter()
        .map(|&id| sim.position(id).unwrap().cell_floor())
        .collect();
    assert_eq!(cells[1], cells[2]);
    assert_ne!(cells[0], cells[1]);
    for (i, &entity) in units.iter().enumerate() {
        assert_eq!(cells[i].x, 4);
        assert!((cells[i].y - 3).abs() <= 1);
        assert!(sim.movement_status(entity).unwrap().ready);
    }
}
