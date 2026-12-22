// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime observations for INI pathfinding policies, not window feel tests.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};

#[path = "pathfinding_m5a_contact.rs"]
mod contact;
#[path = "pathfinding_m5a_nonexclusive.rs"]
mod nonexclusive;

const UNIT: &str = "\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.25\nTurnSpeed=0.5\n\
MoveWhileTurningAngle=180\n\
[Entity:Unit]\nLocomotor=Track\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}

fn setup(settings: &str, blocked: &[(i32, i32)], start: CellCoord) -> (Sim, EntityId) {
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: blocked.contains(&(x, y)),
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    setup_map(settings, UNIT, map, start)
}

fn setup_map(settings: &str, unit_ini: &str, map: StaticMap, start: CellCoord) -> (Sim, EntityId) {
    let mut unit_ini = unit_ini.to_owned();
    let mut extra_settings = String::new();
    if let Some(start) = unit_ini.find("[Pathfinding]\n") {
        let end = unit_ini[start + "[Pathfinding]\n".len()..]
            .find('[')
            .map_or(unit_ini.len(), |offset| {
                start + "[Pathfinding]\n".len() + offset
            });
        extra_settings.push_str(&unit_ini[start + "[Pathfinding]\n".len()..end]);
        unit_ini.replace_range(start..end, "");
    }
    let ini = format!("[Pathfinding]\n{settings}\n{extra_settings}\n{unit_ini}");
    let compiled = compile_ini("pathfinding-m5a.ini", &ini).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: position(start.x, start.y),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    (sim, id)
}

fn issue(sim: &mut Sim, id: EntityId, target: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    }])
    .unwrap();
}

fn finish(sim: &mut Sim, id: EntityId) -> Vec<(i64, i64)> {
    let mut positions = Vec::new();
    for _ in 0..300 {
        let p = sim.position(id).unwrap();
        positions.push((p.x.to_bits(), p.y.to_bits()));
        if sim.movement_status(id).unwrap().ready {
            return positions;
        }
        sim.step(&[]).unwrap();
    }
    panic!("movement never completed");
}

#[test]
fn unreachable_stop_and_project_have_different_runtime_outcomes() {
    let wall: Vec<_> = (0..7).map(|y| (5, y)).collect();
    for (policy, end) in [("Stop", cell(1, 3)), ("Project", cell(4, 3))] {
        let (mut sim, id) = setup(&format!("UnreachableGoal={policy}"), &wall, cell(1, 3));
        issue(&mut sim, id, cell(9, 3));
        let path = finish(&mut sim, id);
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            end,
            "{policy}: {path:?}"
        );
        assert!(sim.movement_status(id).unwrap().ready);
    }
}

#[test]
fn unreachable_missing_policy_matches_stop() {
    let wall: Vec<_> = (0..7).map(|y| (5, y)).collect();
    let mut traces = Vec::new();
    for policy in ["", "UnreachableGoal=Stop"] {
        let (mut sim, id) = setup(policy, &wall, cell(1, 3));
        issue(&mut sim, id, cell(9, 3));
        traces.push(finish(&mut sim, id));
    }
    assert_eq!(traces[0], traces[1]);
}

#[test]
fn blocked_goal_adjacent_and_fail_are_distinct() {
    for (policy, expected) in [("Adjacent", cell(7, 3)), ("Fail", cell(1, 3))] {
        let (mut sim, id) = setup(&format!("BlockedGoal={policy}"), &[(8, 3)], cell(1, 3));
        issue(&mut sim, id, cell(8, 3));
        println!(
            "blocked policy={policy} diagnostics={:?}",
            sim.movement_diagnostics()
        );
        let path = finish(&mut sim, id);
        assert_eq!(
            sim.position(id).unwrap().cell_floor(),
            expected,
            "{policy}: {path:?}"
        );
    }
}

