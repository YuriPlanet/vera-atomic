// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

fn cell(x: i32) -> CellCoord {
    CellCoord { x, y: 0 }
}

fn setup(extra: &str, wall: bool) -> (Sim, PathTask) {
    let ini = format!(
        "[Pathfinding]\nBlockedNeighborPenalty=0\n{extra}\n\
         [Locomotor:Drive]\nMode=Ground\nSpeed=32\n\
         [Entity:Tank]\nLocomotor=Drive\n[Entity:Wall]\n"
    );
    let compiled = compile_ini("urgency-budget.ini", &ini).unwrap();
    let tank = compiled.symbols.template("Tank").unwrap();
    let wall_type = compiled.symbols.template("Wall").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..8).map(|x| (cell(x), terrain)).collect()).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let mut spawns = vec![
        Command::Spawn {
            template: tank,
            house: HouseId(0),
            position: Position::at_cell_center(cell(0)),
        },
        Command::Spawn {
            template: tank,
            house: HouseId(0),
            position: Position::at_cell_center(cell(2)),
        },
    ];
    if wall {
        spawns.push(Command::Spawn {
            template: wall_type,
            house: HouseId(0),
            position: Position::at_cell_center(cell(4)),
        });
    }
    sim.step(&spawns).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let ally = sim.registry.get(ids[1]).unwrap();
    sim.install_movement_order(ally, vec![cell(3)], false, OrderKind::Move);
    sim.movement
        .units
        .get_mut(ally.slot)
        .unwrap()
        .path
        .set_single_node(engine_map::SurfaceNode {
            cell: cell(3),
            surface: engine_map::SurfaceId(0),
        });
    let locomotor = sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize;
    let job = PathJob {
        entity: mover,
        house: HouseId(0),
        start: cell(0),
        requested: cell(7),
        target: cell(7),
        old_claim: None,
        locomotor,
        nonexclusive: false,
        urgency: 2,
        direct: false,
        dynamic_unreachable: false,
        projected: Ok(cell(7)),
        remaining: 128,
        probe: None,
        diagnose_static: false,
        surface: None,
    };
    (
        sim,
        PathTask {
            job,
            corridor: None,
            weighted_graph: None,
        },
    )
}

