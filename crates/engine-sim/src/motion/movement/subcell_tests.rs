// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Command, HouseSetup};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn reservations_are_independent_per_surface_and_rollback_exact_node() {
    let cell = CellCoord { x: 0, y: 0 };
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let ground = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell,
    };
    let deck = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(7),
        cell,
    };
    let map = StaticMap::from_cells(vec![(cell, terrain)])
        .unwrap()
        .with_topology(
            vec![engine_map::SurfaceCell {
                node: deck,
                terrain,
            }],
            vec![],
        )
        .unwrap();
    let mut occupancy = Occupancy::new(Some(Arc::new(map)));
    let a = SlotHandle {
        slot: 0,
        generation: 1,
    };
    let b = SlotHandle {
        slot: 1,
        generation: 1,
    };
    let access = GroundAccess {
        house: HouseId(0),
        slots: engine_schema::SubCellSlots::One,
    };
    let base = CellLease {
        surface: ground.surface,
        cell,
        slot: SubSlot::Whole,
    };
    let upper = CellLease {
        surface: deck.surface,
        cell,
        slot: SubSlot::Whole,
    };
    assert!(occupancy.occupy_lease(a, access, base));
    let mut frame = occupancy::MotionReservations::default();
    frame.start(&occupancy);
    assert!(frame.occupied_node(&occupancy, ground));
    assert!(!frame.occupied_node(&occupancy, deck));
    assert_eq!(
        frame.select_lease_node(&occupancy, deck, access, b, None),
        Some(upper)
    );
    assert!(frame.reserve_lease(&occupancy, upper, access, b));
    assert!(frame.occupied_node(&occupancy, deck));
    assert!(frame.release_lease(&occupancy, upper, b));
    assert!(!frame.occupied_node(&occupancy, deck));
    assert!(frame.occupied_node(&occupancy, ground));
    frame.set_node(&occupancy, deck, true);
    assert!(frame.occupied_node(&occupancy, deck));
    frame.start(&occupancy);
    assert!(!frame.occupied_node(&occupancy, deck));
    assert!(frame.occupied_node(&occupancy, ground));
}

#[test]
fn scratch_promotes_a_released_whole_cell_to_one_shared_authority() {
    let cell = CellCoord { x: 0, y: 0 };
    let map = StaticMap::from_cells(vec![(
        cell,
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let mut occupancy = Occupancy::new(Some(Arc::new(map)));
    let old = SlotHandle {
        slot: 1,
        generation: 1,
    };
    let shared = SlotHandle {
        slot: 2,
        generation: 1,
    };
    occupancy.insert(cell, old);
    let mut scratch = occupancy::MotionReservations::default();
    scratch.start(&occupancy);
    scratch.set(&occupancy, cell, false);
    let access = GroundAccess {
        house: HouseId(0),
        slots: engine_schema::SubCellSlots::Five,
    };
    // A later whole-cell winner replaces the original owner in the compact
    // scratch flag. Excluding that original owner must not erase the winner.
    scratch.set(&occupancy, cell, true);
    assert!(
        scratch
            .select_lease(&occupancy, cell, access, old, None)
            .is_none()
    );
    scratch.set(&occupancy, cell, false);
    let lease = scratch
        .select_lease(&occupancy, cell, access, shared, None)
        .unwrap();
    assert!(scratch.reserve_lease(&occupancy, lease, access, shared));
    assert!(scratch.occupied(&occupancy, cell));
    let whole = GroundAccess {
        house: HouseId(0),
        slots: engine_schema::SubCellSlots::One,
    };
    assert!(
        scratch
            .select_lease(&occupancy, cell, whole, old, None)
            .is_none()
    );
    assert!(scratch.release_lease(&occupancy, lease, shared));
    scratch.set(&occupancy, cell, true);
    assert!(
        scratch
            .select_lease(&occupancy, cell, access, shared, None)
            .is_none()
    );
}

#[test]
fn moving_subcell_reservation_is_released_on_despawn() {
    let compiled = compile_ini(
        "subcell-occupancy.ini",
        include_str!("../../../tests/fixtures/subcell-occupancy.ini"),
    )
    .unwrap();
    let cell = |x, y| CellCoord { x, y };
    let center = |cell| straight::center(cell);
    let map = StaticMap::from_cells(
        (0..12)
            .flat_map(|y| {
                (0..16).map(move |x| {
                    (
                        cell(x, y),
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
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &Default::default(),
        &[],
    )
    .unwrap();
    let goal = cell(6, 5);
    for _ in 0..4 {
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Five").unwrap(),
            house: HouseId(0),
            position: center(goal),
        }])
        .unwrap();
    }
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("SlowFive").unwrap(),
        house: HouseId(0),
        position: center(cell(4, 5)),
    }])
    .unwrap();
    let mover = sim.entities().find(|id| !before.contains(id)).unwrap();
    let handle = sim.registry.get(mover).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: goal,
        append: false,
    }])
    .unwrap();
    let mut destination = None;
    for _ in 0..100 {
        let leases = sim.movement.entity_leases(handle);
        if leases[0].is_some_and(|lease| lease.cell == cell(5, 5))
            && leases[1].is_some_and(|lease| lease.cell == goal)
        {
            destination = leases[1];
            break;
        }
        sim.step(&[]).unwrap();
    }
    let lease = destination.expect("moving unit must reserve its precise destination slot");
    assert!(sim.movement.occupants(goal).contains(&Some(handle)));
    sim.step(&[Command::Despawn { entity: mover }]).unwrap();
    assert!(!sim.movement.occupants(goal).contains(&Some(handle)));
    let snapshot = sim.movement.cell_snapshot(goal);
    let access =
        sim.ground_access_for_template(compiled.symbols.template("Five").unwrap(), HouseId(0));
    assert_eq!(snapshot.select(access, Some(lease.slot)), Some(lease.slot));
}