#[test]
fn blocked_goal_policy_survives_multi_unit_orders() {
    for policy in ["Fail", "Adjacent"] {
        for kind in ["Move", "AttackMove", "Patrol"] {
            let (mut sim, first) = setup(&format!("BlockedGoal={policy}"), &[(8, 3)], cell(1, 2));
            let template = compile_ini("blocker.ini", UNIT)
                .unwrap()
                .symbols
                .template("Unit")
                .unwrap();
            sim.step(&[Command::Spawn {
                template,
                house: HouseId(0),
                position: position(1, 4),
            }])
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            assert_eq!(ids[0], first);
            let start: Vec<_> = ids.iter().map(|&id| sim.position(id).unwrap()).collect();
            let target = cell(8, 3);
            let command = match kind {
                "Move" => Command::Move {
                    house: HouseId(0),
                    entities: ids.clone(),
                    target,
                    append: false,
                },
                "AttackMove" => Command::AttackMove {
                    house: HouseId(0),
                    entities: ids.clone(),
                    target,
                    append: false,
                },
                _ => Command::Patrol {
                    house: HouseId(0),
                    entities: ids.clone(),
                    points: vec![target],
                    append: false,
                },
            };
            sim.step(&[command]).unwrap();
            let mut visited = vec![false; ids.len()];
            for _ in 0..200 {
                for (i, &id) in ids.iter().enumerate() {
                    let current = sim.position(id).unwrap().cell_floor();
                    visited[i] |= (current.x - target.x)
                        .abs()
                        .max((current.y - target.y).abs())
                        == 1;
                    if policy == "Fail" {
                        assert_eq!(
                            sim.position(id),
                            Some(start[i]),
                            "{kind} Fail moved unit {i}"
                        );
                    }
                }
                if policy == "Adjacent" && visited.iter().all(|&near| near) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            if policy == "Adjacent" {
                assert!(
                    visited.iter().all(|&near| near),
                    "{kind} did not reach target neighborhood: {visited:?}"
                );
            }
        }
    }
}

#[test]
fn multi_unit_adjacent_targets_only_reachable_side_of_sealed_wall() {
    let wall: Vec<_> = (0..7).map(|y| (5, y)).collect();
    for start_x in [1, 9] {
        for reverse in [false, true] {
            for policy in ["", "BlockedGoal=Adjacent", "BlockedGoal=Fail"] {
                let (mut sim, first) = setup(policy, &wall, cell(start_x, 2));
                let template = compile_ini("blocker.ini", UNIT)
                    .unwrap()
                    .symbols
                    .template("Unit")
                    .unwrap();
                sim.step(&[Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: position(start_x, 4),
                }])
                .unwrap();
                let mut ids: Vec<_> = sim.entities().collect();
                assert_eq!(ids[0], first);
                if reverse {
                    ids.reverse();
                }
                let starts: Vec<_> = ids.iter().map(|&id| sim.position(id).unwrap()).collect();
                let target = cell(5, 3);
                sim.step(&[Command::Move {
                    house: HouseId(0),
                    entities: ids.clone(),
                    target,
                    append: false,
                }])
                .unwrap();
                for _ in 0..250 {
                    let cells: Vec<_> = ids
                        .iter()
                        .map(|&id| sim.position(id).unwrap().cell_floor())
                        .collect();
                    assert_ne!(cells[0], cells[1], "overlapping units");
                    if ids.iter().all(|&id| sim.movement_status(id).unwrap().ready) {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                for (i, &id) in ids.iter().enumerate() {
                    if policy == "BlockedGoal=Fail" {
                        assert_eq!(sim.position(id), Some(starts[i]));
                    } else {
                        let end = sim.position(id).unwrap().cell_floor();
                        assert_eq!(
                            end.x,
                            if start_x == 1 { 4 } else { 6 },
                            "policy={policy:?} reverse={reverse} start={start_x}, end={end:?}"
                        );
                        assert!((end.y - target.y).abs() <= 1, "{end:?}");
                        assert!(sim.movement_status(id).unwrap().ready);
                    }
                }
            }
        }
    }
}

#[test]
fn mixed_surface_formation_retains_each_actors_authored_goal_policy() {
    let ini = "\
[Locomotor:Land]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Ground\n\
[Locomotor:Sea]\nMode=Ground\nSpeedPerTick=0.25\nSurfaces=Water\n\
[Entity:Unit]\nLocomotor=Land\n\
[Entity:Boat]\nLocomotor=Sea\n";
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: if x >= 5 { 3 } else { 0 },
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
    for policy in ["BlockedGoal=Adjacent", "BlockedGoal=Fail"] {
        for reverse in [false, true] {
            let (mut sim, land) = setup_map(policy, ini, map.clone(), cell(1, 3));
            let boat_template = compile_ini("mixed.ini", ini)
                .unwrap()
                .symbols
                .template("Boat")
                .unwrap();
            sim.step(&[Command::Spawn {
                template: boat_template,
                house: HouseId(0),
                position: position(8, 3),
            }])
            .unwrap();
            let boat = sim.entities().find(|&entity| entity != land).unwrap();
            let mut entities = vec![land, boat];
            if reverse {
                entities.reverse();
            }
            sim.step(&[Command::Move {
                house: HouseId(0),
                entities,
                target: cell(5, 3),
                append: false,
            }])
            .unwrap();
            for _ in 0..200 {
                if [land, boat]
                    .into_iter()
                    .all(|id| sim.movement_status(id).unwrap().ready)
                {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.position(boat).unwrap().cell_floor(),
                cell(5, 3),
                "{policy}, reverse={reverse}"
            );
            assert_eq!(
                sim.position(land).unwrap().cell_floor(),
                if policy.ends_with("Fail") {
                    cell(1, 3)
                } else {
                    cell(4, 3)
                },
                "{policy}, reverse={reverse}"
            );
        }
    }
}

#[test]
fn blocked_formation_uses_reachable_side_of_structural_wall() {
    let ini = format!("{UNIT}\n[Entity:Wall]\nFootprint=Rect(1,1)\n");
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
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
    let (mut sim, first) = setup_map("", &ini, map, cell(1, 2));
    let symbols = compile_ini("structural.ini", &ini).unwrap().symbols;
    let mut spawns = vec![Command::Spawn {
        template: symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: position(1, 4),
    }];
    spawns.extend((0..7).map(|y| Command::Spawn {
        template: symbols.template("Wall").unwrap(),
        house: HouseId(1),
        position: position(5, y),
    }));
    sim.step(&spawns).unwrap();
    let units: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(symbols.template("Unit").unwrap()))
        .collect();
    assert_eq!(units.len(), 2);
    assert_eq!(units[0], first);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: cell(5, 3),
        append: false,
    }])
    .unwrap();
    for _ in 0..250 {
        assert_ne!(
            sim.position(units[0]).unwrap().cell_floor(),
            sim.position(units[1]).unwrap().cell_floor()
        );
        if units
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    for id in units {
        let end = sim.position(id).unwrap().cell_floor();
        assert_eq!(end.x, 4, "{end:?}");
        assert!((end.y - 3).abs() <= 1, "{end:?}");
        assert!(sim.movement_status(id).unwrap().ready);
    }
}

