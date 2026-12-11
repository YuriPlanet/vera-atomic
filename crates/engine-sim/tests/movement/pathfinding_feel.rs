// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end INI movement scenarios; maps and commands exercise public APIs.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const BASE: &str = "\
[Locomotor:Track]\nMode=Ground\nSpeed=32\nTurnRate=16\n\
MoveWhileTurningAngle=45\nCornerSpeedFactor=0.75\nCarryOverResidual=true\n\
[Entity:Unit]\nLocomotor=Track\n\
[Entity:Wall]\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}
fn map(width: i32, height: i32, blocked: &[(i32, i32)], water: &[(i32, i32)]) -> StaticMap {
    StaticMap::from_cells(
        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: if water.contains(&(x, y)) { 3 } else { 0 },
                            height: 0,
                            blocked: blocked.contains(&(x, y)),
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}
fn fixture(ini: &str, map: StaticMap) -> (Sim, Symbols) {
    let compiled = compile_ini("pathfinding-feel.ini", ini).unwrap();
    let houses = [0, 0, 1]
        .map(|alliance| HouseSetup { side: 0, alliance })
        .to_vec();
    (
        Sim::try_new_on_map(compiled.rules, houses, Arc::new(map)).unwrap(),
        compiled.symbols,
    )
}
fn spawn(template: TemplateId, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}
fn order(entity: EntityId, target: CellCoord) -> Command {
    Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target,
        append: false,
    }
}
fn advance_until_ready(sim: &mut Sim, entity: EntityId, max: usize) {
    for _ in 0..max {
        if sim.movement_status(entity).unwrap().ready {
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!(
        "unit did not finish its order in {max} frames: {:?}, {:?}, {:?}",
        sim.position(entity),
        sim.movement_status(entity),
        sim.movement_diagnostics()
    );
}

#[test]
fn turn_threshold_is_inclusive_and_large_angles_stop() {
    for (angle, turn_rate, should_move) in [
        (45, 4096, true),
        (44, 4096, false),
        (45, 32768, true),
        (44, 32768, false),
    ] {
        let ini = BASE
            .replace(
                "MoveWhileTurningAngle=45",
                &format!("MoveWhileTurningAngle={angle}"),
            )
            .replace("TurnRate=16", &format!("TurnRate={}", turn_rate / 256));
        let (mut sim, symbols) = fixture(&ini, map(6, 6, &[], &[]));
        sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
            .unwrap();
        let unit = sim.entities().next().unwrap();
        let start = sim.position(unit).unwrap();
        sim.step(&[order(unit, cell(3, 3))]).unwrap();
        assert_eq!(
            sim.facing(unit),
            Some(if turn_rate == 4096 { 4096 } else { 8192 }),
            "{angle}, {turn_rate}"
        );
        let now = sim.position(unit).unwrap();
        assert_eq!(now != start, should_move, "{angle}");
        if should_move {
            let dx = i128::from(now.x.to_bits() - start.x.to_bits());
            let dy = i128::from(now.y.to_bits() - start.y.to_bits());
            assert!(dx > 0 && dy > 0);
            let distance = ((dx * dx + dy * dy) as u128).isqrt();
            assert!(
                distance.abs_diff(3_u128 << 29) <= 2,
                "{angle}, {turn_rate}: {distance}"
            );
        } else if turn_rate == 32768 {
            sim.step(&[]).unwrap();
            let aligned = sim.position(unit).unwrap();
            let dx = i128::from(aligned.x.to_bits() - start.x.to_bits());
            let dy = i128::from(aligned.y.to_bits() - start.y.to_bits());
            let distance = ((dx * dx + dy * dy) as u128).isqrt();
            assert!(distance.abs_diff(1_u128 << 31) <= 2, "aligned: {distance}");
        }
    }
}

fn corridor() -> StaticMap {
    let traversable = [(1, 1), (2, 1), (2, 2), (2, 3), (3, 3)];
    let blocked: Vec<_> = (0..5)
        .flat_map(|y| (0..5).map(move |x| (x, y)))
        .filter(|xy| !traversable.contains(xy))
        .collect();
    map(5, 5, &blocked, &[])
}

#[test]
fn residual_crosses_a_free_corner_but_never_an_occupied_cell() {
    let ini = format!("[Pathfinding]\nCornerMode=Strict\n{BASE}")
        .replace("Speed=32", "Speed=48")
        .replace("TurnRate=16", "TurnRate=128")
        .replace("MoveWhileTurningAngle=45", "MoveWhileTurningAngle=180")
        .replace("CornerSpeedFactor=0.75", "CornerSpeedFactor=1.0");
    let mut observed = Vec::new();
    for carry in [true, false] {
        let ini = ini.replace(
            "CarryOverResidual=true",
            &format!("CarryOverResidual={carry}"),
        );
        let (mut sim, symbols) = fixture(&ini, corridor());
        sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
            .unwrap();
        let unit = sim.entities().next().unwrap();
        sim.step(&[order(unit, cell(3, 3))]).unwrap();
        sim.step(&[]).unwrap();
        observed.push(sim.position(unit).unwrap());
        advance_until_ready(&mut sim, unit, 30);
        assert_eq!(sim.position(unit), Some(position(3, 3)));
    }
    assert!(
        observed[0].y > observed[1].y,
        "residual must advance beyond the intermediate center"
    );

    let (mut sim, symbols) = fixture(&ini, corridor());
    sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
        .unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[order(unit, cell(3, 3))]).unwrap();
    sim.step(&[spawn(symbols.template("Wall").unwrap(), 1, 2, 2)])
        .unwrap();
    for _ in 0..12 {
        assert_ne!(sim.position(unit).unwrap().cell_floor(), cell(2, 2));
        sim.step(&[]).unwrap();
    }
}

#[test]
fn smoothed_detour_replans_after_dynamic_blocker() {
    let ini = BASE
        .replace("TurnRate=16", "TurnRate=128")
        .replace("MoveWhileTurningAngle=45", "MoveWhileTurningAngle=180")
        .replace("CornerSpeedFactor=0.75", "CornerSpeedFactor=1.0");
    // A wall has two gates: a short northern route and a longer southern one.
    let blocked: Vec<_> = (1..5).map(|y| (4, y)).collect();
    let (mut control, symbols) = fixture(&ini, map(11, 6, &blocked, &[]));
    control
        .step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
        .unwrap();
    let control_unit = control.entities().next().unwrap();
    control.step(&[order(control_unit, cell(9, 1))]).unwrap();
    let mut used_north_gate = false;
    for _ in 0..120 {
        used_north_gate |= control.position(control_unit).unwrap().cell_floor() == cell(4, 0);
        if control.movement_status(control_unit).unwrap().ready {
            break;
        }
        control.step(&[]).unwrap();
    }
    assert!(
        used_north_gate,
        "the unblocked route must use the short gate"
    );
    assert_eq!(control.position(control_unit), Some(position(9, 1)));

    let mut sims = [
        fixture(&ini, map(11, 6, &blocked, &[])),
        fixture(&ini, map(11, 6, &blocked, &[])),
    ];
    let mut smooth_work = 0;
    let mut resumed_search = false;
    for (sim, symbols) in &mut sims {
        sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
            .unwrap();
        let unit = sim.entities().next().unwrap();
        sim.step(&[order(unit, cell(9, 1))]).unwrap();
        smooth_work += sim.movement_work().smooth_checks;
        // Install the obstacle after the original path is planned, before its gate.
        sim.step(&[spawn(symbols.template("Wall").unwrap(), 1, 4, 0)])
            .unwrap();
        resumed_search |= sim.movement_work().search_pops > 0;
    }
    let unit = sims[0].0.entities().next().unwrap();
    let mut used_south_gate = false;
    for _ in 0..160 {
        let at = sims[0].0.position(unit).unwrap().cell_floor();
        used_south_gate |= at == cell(4, 5);
        if sims[0].0.movement_status(unit).unwrap().ready {
            break;
        }
        for (sim, _) in &mut sims {
            let at = sim.position(unit).unwrap().cell_floor();
            assert_ne!(at, cell(4, 0));
            assert!(!blocked.contains(&(at.x, at.y)));
            sim.step(&[]).unwrap();
            smooth_work += sim.movement_work().smooth_checks;
            resumed_search |= sim.movement_work().search_pops > 0;
        }
        assert_eq!(sims[0].0.state_hash(), sims[1].0.state_hash());
    }
    assert!(
        smooth_work > 0,
        "detour should exercise bounded segment smoothing"
    );
    assert!(
        resumed_search,
        "the blocked northern gate should trigger a search"
    );
    assert!(used_south_gate, "replanned route must use the other gate");
    assert_eq!(sims[0].0.position(unit), Some(position(9, 1)));
    assert!(sims[0].0.movement_status(unit).unwrap().ready);
}
#[test]
fn side_yield_is_allied_and_near_full_target_completes() {
    let ini = format!(
        "[Pathfinding]\nCloseEnoughRadius=0\nCornerMode=Strict\nDiagonalStepCost=2000\nIdleAllyCost=1\nBlockedNeighborPenalty=0\n{}",
        BASE.replace("TurnRate=16", "TurnRate=128")
            .replace("MoveWhileTurningAngle=45", "MoveWhileTurningAngle=180")
    );
    for (blocker_house, should_yield) in [(1, true), (2, false)] {
        let (mut sim, symbols) = fixture(&ini, map(7, 5, &[], &[]));
        let template = symbols.template("Unit").unwrap();
        sim.step(&[
            spawn(template, 0, 1, 2),
            spawn(template, blocker_house, 2, 2),
        ])
        .unwrap();
        let units: Vec<_> = sim.entities().collect();
        sim.step(&[order(units[0], cell(5, 2))]).unwrap();
        assert_eq!(sim.movement_work().yields_awarded > 0, should_yield);
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        if should_yield {
            let p = sim.position(units[1]).unwrap().cell_floor();
            assert_eq!(p.x, 2, "an open perpendicular cell takes priority");
            assert_ne!(p.y, 2);
        } else {
            assert_eq!(sim.position(units[1]), Some(position(2, 2)));
        }
    }

    let slow = ini.replace("Speed=32", "Speed=8");
    for depth in [0, 2] {
        let configured = slow.replacen(
            "[Pathfinding]\n",
            &format!("[Pathfinding]\nScatterChainDepth={depth}\n"),
            1,
        );
        let (mut sim, symbols) = fixture(&configured, map(9, 5, &[], &[]));
        let template = symbols.template("Unit").unwrap();
        sim.step(&[spawn(template, 0, 1, 2)]).unwrap();
        let requester = sim.entities().next().unwrap();
        sim.step(&[order(requester, cell(5, 2))]).unwrap();
        let fill: Vec<_> = (1..=3)
            .flat_map(|y| {
                (4..=6).filter_map(move |x| ((x, y) != (4, 2)).then_some(spawn(template, 1, x, y)))
            })
            .collect();
        sim.step(&fill).unwrap();
        let entities: Vec<_> = sim.entities().collect();
        let target_blocker = *entities
            .iter()
            .find(|&&id| sim.position(id).unwrap().cell_floor() == cell(5, 2))
            .unwrap();
        let mut awards = 0;
        for _ in 0..160 {
            let mut leases = Vec::new();
            for &entity in &entities {
                let debug = sim.debug_movement(entity).unwrap();
                for lease in [debug.occupied, debug.reserved].into_iter().flatten() {
                    assert_eq!(lease.surface, 0);
                    assert_eq!(lease.subcell, None);
                    assert!(
                        !leases.contains(&lease.cell),
                        "overlapping lease at {:?}",
                        lease.cell
                    );
                    leases.push(lease.cell);
                }
            }
            awards += sim.movement_work().yields_awarded;
            if sim.movement_status(requester).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let expected = if depth == 0 { cell(4, 2) } else { cell(5, 2) };
        assert_eq!(sim.position(requester).unwrap().cell_floor(), expected);
        assert!(sim.movement_status(requester).unwrap().ready);
        let requester_lease = sim.debug_movement(requester).unwrap().occupied.unwrap();
        assert_eq!(requester_lease.cell, expected);
        if depth == 0 {
            assert_eq!(
                sim.position(target_blocker).unwrap().cell_floor(),
                cell(5, 2)
            );
            assert_eq!(awards, 0);
        } else {
            assert_ne!(
                sim.position(target_blocker).unwrap().cell_floor(),
                cell(5, 2)
            );
            assert!(awards > 0);
            assert!(
                entities
                    .iter()
                    .copied()
                    .filter(|&id| id != requester)
                    .any(|id| {
                        let at = sim.position(id).unwrap().cell_floor();
                        !(4..=6).contains(&at.x) || !(1..=3).contains(&at.y)
                    }),
                "a blocking ally must leave the filled neighborhood"
            );
        }
        let stable = sim.position(requester);
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            assert_eq!(sim.position(requester), stable);
            assert!(sim.movement_status(requester).unwrap().ready);
        }
    }
}

#[test]
fn centroid_formation_preserves_mixed_surface_compatibility() {
    let ini = "\
[Locomotor:Land]\nMode=Ground\nSpeed=32\nSurfaces=Ground\n\
[Locomotor:Water]\nMode=Ground\nSpeed=32\nSurfaces=Water\n\
[Locomotor:Both]\nMode=Ground\nSpeed=32\nSurfaces=Ground|Water\n\
[Entity:Land]\nLocomotor=Land\n\
[Entity:Water]\nLocomotor=Water\n\
[Entity:Both]\nLocomotor=Both\n";
    let water: Vec<_> = (0..3).flat_map(|y| (3..7).map(move |x| (x, y))).collect();
    let (mut sim, symbols) = fixture(ini, map(7, 3, &[], &water));
    let land = symbols.template("Land").unwrap();
    let sea = symbols.template("Water").unwrap();
    let both = symbols.template("Both").unwrap();
    sim.step(&[
        spawn(land, 0, 1, 1),
        spawn(sea, 0, 4, 1),
        spawn(both, 0, 2, 1),
    ])
    .unwrap();
    let id = |sim: &Sim, template| {
        sim.entities()
            .find(|&id| sim.template(id) == Some(template))
            .unwrap()
    };
    let land_id = id(&sim, land);
    let sea_id = id(&sim, sea);
    let both_id = id(&sim, both);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![land_id, sea_id, both_id],
        target: cell(3, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        if [land_id, sea_id, both_id]
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let land_pos = sim.position(land_id).unwrap().cell_floor();
    let sea_pos = sim.position(sea_id).unwrap().cell_floor();
    let both_pos = sim.position(both_id).unwrap().cell_floor();
    assert!(land_pos.x < 3);
    assert!(sea_pos.x >= 3);
    assert_eq!(both_pos, cell(3, 1), "centroid anchor receives the target");
    assert_ne!(land_pos, sea_pos);
    assert_ne!(land_pos, both_pos);
    assert_ne!(sea_pos, both_pos);
    assert!(
        [land_id, sea_id, both_id]
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready)
    );
}

#[test]
fn disconnected_target_projects_to_nearest_reachable_zone() {
    let ini = format!("[Pathfinding]\nUnreachableGoal=Project\n{BASE}")
        .replace("TurnRate=16", "TurnRate=128")
        .replace("MoveWhileTurningAngle=45", "MoveWhileTurningAngle=180");
    let blocked: Vec<_> = (0..7).map(|y| (5, y)).collect();
    let (mut sim, symbols) = fixture(&ini, map(11, 7, &blocked, &[]));
    sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 3)])
        .unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[order(unit, cell(9, 3))]).unwrap();
    let mut rejected = sim.movement_work().zone_rejects;
    let mut projected = sim.movement_work().projection_checks;
    for _ in 0..100 {
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
        rejected += sim.movement_work().zone_rejects;
        projected += sim.movement_work().projection_checks;
    }
    assert!(
        rejected > 0,
        "disconnected target must take the zone precheck"
    );
    assert!(
        projected > 0 && projected <= 11 * 7,
        "projection must be bounded: {projected}"
    );
    assert_eq!(sim.position(unit), Some(position(4, 3)));
    assert!(sim.movement_status(unit).unwrap().ready);
}

