// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn occupied_diagonal_sides_never_count_as_a_near_goal_arrival() {
    let compiled = engine_schema::compile_ini(
        "diagonal-goal.ini",
        "[Pathfinding]\nCornerMode=Strict\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Track\n\
[Entity:Wall]\n",
    )
    .unwrap();
    let ground = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, ground)))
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
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x, y }),
    };
    let mover = compiled.symbols.template("Mover").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    sim.step(&[spawn(mover, 0, 0)]).unwrap();
    let actor = sim.entities().next().unwrap();
    let target = CellCoord { x: 1, y: 1 };
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![actor],
            target,
            append: false,
        },
        spawn(mover, 1, 1),
        spawn(wall, 1, 0),
        spawn(wall, 0, 1),
    ])
    .unwrap();
    let handle = sim.registry.get(actor).unwrap();
    let unit = sim.movement.units.get_mut(handle.slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    assert!(!sim.should_settle_near_goal(
        handle,
        engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell: CellCoord { x: 1, y: 0 }
        }
    ));
    assert_eq!(
        sim.position(actor).unwrap().cell_floor(),
        CellCoord { x: 0, y: 0 }
    );
    assert_eq!(sim.movement_status(actor).unwrap().arrivals, 0);
}

#[test]
fn near_goal_scatters_shared_occupants_in_one_dispatch_per_order() {
    let compiled = engine_schema::compile_ini("s3-near-yield.ini", "[Locomotor:Whole]\nMode=Ground\nSpeedPerTick=1\n[Locomotor:Shared]\nMode=Ground\nSpeedPerTick=1\n[Entity:Mover]\nLocomotor=Whole\n[Entity:Ally]\nLocomotor=Shared\nSubCellSlots=5\n").unwrap();
    let ground = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| (0..5).map(move |x| (CellCoord { x, y }, ground)))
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
    let mover = compiled.symbols.template("Mover").unwrap();
    let ally = compiled.symbols.template("Ally").unwrap();
    let origin = CellCoord { x: 1, y: 2 };
    let goal = CellCoord { x: 2, y: 2 };
    sim.step(&[
        Command::Spawn {
            template: mover,
            house: HouseId(0),
            position: Position::at_cell_center(origin),
        },
        Command::Spawn {
            template: ally,
            house: HouseId(0),
            position: Position::at_cell_center(goal),
        },
        Command::Spawn {
            template: ally,
            house: HouseId(0),
            position: Position::at_cell_center(goal),
        },
    ])
    .unwrap();
    let actor = sim.entities().next().unwrap();
    let handle = sim.registry.get(actor).unwrap();
    sim.install_movement_order(handle, vec![goal], false, OrderKind::Move);
    let from = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: origin,
    };
    let to = engine_map::SurfaceNode {
        surface: engine_map::SurfaceId(0),
        cell: goal,
    };
    let forbidden = [origin, goal];
    sim.movement.work.yield_candidate_checks = MAX_YIELD_WORK;
    assert!(!sim.request_directional_yield(handle, from, to, to, &forbidden));
    assert!(
        sim.movement
            .units
            .get(handle.slot)
            .unwrap()
            .orders
            .front()
            .unwrap()
            .near_yielded
            .is_empty()
    );
    sim.movement.work = MovementWork::default();
    assert!(sim.request_directional_yield(handle, from, to, to, &forbidden));
    assert!(!sim.request_directional_yield(handle, from, to, to, &forbidden));
    assert_eq!(sim.movement.work.yields_awarded, 2);
    assert!(
        sim.movement
            .units
            .get(handle.slot)
            .unwrap()
            .orders
            .front()
            .unwrap()
            .near_yielded
            .len()
            == 2
    );
    // A later occupant is a distinct target, while the previous two must not
    // be repeatedly kicked by this order even if their yields are cancelled.
    let old: Vec<_> = sim
        .actual_ground_occupants(goal)
        .into_iter()
        .flatten()
        .collect();
    for ally in old {
        sim.movement.cancel_pending_yield(ally);
    }
    sim.movement.active.set(handle.slot as usize, false);
    sim.step(&[Command::Spawn {
        template: ally,
        house: HouseId(0),
        position: Position::at_cell_center(goal),
    }])
    .unwrap();
    sim.movement.active.set(handle.slot as usize, true);
    assert!(sim.request_directional_yield(handle, from, to, to, &forbidden));
    assert_eq!(sim.movement.work.yields_awarded, 1);
}
