// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, map, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::{IniLayer, RuleSources, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Sim};
use std::sync::Arc;

// Exercise the actual authored Motion_Track profile through the public INI compiler.
fn setup(zero_deceleration: bool) -> (Sim, EntityId, engine_schema::LocomotorDef) {
    setup_profile(zero_deceleration, map(), (0, 1))
}

fn setup_profile(
    zero_deceleration: bool,
    terrain: Arc<StaticMap>,
    start: (i32, i32),
) -> (Sim, EntityId, engine_schema::LocomotorDef) {
    let overlay = if zero_deceleration {
        "[Pathfinding]\nPathSmoothing=Octile\n[Locomotor:Motion_Track]\nBrakeFraction=0\n"
    } else {
        "[Pathfinding]\nPathSmoothing=Octile\n"
    };
    setup_with_overlay(overlay, terrain, start)
}

fn setup_with_overlay(
    overlay: &str,
    terrain: Arc<StaticMap>,
    start: (i32, i32),
) -> (Sim, EntityId, engine_schema::LocomotorDef) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.extend([
        IniLayer {
            name: "drive-feel-profile.ini",
            // Preserve the original 0.06-cell/frame physical profile under
            // the /64 speed scale independently of the product tank presets.
            text: "[Locomotor:Motion_Track]\nSpeedPerTick=0.06\nCornerArc=CellArc\nCornerArcRadius=0.38\nTurnSpeed=0.02734375\nMoveWhileTurningAngle=0\nCornerSpeedFactor=0.95\nAccelFraction=0.15\nBrakeFraction=0.035\nSlowdownDistance=1.75\n[Entity:HTNK]\nLocomotor=Motion_Track\n",
        },
        IniLayer {
            name: "drive-feel-overlay.ini",
            text: overlay,
        },
    ]);
    let compiled = compile_layers(&layers).unwrap();
    let template = compiled.symbols.template("HTNK").unwrap();
    let locomotor_id = compiled.rules.entities[template.0 as usize]
        .locomotor
        .unwrap();
    let locomotor = compiled.rules.locomotors[locomotor_id.0 as usize].clone();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        terrain,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(start.0, start.1),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    (sim, unit, locomotor)
}

#[test]
fn positive_deceleration_clamps_at_floor_until_arrival() {
    let (mut sim, unit, locomotor) = setup_with_overlay(
        "[Locomotor:Motion_Track]\nBrakeFraction=0.04\n",
        map(),
        (0, 1),
    );
    assert!(locomotor.brake_fraction > 0);
    order(&mut sim, unit, 6, 1);
    let floor = (1_i64 << 32) * 3 / 10;
    let mut saw_cruise = false;
    let mut saw_clamp = false;
    for _ in 0..500 {
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        let before = sim
            .debug_movement(unit)
            .unwrap()
            .ground_speed_fraction
            .unwrap();
        saw_cruise |= before == 1_i64 << 32;
        sim.step(&[]).unwrap();
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        let after = sim
            .debug_movement(unit)
            .unwrap()
            .ground_speed_fraction
            .unwrap();
        if saw_cruise && before > floor && before.saturating_sub(locomotor.brake_fraction) < floor {
            assert_eq!(after, floor);
            saw_clamp = true;
        }
        if saw_clamp {
            assert_eq!(after, floor);
        }
    }
    assert!(saw_cruise && saw_clamp);
    assert_eq!(sim.position(unit), Some(position(6, 1)));
}

fn order(sim: &mut Sim, unit: EntityId, x: i32, y: i32) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(x, y),
        append: false,
    }])
    .unwrap();
}

#[test]
fn authored_cell_arc_records_32_facing_bin_dwell() {
    let (mut sim, unit, _) = setup(false);
    order(&mut sim, unit, 6, 3);
    let mut bins = Vec::new();
    let mut endpoints = None;
    let mut crossed_reserved = None;
    let mut handed_off = false;
    for _ in 0..300 {
        let debug = sim.debug_movement(unit).unwrap();
        let cell = sim.position(unit).unwrap().cell_floor();
        if let Some(reserved) = debug.reserved
            && debug
                .occupied
                .is_some_and(|lease| lease.cell != reserved.cell)
        {
            crossed_reserved = Some(reserved.cell);
        }
        if let Some(arc) = debug.arc {
            assert_eq!(crossed_reserved, Some(arc.control.cell_floor()));
            handed_off |= crossed_reserved == Some(cell)
                && debug.occupied.is_some_and(|lease| lease.cell == cell)
                && debug.reserved.is_none();
            endpoints.get_or_insert((arc.start, arc.end));
            assert_eq!(endpoints, Some((arc.start, arc.end)));
            // Renderer's 32 directions use nearest direction, ties rounded up.
            let bin = ((u32::from(sim.facing(unit).unwrap()) + 1024) / 2048) % 32;
            bins.push(bin);
        }
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit), Some(position(6, 3)));
    assert!(crossed_reserved.is_some() && handed_off);
    let mut runs: Vec<(u32, usize)> = Vec::new();
    for bin in bins {
        if let Some((_, count)) = runs.last_mut().filter(|(last, _)| *last == bin) {
            *count += 1;
        } else {
            runs.push((bin, 1));
        }
    }
    // Only frames with an active arc are counted. Endpoint bins are truncated.
    assert_eq!(runs, [(4, 2), (3, 3), (2, 3), (1, 3), (0, 2)]);
    assert!(runs.iter().all(|(_, dwell)| *dwell <= 4));
}