fn crowded_gate(start_x: i32, closure: &str, budget: u16) -> (Sim, PathTask) {
    let ini = format!(
        "[Pathfinding]\nSearchClosure={closure}\nRouteAroundSearchBudget={budget}\nBlockedNeighborPenalty=0\nMovingAllyCost=0\n\
         JammedAllyCost=3\nRouteAroundAllyCost=999\n\
         [Locomotor:Drive]\nMode=Ground\nSpeed=32\n[Entity:Tank]\nLocomotor=Drive\n"
    );
    let compiled = compile_ini("budget-gate.ini", &ini).unwrap();
    let tank = compiled.symbols.template("Tank").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..35)
                .flat_map(|y| {
                    (0..40).map(move |x| {
                        let mut cell_terrain = terrain;
                        cell_terrain.blocked = x == 20 && y != 17;
                        (CellCoord { x, y }, cell_terrain)
                    })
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
    let start = CellCoord { x: start_x, y: 17 };
    let gate = CellCoord { x: 20, y: 17 };
    let target = CellCoord { x: 38, y: 17 };
    sim.step(&[start, gate].map(|cell| Command::Spawn {
        template: tank,
        house: HouseId(0),
        position: Position::at_cell_center(cell),
    }))
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mover = sim.registry.get(ids[0]).unwrap();
    let ally = sim.registry.get(ids[1]).unwrap();
    let after_gate = CellCoord { x: 21, y: 17 };
    sim.install_movement_order(ally, vec![after_gate], false, OrderKind::Move);
    sim.movement
        .units
        .get_mut(ally.slot)
        .unwrap()
        .path
        .set_single_node(engine_map::SurfaceNode {
            cell: after_gate,
            surface: engine_map::SurfaceId(0),
        });
    let locomotor = sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize;
    let job = PathJob {
        entity: mover,
        house: HouseId(0),
        start,
        requested: target,
        target,
        old_claim: None,
        locomotor,
        nonexclusive: false,
        urgency: 2,
        direct: false,
        dynamic_unreachable: false,
        projected: Ok(target),
        remaining: 4_000,
        probe: None,
        diagnose_static: false,
        surface: None,
    };
    (
        sim,
        PathTask {
            job,
            corridor: None,
            weighted_graph: None,
        },
    )
}

#[test]
fn expensive_ally_detour_uses_remaining_budget_for_an_available_route() {
    for closure in ["WriteOnce", "ExpandOnce"] {
        let (sim, task) = crowded_gate(18, closure, 25);
        let original = solve_with_budget(
            &sim,
            &task,
            &mut SearchWorkspace::default(),
            None,
            task.job,
            None,
        );
        assert_eq!(original.result, Err(SearchFailure::Budget));
        let reserve = std::cell::Cell::new(0);
        let initial = solve_with_budget(
            &sim,
            &task,
            &mut SearchWorkspace::default(),
            None,
            task.job,
            Some(&reserve),
        );
        assert_eq!(initial.result, Err(SearchFailure::Budget));
        assert!(reserve.get() > 0);

        let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
        assert_eq!(result.result, Ok(()));
        assert_eq!(result.route.iter().last(), Some(&task.job.target));
        assert!(
            result
                .route
                .iter()
                .any(|&point| point == CellCoord { x: 20, y: 17 })
        );
        assert!(result.remaining < task.job.remaining);
        assert_eq!(result.job.urgency, 2);
    }
}

#[test]
fn late_ally_premium_preserves_the_original_full_search_budget() {
    let (sim, mut task) = crowded_gate(1, "WriteOnce", 25);
    task.job.remaining = 256;
    let reserve = std::cell::Cell::new(0);
    let result = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        Some(&reserve),
    );
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    assert_eq!(reserve.get(), 0);
    assert_eq!(result.result, original.result);
    assert_eq!(result.remaining, original.remaining);
    assert_eq!(result.astar_pops, original.astar_pops);
    assert_eq!(result.cost_checks, original.cost_checks);
    assert_eq!(
        result.route.iter().collect::<Vec<_>>(),
        original.route.iter().collect::<Vec<_>>()
    );
}

#[test]
fn exact_search_never_switches_to_the_ordinary_ally_cost() {
    let (sim, task) = crowded_gate(18, "Exact", 25);
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
    assert_eq!(result.result, original.result);
    assert_eq!(result.remaining, original.remaining);
    assert_eq!(result.cost_checks, original.cost_checks);
    assert_eq!(result.astar_pops, original.astar_pops);
    assert_eq!(
        result.route.iter().collect::<Vec<_>>(),
        original.route.iter().collect::<Vec<_>>()
    );
}

#[test]
fn disabling_or_using_the_full_budget_retains_the_original_search() {
    for closure in ["WriteOnce", "ExpandOnce"] {
        for percentage in [0, 100] {
            let (sim, task) = crowded_gate(18, closure, percentage);
            let original = solve_with_budget(
                &sim,
                &task,
                &mut SearchWorkspace::default(),
                None,
                task.job,
                None,
            );
            let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
            assert_eq!(result.result, original.result, "{percentage}");
            assert_eq!(result.remaining, original.remaining, "{percentage}");
            assert_eq!(result.cost_checks, original.cost_checks, "{percentage}");
            assert_eq!(result.astar_pops, original.astar_pops, "{percentage}");
            assert_eq!(
                result.route.iter().collect::<Vec<_>>(),
                original.route.iter().collect::<Vec<_>>(),
                "{percentage}"
            );
        }
    }
}

