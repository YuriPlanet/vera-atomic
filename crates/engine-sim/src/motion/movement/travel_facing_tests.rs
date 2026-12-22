// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Arc;

#[test]
fn promoted_cell_offset_steers_toward_actual_travel_before_advancing() {
    let compiled = engine_schema::compile_ini(
        "travel-facing.ini",
        "[Pathfinding]\nPathSmoothing=Octile\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.1\nTurnSpeed=0.0625\nMoveWhileTurningAngle=0\n[Entity:Tank]\nLocomotor=T\n",
    ).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| (0..6).map(move |x| (CellCoord { x, y }, terrain)))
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
    let from = CellCoord { x: 2, y: 3 };
    let to = CellCoord { x: 2, y: 2 };
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Tank").unwrap(),
        house: HouseId(0),
        position: Position::at_cell_center(from),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let slot = sim.registry.get(id).unwrap();
    sim.movement.set_facing(slot, 49152);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: to,
        append: false,
    }])
    .unwrap();
    // Exercise the neighboring-cell Travel path rather than direct-ray motion.
    sim.movement
        .units
        .get_mut(slot.slot)
        .unwrap()
        .set_straight(false);
    for _ in 0..10 {
        let state = sim.debug_movement(id).unwrap();
        if sim.position(id).unwrap().cell_floor() == to
            && state.occupied.is_some_and(|lease| lease.cell == to)
            && state.reserved.is_none()
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let state = sim.debug_movement(id).unwrap();
    assert_eq!(state.occupied.unwrap().cell, to);
    assert!(state.reserved.is_none());
    assert_eq!(sim.facing(id), Some(49152));
    // Emulate the observed offset after the destination cell was promoted.
    let offset = Position::at_cell_center(to).x.to_bits() + (1_i64 << 30);
    sim.entities.positions[slot.slot as usize] = Position {
        x: SimFixed::from_bits(offset),
        y: SimFixed::from_bits(offset),
    };
    let before = sim.position(id).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(id), Some(before), "turn must precede movement");
    assert_eq!(sim.facing(id), Some(45056));
    let mut advanced = false;
    for _ in 0..20 {
        let previous = sim.position(id).unwrap();
        sim.step(&[]).unwrap();
        let current = sim.position(id).unwrap();
        if current != previous {
            advanced = true;
            assert_eq!(sim.facing(id), Some(40960));
            let dx = current.x.to_bits() - previous.x.to_bits();
            let dy = current.y.to_bits() - previous.y.to_bits();
            assert!(dx < 0 && dy < 0);
            assert_eq!(dx, dy);
        }
        if sim.movement_status(id).unwrap().ready {
            break;
        }
    }
    assert!(advanced);
    assert_eq!(sim.position(id), Some(Position::at_cell_center(to)));
    assert!(sim.movement_status(id).unwrap().ready);
}