#[test]
fn authored_braking_uses_configured_step_and_records_last_cell_tail() {
    for zero_deceleration in [false, true] {
        let (mut sim, unit, locomotor) = setup(zero_deceleration);
        order(&mut sim, unit, 6, 1);
        let goal = position(6, 1).x.to_bits();
        let full = 1_i64 << 32;
        let floor = full * 3 / 10;
        let mut last_cell_frames = 0;
        let mut floor_frames = 0;
        let mut at_quarter = 0;
        let mut saw_acceleration = false;
        let mut saw_braking = false;
        for _ in 0..500 {
            let before = sim.position(unit).unwrap().x.to_bits();
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            let previous = sim
                .debug_movement(unit)
                .unwrap()
                .ground_speed_fraction
                .unwrap();
            if goal - before <= full {
                last_cell_frames += 1;
                floor_frames += usize::from(previous == floor);
                at_quarter += usize::from(previous == full / 4);
            }
            sim.step(&[]).unwrap();
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            let actual = sim
                .debug_movement(unit)
                .unwrap()
                .ground_speed_fraction
                .unwrap();
            let expected = if goal - before < locomotor.slowdown_distance {
                saw_braking = true;
                if locomotor.brake_fraction == 0 {
                    floor
                } else {
                    previous.saturating_sub(locomotor.brake_fraction).max(floor)
                }
            } else if locomotor.accel_fraction == 0 {
                full
            } else {
                saw_acceleration = true;
                previous.saturating_add(locomotor.accel_fraction).min(full)
            };
            assert_eq!(actual, expected, "remaining={}", goal - before);
        }
        assert!(saw_acceleration && saw_braking);
        assert_eq!(sim.position(unit), Some(position(6, 1)));
        assert_eq!(at_quarter, 0);
        if !zero_deceleration {
            assert_eq!((last_cell_frames, floor_frames), (56, 54));
        }
    }
}