#[test]
fn large_structural_wall_checks_near_side_before_budget_is_exhausted() {
    let ini = format!("{UNIT}\n[Entity:Wall]\nFootprint=Rect(1,1)\n");
    let map = StaticMap::from_cells(
        (0..128)
            .flat_map(|y| {
                (0..128).map(move |x| {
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
    let (mut sim, first) = setup_map("", &ini, map, cell(126, 62));
    let symbols = compile_ini("large-structural.ini", &ini).unwrap().symbols;
    let mut spawns = vec![Command::Spawn {
        template: symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: position(126, 64),
    }];
    spawns.extend((0..128).map(|y| Command::Spawn {
        template: symbols.template("Wall").unwrap(),
        house: HouseId(1),
        position: position(64, y),
    }));
    sim.step(&spawns).unwrap();
    let units: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(symbols.template("Unit").unwrap()))
        .collect();
    assert_eq!(units[0], first);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: cell(64, 63),
        append: false,
    }])
    .unwrap();
    println!(
        "large structural work {:?}, diagnostics {:?}",
        sim.movement_work(),
        sim.movement_diagnostics()
    );
    assert!(
        !sim.movement_diagnostics()
            .iter()
            .any(|item| item.kind == engine_sim::MovementDiagnosticKind::FormationBudget),
        "{:?}",
        sim.movement_diagnostics()
    );
    for _ in 0..600 {
        let positions: Vec<_> = units
            .iter()
            .map(|&id| sim.position(id).unwrap().cell_floor())
            .collect();
        assert_ne!(positions[0], positions[1]);
        if units
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    for id in units {
        let end = sim.position(id).unwrap().cell_floor();
        assert_eq!(end.x, 65, "{end:?}");
        assert!((end.y - 63).abs() <= 1, "{end:?}");
        assert!(sim.movement_status(id).unwrap().ready);
    }
}

#[test]
fn diagonal_cost_comparison_records_runtime_xy_and_arrival() {
    let mut observations = Vec::new();
    for diagonal in [1004, 1050, 1414] {
        // These obstacles give low-diagonal and geometric costs distinct
        // minimum-cost routes before smoothing.
        let settings =
            format!("OrthogonalStepCost=1000\nDiagonalStepCost={diagonal}\nCornerMode=Strict");
        let blocked = [(2, 2), (4, 3), (4, 4)];
        let (mut sim, id) = setup(&settings, &blocked, cell(1, 3));
        issue(&mut sim, id, cell(9, 3));
        let mut xy = finish(&mut sim, id);
        let start = position(1, 3);
        xy.insert(0, (start.x.to_bits(), start.y.to_bits()));
        assert_eq!(sim.position(id).unwrap().cell_floor(), cell(9, 3));
        let mut cells = Vec::new();
        for &(x, y) in &xy {
            let c = cell((x >> 32) as i32, (y >> 32) as i32);
            assert!(!blocked.contains(&(c.x, c.y)));
            if cells.last() != Some(&c) {
                cells.push(c);
            }
        }
        let distance: u128 = xy
            .windows(2)
            .map(|segment| {
                let dx = i128::from(segment[1].0 - segment[0].0);
                let dy = i128::from(segment[1].1 - segment[0].1);
                ((dx * dx + dy * dy) as u128).isqrt()
            })
            .sum();
        println!(
            "diagonal={diagonal} frames={} distance_q32={distance} cells={cells:?} xy={xy:?}",
            xy.len()
        );
        let directions: Vec<_> = xy
            .windows(2)
            .filter_map(|pair| {
                let dy = pair[1].1 - pair[0].1;
                (dy != 0).then_some(dy.signum())
            })
            .collect();
        let reversals = directions
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        observations.push((cells, distance, reversals));
    }
    assert!(observations[0].0.iter().any(|cell| cell.y == 5));
    assert!(observations[1].0.iter().any(|cell| cell.y == 5));
    assert!(observations[2].0.iter().any(|cell| cell.y == 2));
    assert!(observations[0].1 > observations[2].1);
    assert!(observations.iter().all(|observation| observation.2 == 1));
}

#[test]
fn corner_modes_choose_routes_around_blocked_terrain() {
    for mode in ["Loose", "TerrainOnly", "Strict"] {
        let (mut sim, id) = setup(&format!("CornerMode={mode}"), &[(2, 1)], cell(1, 1));
        issue(&mut sim, id, cell(3, 3));
        let xy = finish(&mut sim, id);
        assert_eq!(sim.position(id).unwrap().cell_floor(), cell(3, 3), "{mode}");
        let deviated = xy.iter().any(|&(x, y)| x != y);
        assert_eq!(deviated, mode != "Loose", "{mode}: {xy:?}");
    }
}

#[test]
fn strict_corner_checks_dynamic_occupants_terrain_only_does_not() {
    for mode in ["Loose", "TerrainOnly", "Strict"] {
        let (mut sim, id) = setup(&format!("CornerMode={mode}"), &[], cell(1, 1));
        let template = compile_ini("blocker.ini", UNIT)
            .unwrap()
            .symbols
            .template("Unit")
            .unwrap();
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(1),
            position: position(2, 1),
        }])
        .unwrap();
        issue(&mut sim, id, cell(3, 3));
        let xy = finish(&mut sim, id);
        assert_eq!(sim.position(id).unwrap().cell_floor(), cell(3, 3), "{mode}");
        let deviated = xy.iter().any(|&(x, y)| x != y);
        assert_eq!(deviated, mode == "Strict", "{mode}: {xy:?}");
    }
}