#[test]
fn search_without_an_ally_premium_keeps_a_full_no_path_proof() {
    let (sim, mut task) = setup(
        "MovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=1",
        true,
    );
    // The wall remains hard, while the authored costs make the ally surcharge
    // identical at the highest and ordinary urgency levels.
    task.job.remaining = 10_000;
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    assert_eq!(original.result, Err(SearchFailure::NoPath));
    let spent = task.job.remaining - original.remaining;
    assert!(spent > 8);
    task.job.remaining = spent + 1;
    let reserve = std::cell::Cell::new(0);
    let result = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        Some(&reserve),
    );
    assert_eq!(result.result, Err(SearchFailure::NoPath));
    assert_eq!(reserve.get(), 0);
    assert_eq!(result.remaining, 1);
}

#[test]
fn an_untaxed_target_does_not_trigger_reservation() {
    let (sim, mut task) = setup(
        "TargetCellCost=false\nMovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=999",
        false,
    );
    task.job.target = cell(2);
    task.job.requested = cell(2);
    task.job.projected = Ok(cell(2));
    let reserve = std::cell::Cell::new(0);
    let result = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        Some(&reserve),
    );
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    assert_eq!(result.result, Ok(()));
    assert_eq!(reserve.get(), 0);
    assert_eq!(result.remaining, original.remaining);
    assert_eq!(result.astar_pops, original.astar_pops);
}

#[test]
fn successful_preferred_search_retains_its_original_result_and_work_budget() {
    let (sim, mut task) = setup(
        "MovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=999",
        false,
    );
    task.job.remaining = 10_000;
    let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    assert_eq!(result.result, Ok(()));
    assert_eq!(result.result, original.result);
    assert_eq!(
        result.route.iter().collect::<Vec<_>>(),
        original.route.iter().collect::<Vec<_>>()
    );
    assert_eq!(result.remaining, original.remaining);
    assert_eq!(result.cost_checks, original.cost_checks);
    assert_eq!(result.astar_pops, original.astar_pops);
}

#[test]
fn fallback_keeps_static_walls_and_nonmonotone_costs_unchanged() {
    let (sim, task) = setup(
        "MovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=999",
        true,
    );
    let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
    assert_eq!(result.result, Err(SearchFailure::NoPath));
    assert!(result.route.iter().next().is_none());

    let (sim, task) = setup(
        "MovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=1",
        false,
    );
    let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
    let original = solve_with_budget(
        &sim,
        &task,
        &mut SearchWorkspace::default(),
        None,
        task.job,
        None,
    );
    assert_eq!(result.result, original.result);
    assert_eq!(result.remaining, original.remaining);
    assert_eq!(
        result.route.iter().collect::<Vec<_>>(),
        original.route.iter().collect::<Vec<_>>()
    );
}

#[test]
fn nonexclusive_and_surface_searches_keep_the_full_original_budget() {
    for surface in [false, true] {
        let (sim, mut task) = setup(
            "MovingAllyCost=0\nJammedAllyCost=3\nRouteAroundAllyCost=999",
            false,
        );
        if surface {
            task.job.surface = Some((
                engine_map::SurfaceNode {
                    cell: task.job.start,
                    surface: engine_map::SurfaceId(0),
                },
                engine_map::SurfaceNode {
                    cell: task.job.target,
                    surface: engine_map::SurfaceId(0),
                },
                None,
            ));
        } else {
            task.job.nonexclusive = true;
        }
        let result = solve(&sim, &task, &mut SearchWorkspace::default(), None);
        let original = solve_with_budget(
            &sim,
            &task,
            &mut SearchWorkspace::default(),
            None,
            task.job,
            None,
        );
        assert_eq!(result.result, original.result);
        assert_eq!(result.remaining, original.remaining);
        assert_eq!(
            result.route.iter().collect::<Vec<_>>(),
            original.route.iter().collect::<Vec<_>>()
        );
    }
}