#[test]
fn cell_arc_dwell_is_bounded_for_rotated_and_mirrored_turns() {
    for swap in [false, true] {
        for sx in [-1, 1] {
            for sy in [-1, 1] {
                for diagonal_first in [false, true] {
                    let transform = |(x, y): (i32, i32)| {
                        if swap {
                            (sx * y, sy * x)
                        } else {
                            (sx * x, sy * y)
                        }
                    };
                    let card = transform((1, 0));
                    let diagonal = transform((1, 1));
                    let (incoming, outgoing) = if diagonal_first {
                        (diagonal, card)
                    } else {
                        (card, diagonal)
                    };
                    let start = (10, 10);
                    let turn = (start.0 + 4 * incoming.0, start.1 + 4 * incoming.1);
                    let goal = (turn.0 + 4 * outgoing.0, turn.1 + 4 * outgoing.1);
                    let mut open = std::collections::HashSet::new();
                    let mut p = start;
                    open.insert(p);
                    for direction in [incoming, outgoing] {
                        for _ in 0..4 {
                            let next = (p.0 + direction.0, p.1 + direction.1);
                            if direction.0 != 0 && direction.1 != 0 {
                                open.insert((p.0 + direction.0, p.1));
                                open.insert((p.0, p.1 + direction.1));
                            }
                            open.insert(next);
                            p = next;
                        }
                    }
                    let terrain = Arc::new(
                        StaticMap::from_cells(
                            (0..21)
                                .flat_map(|y| {
                                    (0..21).map({
                                        let open = &open;
                                        move |x| {
                                            (
                                                coord(x, y),
                                                TerrainCell {
                                                    ramp: 0,
                                                    land_type: 0,
                                                    height: 0,
                                                    edges: 15,
                                                    blocked: !open.contains(&(x, y)),
                                                },
                                            )
                                        }
                                    })
                                })
                                .collect(),
                        )
                        .unwrap(),
                    );
                    let (mut sim, unit, locomotor) = setup_profile(false, terrain, start);
                    order(&mut sim, unit, goal.0, goal.1);
                    let mut bins: Vec<(u32, usize)> = Vec::new();
                    let mut observed = false;
                    let mut previous_progress = None;
                    for _ in 0..500 {
                        let debug = sim.debug_movement(unit).unwrap();
                        let cell = sim.position(unit).unwrap().cell_floor();
                        assert!(
                            debug.occupied.is_some_and(|lease| lease.cell == cell)
                                || debug.reserved.is_some_and(|lease| lease.cell == cell)
                        );
                        if let Some(arc) = debug.arc {
                            let a = (
                                arc.control.x.to_bits() - arc.start.x.to_bits(),
                                arc.control.y.to_bits() - arc.start.y.to_bits(),
                            );
                            let b = (
                                arc.end.x.to_bits() - arc.control.x.to_bits(),
                                arc.end.y.to_bits() - arc.control.y.to_bits(),
                            );
                            if (a.0.signum(), a.1.signum())
                                == (i64::from(incoming.0), i64::from(incoming.1))
                                && (b.0.signum(), b.1.signum())
                                    == (i64::from(outgoing.0), i64::from(outgoing.1))
                            {
                                observed = true;
                                let diagonal_offset =
                                    ((i128::from(locomotor.corner_arc_radius) * 3_037_000_499_i128)
                                        >> 32) as i64;
                                let expected = |direction: (i32, i32)| {
                                    if direction.0 != 0 && direction.1 != 0 {
                                        diagonal_offset
                                    } else {
                                        locomotor.corner_arc_radius
                                    }
                                };
                                assert_eq!(a.0.abs().max(a.1.abs()), expected(incoming));
                                assert_eq!(b.0.abs().max(b.1.abs()), expected(outgoing));
                                if let Some(progress) = previous_progress {
                                    assert!(arc.progress > progress);
                                }
                                previous_progress = Some(arc.progress);
                                let bin =
                                    ((u32::from(sim.facing(unit).unwrap()) + 1024) / 2048) % 32;
                                if let Some((_, n)) = bins.last_mut().filter(|(old, _)| *old == bin)
                                {
                                    *n += 1;
                                } else {
                                    bins.push((bin, 1));
                                }
                            }
                        }
                        if sim.movement_status(unit).unwrap().ready {
                            break;
                        }
                        sim.step(&[]).unwrap();
                    }
                    assert!(
                        observed,
                        "swap={swap}, sx={sx}, sy={sy}, diagonal_first={diagonal_first}"
                    );
                    assert_eq!(sim.position(unit), Some(position(goal.0, goal.1)));
                    assert!(
                        bins.iter().all(|(_, n)| *n <= 4),
                        "swap={swap}, sx={sx}, sy={sy}, diagonal_first={diagonal_first}: {bins:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn starts_inside_braking_zone_ramp_then_stop_and_restart() {
    for (settings, first) in [
        ("AccelFraction=0.15\nBrakeFraction=0.035", 644_245_094),
        ("AccelFraction=0\nBrakeFraction=0.035", 1_288_490_188),
        ("AccelFraction=0.15\nBrakeFraction=0", 1_288_490_188),
    ] {
        let overlay = format!("[Locomotor:Motion_Track]\n{settings}\n");
        let (mut sim, unit, _) = setup_with_overlay(&overlay, map(), (0, 1));
        order(&mut sim, unit, 1, 1);
        assert_eq!(
            sim.debug_movement(unit).unwrap().ground_speed_fraction,
            Some(first)
        );
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.debug_movement(unit).unwrap().ground_speed_fraction,
            Some(1_288_490_188)
        );
        sim.step(&[Command::Stop {
            house: HouseId(0),
            entities: vec![unit],
        }])
        .unwrap();
        let stopped = sim.position(unit).unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
            assert_eq!(sim.position(unit), Some(stopped));
        }
        order(&mut sim, unit, 1, 1);
        assert_eq!(
            sim.debug_movement(unit).unwrap().ground_speed_fraction,
            Some(first)
        );
        for _ in 0..120 {
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(unit), Some(position(1, 1)));
    }
}

#[test]
fn smallest_radius_rounding_falls_back_to_a_safe_grid_turn() {
    let (mut sim, unit, locomotor) = setup_with_overlay(
        "[Pathfinding]\nPathSmoothing=Octile\n[Locomotor:Motion_Track]\nCornerArcRadius=0.0000000003\n",
        map(),
        (0, 1),
    );
    assert_eq!(locomotor.corner_arc_radius, 1);
    order(&mut sim, unit, 6, 3);
    for _ in 0..500 {
        let debug = sim.debug_movement(unit).unwrap();
        assert!(debug.arc.is_none());
        let cell = sim.position(unit).unwrap().cell_floor();
        assert!(
            debug.occupied.is_some_and(|lease| lease.cell == cell)
                || debug.reserved.is_some_and(|lease| lease.cell == cell)
        );
        if sim.movement_status(unit).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit), Some(position(6, 3)));
}

#[test]
fn configured_radius_applies_to_cardinal_and_diagonal_ninety_degree_turns() {
    for (incoming, outgoing) in [((1, 0), (0, 1)), ((1, 1), (-1, 1))] {
        let start = (5, 2);
        let turn = (start.0 + 3 * incoming.0, start.1 + 3 * incoming.1);
        let goal = (turn.0 + 3 * outgoing.0, turn.1 + 3 * outgoing.1);
        let mut open = std::collections::HashSet::new();
        let mut p = start;
        open.insert(p);
        for direction in [incoming, outgoing] {
            for _ in 0..3 {
                p = (p.0 + direction.0, p.1 + direction.1);
                open.insert(p);
            }
        }
        let terrain = Arc::new(
            StaticMap::from_cells(
                (0..14)
                    .flat_map(|y| {
                        (0..14).map({
                            let open = &open;
                            move |x| {
                                (
                                    coord(x, y),
                                    TerrainCell {
                                        ramp: 0,
                                        land_type: 0,
                                        height: 0,
                                        edges: 15,
                                        blocked: !open.contains(&(x, y)),
                                    },
                                )
                            }
                        })
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mode = if incoming.1 == 0 { "Strict" } else { "Loose" };
        let overlay = format!("[Pathfinding]\nPathSmoothing=Octile\nCornerMode={mode}\n");
        let (mut sim, unit, locomotor) = setup_with_overlay(&overlay, terrain, start);
        order(&mut sim, unit, goal.0, goal.1);
        let mut observed = false;
        for _ in 0..500 {
            let debug = sim.debug_movement(unit).unwrap();
            let cell = sim.position(unit).unwrap().cell_floor();
            assert!(
                debug.occupied.is_some_and(|lease| lease.cell == cell)
                    || debug.reserved.is_some_and(|lease| lease.cell == cell)
            );
            if let Some(arc) = debug.arc {
                observed = true;
                let a = (
                    arc.control.x.to_bits() - arc.start.x.to_bits(),
                    arc.control.y.to_bits() - arc.start.y.to_bits(),
                );
                let b = (
                    arc.end.x.to_bits() - arc.control.x.to_bits(),
                    arc.end.y.to_bits() - arc.control.y.to_bits(),
                );
                let expected = if incoming.0 != 0 && incoming.1 != 0 {
                    ((i128::from(locomotor.corner_arc_radius) * 3_037_000_499_i128) >> 32) as i64
                } else {
                    locomotor.corner_arc_radius
                };
                assert_eq!(
                    (a.0.abs().max(a.1.abs()), b.0.abs().max(b.1.abs())),
                    (expected, expected)
                );
                assert_eq!(
                    (a.0.signum(), a.1.signum()),
                    (i64::from(incoming.0), i64::from(incoming.1))
                );
                assert_eq!(
                    (b.0.signum(), b.1.signum()),
                    (i64::from(outgoing.0), i64::from(outgoing.1))
                );
            }
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(observed, "incoming={incoming:?}, outgoing={outgoing:?}");
        assert_eq!(sim.position(unit), Some(position(goal.0, goal.1)));
    }
}

#[test]
fn tiny_cardinal_radius_turns_complete_without_losing_the_lease() {
    let open = [(0, 1), (1, 1), (2, 1), (2, 2), (2, 3)];
    let terrain = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            coord(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                edges: 15,
                                blocked: !open.contains(&(x, y)),
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    for (radius, expected) in [
        ("0.0000000003", 1),
        ("0.0000000005", 2),
        ("0.000000001", 4),
        ("0.000000002", 8),
    ] {
        let overlay = format!(
            "[Pathfinding]\nCornerMode=Strict\nPathSmoothing=Octile\n[Locomotor:Motion_Track]\nCornerArcRadius={radius}\n"
        );
        let (mut sim, unit, locomotor) = setup_with_overlay(&overlay, Arc::clone(&terrain), (0, 1));
        assert_eq!(locomotor.corner_arc_radius, expected);
        order(&mut sim, unit, 2, 3);
        let mut saw_arc = false;
        for _ in 0..500 {
            let debug = sim.debug_movement(unit).unwrap();
            saw_arc |= debug.arc.is_some();
            let cell = sim.position(unit).unwrap().cell_floor();
            assert!(
                debug.occupied.is_some_and(|lease| lease.cell == cell)
                    || debug.reserved.is_some_and(|lease| lease.cell == cell)
            );
            if sim.movement_status(unit).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(saw_arc, "radius={radius}");
        assert_eq!(sim.position(unit), Some(position(2, 3)), "radius={radius}");
    }
}