#[test]
fn smoothed_detour_preserves_configured_slope_speed() {
    let blocked = [(2, 2), (4, 3), (4, 4)];
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: if (x, y) == (3, 5) { 1 } else { 0 },
                            blocked: blocked.contains(&(x, y)),
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut observations = Vec::new();
    for factor in ["1", "0.25"] {
        let ini = UNIT.replace(
            "SpeedPerTick=0.25",
            &format!("SpeedPerTick=0.25\nUphillSpeedFactor={factor}"),
        );
        let (mut sim, id) = setup_map("CornerMode=Strict", &ini, map.clone(), cell(1, 3));
        issue(&mut sim, id, cell(9, 3));
        let mut smooth = sim.movement_work().smooth_checks;
        let mut trace = Vec::new();
        for _ in 0..300 {
            trace.push(sim.position(id).unwrap());
            if sim.movement_status(id).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
            smooth += sim.movement_work().smooth_checks;
        }
        assert!(smooth > 0, "scenario did not exercise path smoothing");
        assert_eq!(sim.position(id).unwrap().cell_floor(), cell(9, 3));
        assert!(
            trace
                .iter()
                .any(|position| position.cell_floor() == cell(3, 5)),
            "{trace:?}"
        );
        observations.push(trace);
    }
    assert_ne!(observations[0], observations[1]);
    assert!(observations[1].len() > observations[0].len());
}

