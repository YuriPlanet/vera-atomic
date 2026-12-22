// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, map, position, sim, spawn};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, MAX_WAYPOINTS, MovementDiagnosticKind, Sim};
use std::sync::Arc;

#[test]
fn stale_external_id_rejects_the_whole_selection_after_slot_reuse() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let stale = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: stale }, spawn(0, 0, 0)])
        .unwrap();
    let current = sim.entities().next().unwrap();
    assert_ne!(stale, current);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![stale, current],
        target: coord(2, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    assert_eq!(sim.movement_work().requests, 0);
    assert_eq!(sim.position(current), Some(position(0, 0)));
}

#[test]
fn invalid_orders_are_atomic_and_nonfatal() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(0, 1, 1)]).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(5, 5),
        append: false,
    }])
    .unwrap();
    assert!(
        sim.movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::Rejected)
    );
    assert!(sim.movement_status(entities[0]).unwrap().ready);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entities[0]],
        points: vec![coord(1, 0); MAX_WAYPOINTS + 1],
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    sim.step(&[]).unwrap();
}

#[test]
fn path_budget_is_fifo_and_group_destinations_are_distinct() {
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| (0..64).map(move |x| (coord(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compile_ini("fifo-preserve.ini", "[Pathfinding]\nGroupFormation=PreserveOffset\nCloseEnoughRadius=0\n[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Tank]\nLocomotor=T\n").unwrap().rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let commands: Vec<_> = (0..40).map(|x| spawn(x, 0, 0)).collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(30, 45),
        append: false,
    }])
    .unwrap();
    let advanced: Vec<_> = entities
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, e)| sim.position(*e).unwrap() != position(*index as i32, 0))
        .map(|(_, e)| e)
        .collect();
    assert_eq!(advanced.len(), 32);
    assert_eq!(advanced, entities[..32]);
    for _ in 0..500 {
        sim.step(&[]).unwrap();
    }
    assert!(
        entities
            .iter()
            .all(|e| sim.movement_status(*e).unwrap().ready)
    );
    let positions: std::collections::BTreeSet<_> = entities
        .iter()
        .map(|e| {
            let p = sim.position(*e).unwrap();
            (p.x.to_bits(), p.y.to_bits())
        })
        .collect();
    assert_eq!(positions.len(), entities.len());
    assert!(
        entities
            .iter()
            .all(|e| sim.movement_status(*e).unwrap().arrivals == 1)
    );
}

#[test]
fn congestion_replans_around_stationary_occupant() {
    let rules = compile_ini(
        "move.ini",
        "[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\n[Entity:Tank]\nLocomotor=T\n[Entity:Wall]\n",
    )
    .unwrap();
    let tank = rules.symbols.template("Tank").unwrap();
    let wall = rules.symbols.template("Wall").unwrap();
    let mut sim = Sim::try_new_on_map(
        rules.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: tank,
        house: HouseId(0),
        position: position(0, 1),
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(4, 1),
        append: false,
    }])
    .unwrap();
    sim.step(&[Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(2, 1),
    }])
    .unwrap();
    let mut saw_congestion = false;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        saw_congestion |= sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::Congested);
        if sim.movement_status(entity).unwrap().ready {
            break;
        }
    }
    assert!(saw_congestion);
    assert_eq!(sim.position(entity), Some(position(4, 1)));
}

#[test]
fn queued_orders_and_hash_track_pending_movement() {
    let mut a = sim();
    let mut b = sim();
    for s in [&mut a, &mut b] {
        s.step(&[spawn(0, 0, 0)]).unwrap();
    }
    let entity = a.entities().next().unwrap();
    let first = Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 0),
        append: false,
    };
    a.step(&[
        first.clone(),
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(4, 0),
            append: true,
        },
    ])
    .unwrap();
    b.step(&[first]).unwrap();
    assert_eq!(a.position(entity), b.position(entity));
    assert_ne!(a.state_hash(), b.state_hash());
    for _ in 0..20 {
        a.step(&[]).unwrap();
    }
    assert_eq!(a.position(entity), Some(position(4, 0)));
    assert_eq!(a.movement_status(entity).unwrap().arrivals, 2);
}

#[test]
fn queued_capacity_is_atomic_for_the_entire_selection() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(0, 1, 0)]).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entities[0]],
        points: vec![coord(3, 0); MAX_WAYPOINTS],
        append: false,
    }])
    .unwrap();
    let before = sim.movement_status(entities[1]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(4, 0),
        append: true,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    assert_eq!(sim.movement_status(entities[1]), Some(before));
}

#[test]
fn unreachable_order_does_not_discard_later_order() {
    let open = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let isolated = TerrainCell { edges: 0, ..open };
    let map = Arc::new(
        StaticMap::from_cells(vec![
            (coord(0, 0), open),
            (coord(1, 0), open),
            (coord(5, 0), isolated),
        ])
        .unwrap(),
    );
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n\
[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Tank]\nLocomotor=T\n";
    let mut sim = Sim::try_new_on_map(
        compile_ini("move-project.ini", ini).unwrap().rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(5, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(0, 0),
            append: true,
        },
    ])
    .unwrap();
    let mut saw_zone_reject = sim.movement_work().zone_rejects > 0;
    let mut saw_projected_arrival = false;
    for _ in 0..20 {
        let status = sim.movement_status(entity).unwrap();
        assert!(
            !sim.movement_diagnostics()
                .iter()
                .any(|d| d.kind == MovementDiagnosticKind::NoPath)
        );
        if status.arrivals == 1 && !saw_projected_arrival {
            assert_eq!(sim.position(entity), Some(position(1, 0)));
            assert!(!status.ready, "the appended order must still be pending");
            saw_projected_arrival = true;
        }
        if status.arrivals == 2 {
            break;
        }
        sim.step(&[]).unwrap();
        saw_zone_reject |= sim.movement_work().zone_rejects > 0;
    }
    assert!(saw_zone_reject, "the unreachable target must be projected");
    assert!(
        saw_projected_arrival,
        "the projected first order must finish"
    );
    assert_eq!(sim.position(entity), Some(position(0, 0)));
    let status = sim.movement_status(entity).unwrap();
    assert_eq!(status.arrivals, 2);
    assert!(status.ready);
}

#[test]
fn congestion_exhaustion_preserves_next_order() {
    let open = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..3).map(|x| (coord(x, 0), open)).collect()).unwrap());
    let r = compile_ini(
        "m.ini",
        "[Locomotor:T]\nMode=Ground\nSpeedPerTick=1\n[Entity:Tank]\nLocomotor=T\n[Entity:Wall]\n",
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        r.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: r.symbols.template("Tank").unwrap(),
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: r.symbols.template("Wall").unwrap(),
            house: HouseId(0),
            position: position(1, 0),
        },
    ])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(0, 0),
            append: true,
        },
    ])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.movement_status(entity).unwrap().ready);
    assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    assert_eq!(sim.position(entity), Some(position(0, 0)));
}

#[test]
fn appended_order_runs_after_patrol_cycle_and_patrol_resumes() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Patrol {
            house: HouseId(0),
            entities: vec![entity],
            points: vec![coord(1, 0), coord(0, 0)],
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 0),
            append: true,
        },
    ])
    .unwrap();
    let mut reached_move = false;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        reached_move |= sim.position(entity) == Some(position(2, 0));
        if reached_move && sim.movement_status(entity).unwrap().cycles >= 2 {
            break;
        }
    }
    let status = sim.movement_status(entity).unwrap();
    assert!(reached_move);
    assert!(status.cycles >= 2);
    assert!(!status.ready);
}