#[test]
fn blocked_diagonal_is_not_a_successful_near_goal() {
    let ini = format!("[Pathfinding]\nCornerMode=Strict\n{BASE}");
    let (mut sim, symbols) = fixture(&ini, map(7, 7, &[(3, 2)], &[]));
    let template = symbols.template("Unit").unwrap();
    sim.step(&[spawn(template, 0, 2, 2)]).unwrap();
    let requester = sim.entities().next().unwrap();
    sim.step(&[order(requester, cell(3, 3))]).unwrap();
    assert_eq!(sim.position(requester), Some(position(2, 2)));
    let fill: Vec<_> = (2..=4)
        .flat_map(|y| {
            (2..=4).filter_map(move |x| {
                ((x, y) != (2, 2) && (x, y) != (3, 2)).then_some(spawn(template, 1, x, y))
            })
        })
        .collect();
    sim.step(&fill).unwrap();
    let mut tried_yield = sim.movement_work().yield_requests > 0;
    for _ in 0..40 {
        let status = sim.movement_status(requester).unwrap();
        assert!(
            !status.ready,
            "a blocked diagonal must not complete the order"
        );
        assert_eq!(status.arrivals, 0);
        if tried_yield {
            break;
        }
        sim.step(&[]).unwrap();
        tried_yield |= sim.movement_work().yield_requests > 0;
    }
    assert!(
        tried_yield,
        "scenario must reach an actual occupied-cell yield request"
    );
}

