// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::common::{cell, order, setup_ray, spawn};

#[test]
fn shared_open_move_preserves_its_offset_on_a_real_straight_segment() {
    let (mut sim, symbols) = setup_ray();
    let origin = cell(1, 1);
    let goal = cell(13, 10);
    let _first = spawn(&mut sim, &symbols, "Five", 0, origin).unwrap();
    let mover = spawn(&mut sim, &symbols, "SlowFive", 0, origin).unwrap();
    let (_, initial_slot, _) = sim.ground_subcell(mover).unwrap();
    assert_ne!(initial_slot, 0, "exercise a noncentral starting slot");
    let start = sim.position(mover).unwrap();
    order(&mut sim, &[mover], goal);
    let mut straight_checks = sim.movement_work().straight_checks;
    let mut searched = sim.movement_work().search_pops;
    let mut moved_frames = 0;
    for _ in 0..1000 {
        let position = sim.position(mover).unwrap();
        let dx = i128::from(position.x.to_bits()) - i128::from(start.x.to_bits());
        let dy = i128::from(position.y.to_bits()) - i128::from(start.y.to_bits());
        if dx != 0 || dy != 0 {
            moved_frames += 1;
            // A fixed-point ray from (1,1) to (13,10) has slope 9/12.
            // Allow small integer rounding, but not a cell-center staircase.
            assert!((9 * dx - 12 * dy).abs() < (1_i128 << 25));
        }
        assert_eq!(sim.ground_subcell(mover).unwrap().1, initial_slot);
        if sim.movement_status(mover).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
        straight_checks += sim.movement_work().straight_checks;
        searched += sim.movement_work().search_pops;
    }
    let (at, final_slot, _) = sim.ground_subcell(mover).unwrap();
    assert_eq!((at, final_slot), (goal, initial_slot));
    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
    assert!(moved_frames > 4 && straight_checks > 0);
    assert_eq!(searched, 0, "the open route should not need A*");
}

fn newly_occupied_transit_slot_forces_a_safe_replan(block_preferred: bool) {
    let (mut sim, symbols) = setup_ray();
    let origin = cell(1, 1);
    let goal = cell(13, 10);
    let _first = spawn(&mut sim, &symbols, "Five", 0, origin).unwrap();
    let mover = spawn(&mut sim, &symbols, "SlowFive", 0, origin).unwrap();
    let original_slot = sim.ground_subcell(mover).unwrap().1;
    assert_eq!(original_slot, 1);
    order(&mut sim, &[mover], goal);
    let mut straight_checks = sim.movement_work().straight_checks;
    for _ in 0..200 {
        if sim.position(mover).unwrap().cell_floor().x >= 3 {
            break;
        }
        sim.step(&[]).unwrap();
        straight_checks += sim.movement_work().straight_checks;
    }
    assert_eq!(sim.position(mover).unwrap().cell_floor().x, 3);

    // The ray crosses this cell. Insert occupants only after departure,
    // leaving compatible slots available for ordinary step arbitration.
    let blocked = cell(8, 6);
    let first = spawn(&mut sim, &symbols, "Five", 0, blocked).unwrap();
    assert_eq!(sim.ground_subcell(first).unwrap().1, 0);
    let mut blockers = vec![first];
    if block_preferred {
        let second = spawn(&mut sim, &symbols, "Five", 0, blocked).unwrap();
        assert_eq!(sim.ground_subcell(second).unwrap().1, original_slot);
        blockers.push(second);
    }
    let initial: Vec<_> = blockers
        .iter()
        .map(|&id| {
            (
                id,
                sim.ground_subcell(id).unwrap(),
                sim.position(id).unwrap(),
            )
        })
        .collect();
    let mut search_pops = sim.movement_work().search_pops;
    for _ in 0..1000 {
        let mover_lease = sim.ground_subcell(mover).unwrap();
        for &(blocker, initial_lease, initial_position) in &initial {
            let lease = sim.ground_subcell(blocker).unwrap();
            assert_eq!(lease, initial_lease);
            assert_eq!(sim.position(blocker), Some(initial_position));
            assert_ne!((mover_lease.0, mover_lease.1), (lease.0, lease.1));
        }
        if sim.movement_status(mover).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
        search_pops += sim.movement_work().search_pops;
    }
    assert!(straight_checks > 0, "the initial route was probed");
    assert!(
        search_pops > 0,
        "a newly occupied transit cell requires a new path"
    );
    assert_eq!(sim.ground_subcell(mover).unwrap().0, goal);
    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
}

#[test]
fn newly_occupied_transit_slots_force_safe_replanning() {
    for block_preferred in [false, true] {
        newly_occupied_transit_slot_forces_a_safe_replan(block_preferred);
    }
}

#[test]
fn a_compatible_occupied_goal_remains_available_to_the_straight_move() {
    let (mut sim, symbols) = setup_ray();
    let origin = cell(1, 1);
    let goal = cell(13, 10);
    let _first = spawn(&mut sim, &symbols, "Five", 0, origin).unwrap();
    let mover = spawn(&mut sim, &symbols, "SlowFive", 0, origin).unwrap();
    let initial_slot = sim.ground_subcell(mover).unwrap().1;
    let occupant = spawn(&mut sim, &symbols, "Five", 0, goal).unwrap();
    let occupant_lease = sim.ground_subcell(occupant).unwrap();
    let occupant_position = sim.position(occupant).unwrap();
    assert_ne!(initial_slot, occupant_lease.1);
    order(&mut sim, &[mover], goal);
    let mut searched = sim.movement_work().search_pops;
    for _ in 0..1000 {
        assert_eq!(sim.ground_subcell(occupant), Some(occupant_lease));
        assert_eq!(sim.position(occupant), Some(occupant_position));
        let lease = sim.ground_subcell(mover).unwrap();
        assert_ne!((lease.0, lease.1), (occupant_lease.0, occupant_lease.1));
        if sim.movement_status(mover).unwrap().arrivals > 0 {
            break;
        }
        sim.step(&[]).unwrap();
        searched += sim.movement_work().search_pops;
    }
    assert_eq!(sim.ground_subcell(mover).unwrap().0, goal);
    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
    assert_ne!(sim.position(mover), Some(occupant_position));
    assert_eq!(
        searched, 0,
        "a compatible goal may still use the direct path"
    );
}