fn temporary_blockage(settings: &str) -> (Vec<usize>, Vec<(i64, i64)>) {
    let blocked: Vec<_> = (0..7)
        .filter(|&y| y != 3)
        .flat_map(|y| (0..11).map(move |x| (x, y)))
        .collect();
    let (mut sim, mover) = setup(settings, &blocked, cell(1, 3));
    let template = compile_ini("blocker.ini", UNIT)
        .unwrap()
        .symbols
        .template("Unit")
        .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(1),
        position: position(5, 3),
    }])
    .unwrap();
    let blocker = sim.entities().find(|&id| id != mover).unwrap();
    issue(&mut sim, mover, cell(9, 3));
    let mut searches = vec![sim.movement_work().search_pops];
    for _ in 0..17 {
        assert!(sim.position(mover).unwrap().cell_floor().x < 5);
        sim.step(&[]).unwrap();
        searches.push(sim.movement_work().search_pops);
    }
    sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    let xy = finish(&mut sim, mover);
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(9, 3));
    (searches, xy)
}

#[test]
fn path_delay_missing_and_configured_waits_for_temporary_blocker() {
    let missing = temporary_blockage("");
    let default = temporary_blockage("PathDelay=8");
    let fast = temporary_blockage("PathDelay=3");
    let slow = temporary_blockage("PathDelay=12");
    assert_eq!(missing, default, "missing PathDelay must use the default");
    println!(
        "temporary blockage search pops: fast={:?}, slow={:?}",
        fast.0, slow.0
    );
    assert_ne!(fast.0, slow.0, "PathDelay must change the retry schedule");
}

fn three_slot_blocked_straight_retry(delay: u16) -> (Vec<usize>, usize) {
    let three = UNIT.replace("Locomotor=Track", "Locomotor=Track\nSubCellSlots=3");
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: y != 1,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let (mut sim, mover) = setup_map(&format!("PathDelay={delay}"), &three, map, cell(1, 1));
    let template = compile_ini("three.ini", &three)
        .unwrap()
        .symbols
        .template("Unit")
        .unwrap();
    issue(&mut sim, mover, cell(9, 1));
    assert!(sim.movement_work().straight_checks > 0);
    assert_eq!(sim.movement_work().search_pops, 0);
    sim.step(
        &(0..3)
            .map(|_| Command::Spawn {
                template,
                house: HouseId(1),
                position: position(5, 1),
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let blockers: Vec<_> = sim.entities().filter(|&id| id != mover).collect();
    assert_eq!(blockers.len(), 3);
    let mut searches = vec![sim.movement_work().search_pops];
    for _ in 0..35 {
        sim.step(&[]).unwrap();
        searches.push(sim.movement_work().search_pops);
    }
    let removal: Vec<_> = blockers
        .into_iter()
        .map(|entity| Command::Despawn { entity })
        .collect();
    sim.step(&removal).unwrap();
    let trace = finish(&mut sim, mover);
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(9, 1));
    (searches, trace.len())
}

#[test]
fn path_delay_controls_replanning_after_three_slot_straight_path_is_blocked() {
    let (fast, _) = three_slot_blocked_straight_retry(3);
    let (slow, _) = three_slot_blocked_straight_retry(12);
    println!("Three installed straight retry searches: fast={fast:?} slow={slow:?}");
    let first = |trace: &[usize]| {
        trace
            .iter()
            .position(|&pops| pops > 0)
            .expect("missing retry search")
    };
    assert!(first(&fast) < first(&slow), "fast={fast:?}, slow={slow:?}");
}