#[test]
fn residual_uses_next_segment_terrain_and_applies_modifier_once() {
    let traversable = [(1, 1), (1, 2), (2, 2), (3, 2)];
    for (rough, slowed, expected_bits) in [
        (false, false, 1_i64 << 28),
        (true, false, 1_i64 << 25),
        (false, true, 1_i64 << 27),
    ] {
        let ini = "\
[Pathfinding]\nCornerMode=Strict\n\
[Locomotor:Track]\nMode=Ground\nSpeed=64\nTurnRate=128\n\
MoveWhileTurningAngle=180\nCornerSpeedFactor=0.25\nCarryOverResidual=true\n\
SpeedByLand=Rough(0.125)\n\
[Status:Slow]\nModifiers=MoveSpeed(0.5)\n\
[Entity:Unit]\nLocomotor=Track\n";
        let ini = if slowed {
            format!("{ini}Statuses=Slow\n")
        } else {
            ini.to_owned()
        };
        let terrain = StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: if rough && (x, y) == (1, 2) { 2 } else { 0 },
                                height: 0,
                                blocked: !traversable.contains(&(x, y)),
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let (mut sim, symbols) = fixture(&ini, terrain);
        sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 1, 1)])
            .unwrap();
        let unit = sim.entities().next().unwrap();
        sim.step(&[order(unit, cell(3, 2))]).unwrap();
        let mut crossed_corner = false;
        for _ in 0..20 {
            let pose = sim.position(unit).unwrap();
            if pose.x > position(1, 1).x {
                assert_eq!(pose.y, position(1, 2).y);
                let dx = pose.x.to_bits() - position(1, 1).x.to_bits();
                assert_eq!(dx, expected_bits, "rough={rough}, slowed={slowed}");
                crossed_corner = true;
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(crossed_corner, "rough={rough}, slowed={slowed}");
    }
}

#[test]
fn disconnected_target_projecting_to_current_cell_finishes_without_retry() {
    let blocked = [(1, 0), (1, 1), (1, 2)];
    let ini = format!("[Pathfinding]\nUnreachableGoal=Project\n{BASE}");
    let (mut sim, symbols) = fixture(&ini, map(3, 3, &blocked, &[]));
    sim.step(&[spawn(symbols.template("Unit").unwrap(), 0, 0, 1)])
        .unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[order(unit, cell(2, 1))]).unwrap();
    let mut saw_projection = sim.movement_work().zone_rejects > 0;
    for _ in 0..20 {
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
        saw_projection |= sim.movement_work().zone_rejects > 0;
    }
    assert!(saw_projection);
    assert_eq!(sim.position(unit), Some(position(0, 1)));
    assert!(sim.movement_status(unit).unwrap().ready);
    let arrivals = sim.movement_status(unit).unwrap().arrivals;
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(unit), Some(position(0, 1)));
        assert!(sim.movement_status(unit).unwrap().ready);
        assert_eq!(sim.movement_status(unit).unwrap().arrivals, arrivals);
        assert_eq!(sim.movement_work().requests, 0);
        assert_eq!(sim.movement_work().search_pops, 0);
        assert_eq!(sim.movement_work().zone_rejects, 0);
    }
}

#[test]
fn remote_surface_preserves_flat_detour_and_residual_timing() {
    let ini = format!("[Pathfinding]\nCornerMode=Strict\n{BASE}")
        .replace("Speed=32", "Speed=48")
        .replace("TurnRate=16", "TurnRate=128")
        .replace("MoveWhileTurningAngle=45", "MoveWhileTurningAngle=180")
        .replace("CornerSpeedFactor=0.75", "CornerSpeedFactor=1.0");
    let layered = format!(
        "{ini}\n[SurfaceSpan:Remote]\nSurfaceId=7\nFrom=4,4\nTo=4,4\nHeight=2\nLandType=Clear\n"
    );
    let (mut flat, flat_symbols) = fixture(&ini, corridor());
    let (mut with_surface, surface_symbols) = fixture(&layered, corridor());
    flat.step(&[spawn(flat_symbols.template("Unit").unwrap(), 0, 1, 1)])
        .unwrap();
    with_surface
        .step(&[spawn(surface_symbols.template("Unit").unwrap(), 0, 1, 1)])
        .unwrap();
    let a = flat.entities().next().unwrap();
    let b = with_surface.entities().next().unwrap();
    flat.step(&[order(a, cell(3, 3))]).unwrap();
    with_surface.step(&[order(b, cell(3, 3))]).unwrap();
    for frame in 0..30 {
        assert_eq!(flat.position(a), with_surface.position(b), "frame {frame}");
        assert_eq!(
            flat.movement_status(a).unwrap().ready,
            with_surface.movement_status(b).unwrap().ready,
            "frame {frame}"
        );
        if flat.movement_status(a).unwrap().ready {
            assert_eq!(flat.position(a), Some(position(3, 3)));
            return;
        }
        flat.step(&[]).unwrap();
        with_surface.step(&[]).unwrap();
    }
    panic!("detour did not finish");
}
