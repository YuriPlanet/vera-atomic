// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Arc;

fn setup(strict: bool, blocked_side: bool, occupant: bool) -> (Sim, SlotHandle, DirectTravel) {
    setup_rules(strict, blocked_side, occupant, "")
}

fn setup_rules(
    strict: bool,
    blocked_side: bool,
    occupant: bool,
    rules: &str,
) -> (Sim, SlotHandle, DirectTravel) {
    setup_speed(strict, blocked_side, occupant, rules, "1")
}

fn setup_speed(
    strict: bool,
    blocked_side: bool,
    occupant: bool,
    rules: &str,
    speed: &str,
) -> (Sim, SlotHandle, DirectTravel) {
    setup_speed_config(strict, blocked_side, occupant, rules, speed, "")
}

fn setup_speed_config(
    strict: bool,
    blocked_side: bool,
    occupant: bool,
    rules: &str,
    speed: &str,
    locomotor_extra: &str,
) -> (Sim, SlotHandle, DirectTravel) {
    let corner = if strict { "Strict" } else { "Loose" };
    let ini = format!(
        "[Pathfinding]\nCornerMode={corner}\n{rules}\n\
         [Locomotor:Walk]\nMode=Ground\nSpeedPerTick={speed}\n{locomotor_extra}\n\
         [Entity:Walker]\nLocomotor=Walk\nSubCellSlots=5\n[Entity:Wall]\n[Entity:Gate]\nOccupiesCell=no\n"
    );
    let compiled = engine_schema::compile_ini("subcell-direct.ini", &ini).unwrap();
    let terrain = engine_map::TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let side = CellCoord { x: 4, y: 3 };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        let cell = CellCoord { x, y };
                        (
                            cell,
                            engine_map::TerrainCell {
                                blocked: blocked_side && cell == side,
                                ..terrain
                            },
                        )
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
    let from = CellCoord { x: 3, y: 3 };
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Walker").unwrap(),
        house: HouseId(0),
        position: Position::at_cell_center(from),
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    if occupant {
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Wall").unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(side),
        }])
        .unwrap();
    }
    let bits = |cell: i32, numerator: i64| {
        SimFixed::from_bits((i64::from(cell) << 32) + ((numerator * (1_i64 << 32)) / 100))
    };
    let travel = DirectTravel {
        entity,
        from,
        to: CellCoord { x: 4, y: 4 },
        current: Position {
            x: bits(3, 95),
            y: bits(3, 45),
        },
        target: Position {
            x: bits(4, 75),
            y: bits(4, 25),
        },
        speed: 1_i64 << 32,
        locomotor: sim.effective_ground_locomotor(entity).unwrap().unwrap(),
        surface: engine_map::SurfaceId(0),
    };
    (sim, entity, travel)
}

#[test]
fn loose_direct_respects_authored_passage_and_accounts_for_its_budget() {
    for (decision, allowed) in [("Block", false), ("Cost(1)", true)] {
        let rule = format!("PassageRules=Rule(Any,Gate,Self,Any,{decision})");
        let (mut sim, _, travel) = setup_rules(false, false, false, &rule);
        let gate = engine_schema::compile_ini(
            "gate-symbol.ini",
            "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n\
             [Entity:Walker]\nLocomotor=Walk\nSubCellSlots=5\n[Entity:Wall]\n[Entity:Gate]\nOccupiesCell=no\n",
        )
        .unwrap()
        .symbols
        .template("Gate")
        .unwrap();
        sim.step(&[Command::Spawn {
            template: gate,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        }])
        .unwrap();
        sim.movement.passage_budget = 100;
        let checks_before = sim.movement.work.passage_checks;
        let probe = loose_step(&sim, travel);
        let spent = probe.passage_work;
        assert!(
            spent > 0,
            "both accepted and rejected probes must report work"
        );
        let direct = charge_direct(&mut sim.movement, Some(probe));
        assert_eq!(direct.is_some(), allowed);
        assert_eq!(sim.movement.passage_budget, 100 - spent);
        assert_eq!(sim.movement.work.passage_checks, checks_before + spent);
        // Discarding an otherwise accepted step models attachment rejection.
        // Its temporary side reservation must not be staged.
        assert!(
            !sim.movement
                .reservations
                .occupied(&sim.movement.occupancy, CellCoord { x: 4, y: 3 })
        );
    }
}

#[test]
fn loose_direct_crosses_a_free_side_within_the_frame() {
    let (sim, _, travel) = setup(false, false, false);
    let current = travel.current;
    let target = travel.target;
    let side = CellCoord { x: 4, y: 3 };
    let probe = loose_step(&sim, travel);
    assert_eq!(probe.passage_work, 0);
    let direct = probe.step.expect("clear side permits direct motion");
    assert_eq!(
        direct.position,
        straight::step(current, target, 1_i64 << 32).0
    );
    assert_eq!(direct.position.cell_floor(), CellCoord { x: 4, y: 4 });
    assert_eq!(direct.transit.map(|node| node.cell), Some(side));
}

#[test]
fn strict_or_blocked_side_falls_back_to_the_portal() {
    for (strict, wall, occupant) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let (sim, _, travel) = setup(strict, wall, occupant);
        assert!(loose_step(&sim, travel).step.is_none());
    }
    let (sim, _, mut travel) = setup(false, false, false);
    travel.surface = engine_map::SurfaceId(1);
    assert!(loose_step(&sim, travel).step.is_none());
}

#[test]
fn slow_direct_motion_selects_a_side_lease() {
    let (sim, _, mut travel) = setup(false, false, false);
    travel.speed = 1_i64 << 30;
    assert_eq!(
        straight::step(travel.current, travel.target, travel.speed)
            .0
            .cell_floor(),
        CellCoord { x: 4, y: 3 }
    );
    let direct = loose_step(&sim, travel)
        .step
        .expect("clear side has a lease");
    assert_eq!(direct.side_lease.unwrap().cell, CellCoord { x: 4, y: 3 });
}

fn prepare_slow_travel(rules: &str) -> (Sim, SlotHandle, DirectTravel) {
    let (mut sim, mover, travel) = setup_speed(false, false, false, rules, "0.25");
    let walker = sim.entities.templates[mover.slot as usize];
    // Occupy the first two target slots so the selected target is (4.75, 4.25).
    for _ in 0..2 {
        sim.step(&[Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        }])
        .unwrap();
    }
    sim.entities.positions[mover.slot as usize] = travel.current;
    sim.install_movement_order(mover, vec![travel.to], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(mover.slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    unit.path = route::Route::Flat(VecDeque::from([travel.to]));
    unit.set_straight(false);
    sim.movement.set_facing(mover, 8192);
    (sim, mover, travel)
}

#[test]
fn slow_direct_holds_side_and_target_until_crossing() {
    let (mut sim, mover, travel) = prepare_slow_travel("");
    let expected = straight::step(travel.current, travel.target, 1_i64 << 30).0;
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities.positions[mover.slot as usize], expected);
    let side = expected.cell_floor();
    assert_eq!(side, CellCoord { x: 4, y: 3 });
    let leases = sim.movement.entity_leases(mover);
    assert_eq!(leases[0].unwrap().cell, side);
    assert_eq!(leases[1].unwrap().cell, travel.to);
    assert_eq!(
        sim.ground_subcell(sim.registry.id(mover).unwrap())
            .unwrap()
            .0,
        side
    );
    assert!(
        sim.movement
            .select_lease(
                side,
                GroundAccess {
                    house: HouseId(0),
                    slots: engine_schema::SubCellSlots::One
                },
                None,
                None,
            )
            .is_none()
    );
    for _ in 0..10 {
        sim.step(&[]).unwrap();
        if sim.entities.positions[mover.slot as usize] == travel.target {
            break;
        }
    }
    assert_eq!(sim.entities.positions[mover.slot as usize], travel.target);
    assert_eq!(
        sim.movement.entity_leases(mover)[0].unwrap().cell,
        travel.to
    );
    assert!(sim.movement.entity_leases(mover)[1].is_none());
    assert!(!sim.movement.cell_occupied(side));
}

#[test]
fn ini_walker_moves_through_the_side_with_public_move_command() {
    let (mut sim, mover, travel) = setup_speed(false, false, false, "", "0.25");
    let walker = sim.entities.templates[mover.slot as usize];
    for _ in 0..2 {
        sim.step(&[Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        }])
        .unwrap();
    }
    let entity = sim.registry.id(mover).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: travel.to,
        append: false,
    }])
    .unwrap();
    let side = CellCoord { x: 4, y: 3 };
    let mut saw_side = false;
    for _ in 0..80 {
        let current = sim.entities.positions[mover.slot as usize].cell_floor();
        if current == side {
            saw_side = true;
            assert_eq!(sim.movement.entity_leases(mover)[0].unwrap().cell, side);
        }
        if current == travel.to && sim.movement.entity_leases(mover)[1].is_none() {
            assert!(saw_side, "walker must cross the actual side cell");
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("walker did not arrive");
}

#[test]
fn low_turn_rate_keeps_the_direct_heading_across_the_side() {
    let (mut sim, mover, travel) = setup_speed_config(
        false,
        false,
        false,
        "",
        "0.25",
        "TurnSpeed=0.00390625\nMoveWhileTurningAngle=0",
    );
    let walker = sim.entities.templates[mover.slot as usize];
    for _ in 0..2 {
        sim.step(&[Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        }])
        .unwrap();
    }
    let entity = sim.registry.id(mover).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: travel.to,
        append: false,
    }])
    .unwrap();
    let mut started = false;
    let mut saw_side = false;
    let mut heading = None;
    for _ in 0..160 {
        let before = sim.entities.positions[mover.slot as usize];
        if before == travel.target {
            break;
        }
        sim.step(&[]).unwrap();
        let after = sim.entities.positions[mover.slot as usize];
        if started {
            assert_ne!(after, before, "the straight segment must not stop to turn");
        }
        if after != before {
            started = true;
            let facing = sim.facing(entity).unwrap();
            if let Some(previous) = heading {
                let difference = facing.wrapping_sub(previous) as i16 as i32;
                assert!(
                    difference.unsigned_abs() < 1024,
                    "unexpected heading change"
                );
            }
            heading = Some(facing);
        }
        saw_side |= after.cell_floor() == CellCoord { x: 4, y: 3 };
    }
    assert!(saw_side);
    assert_eq!(sim.entities.positions[mover.slot as usize], travel.target);
}

#[test]
fn stop_in_side_cell_finishes_the_reserved_step() {
    let (mut sim, mover, travel) = prepare_slow_travel("");
    sim.step(&[]).unwrap();
    let side = sim.entities.positions[mover.slot as usize].cell_floor();
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![sim.registry.id(mover).unwrap()],
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    let leases = sim.movement.entity_leases(mover);
    assert_eq!(leases[0].unwrap().cell, travel.to);
    assert!(leases[1].is_none());
    assert!(!sim.movement.cell_occupied(side));
    assert_eq!(sim.entities.positions[mover.slot as usize], travel.target);
}

#[test]
fn replacement_order_keeps_a_lease_under_the_unit_during_replan() {
    let (mut sim, mover, _) = prepare_slow_travel("");
    sim.step(&[]).unwrap();
    let entity = sim.registry.id(mover).unwrap();
    let goal = CellCoord { x: 2, y: 3 };
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: goal,
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        let actual = sim.entities.positions[mover.slot as usize].cell_floor();
        let leases = sim.movement.entity_leases(mover);
        assert!(
            leases
                .into_iter()
                .flatten()
                .any(|lease| lease.cell == actual)
        );
        if actual == goal {
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("replacement move did not reach its goal");
}

#[test]
fn invalidated_target_releases_its_lease_without_leaving_the_side() {
    let (mut sim, mover, travel) =
        prepare_slow_travel("PassageRules=Rule(Any,Gate,Self,Any,Block)");
    sim.step(&[]).unwrap();
    let position = sim.entities.positions[mover.slot as usize];
    let side = position.cell_floor();
    let gate = engine_schema::compile_ini(
        "gate-symbol.ini",
        "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n\
         [Entity:Walker]\nLocomotor=Walk\nSubCellSlots=5\n[Entity:Wall]\n[Entity:Gate]\nOccupiesCell=no\n",
    )
    .unwrap()
    .symbols
    .template("Gate")
    .unwrap();
    sim.step(&[Command::Spawn {
        template: gate,
        house: HouseId(0),
        position: Position::at_cell_center(travel.to),
    }])
    .unwrap();
    assert_eq!(sim.entities.positions[mover.slot as usize], position);
    let leases = sim.movement.entity_leases(mover);
    assert_eq!(leases[0].unwrap().cell, side);
    assert!(leases[1].is_none());
}

#[test]
fn direct_probe_respects_earlier_planner_reservations() {
    let (mut sim, _, mut travel) = setup(false, false, false);
    travel.speed = 1_i64 << 30;
    let side = engine_map::SurfaceNode {
        surface: travel.surface,
        cell: CellCoord { x: 4, y: 3 },
    };
    sim.movement
        .reservations
        .set_node(&sim.movement.occupancy, side, true);
    assert!(loose_step(&sim, travel).step.is_none());
}

#[test]
fn residual_step_can_end_in_a_real_side_lease() {
    let (mut sim, mover, travel) = setup(false, false, false);
    let walker = sim.entities.templates[mover.slot as usize];
    for cell in [travel.from, travel.to, travel.to, travel.to, travel.to] {
        sim.step(&[Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(cell),
        }])
        .unwrap();
    }
    let old = sim.movement.entity_leases(mover)[0].unwrap();
    let source = CellLease {
        slot: SubSlot::Shared(2),
        ..old
    };
    let access = sim.ground_access(mover);
    assert!(sim.movement.occupancy.release_lease(mover, old));
    assert!(sim.movement.occupancy.occupy_lease(mover, access, source));
    sim.movement.anchors[mover.slot as usize]
        .as_mut()
        .unwrap()
        .placement = Some(source);
    sim.entities.positions[mover.slot as usize] = Position {
        x: SimFixed::from_bits((3_i64 << 32) + ((1_i64 << 32) * 40 / 100)),
        y: SimFixed::from_bits((3_i64 << 32) + (1_i64 << 30)),
    };
    sim.install_movement_order(mover, vec![travel.to], false, OrderKind::Move);
    let unit = sim.movement.units.get_mut(mover.slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    unit.path = route::Route::Flat(VecDeque::from([travel.from, travel.to]));
    unit.set_straight(false);
    sim.movement.set_facing(mover, 0);
    sim.step(&[]).unwrap();
    let side = CellCoord { x: 4, y: 3 };
    assert_eq!(
        sim.entities.positions[mover.slot as usize].cell_floor(),
        side
    );
    let leases = sim.movement.entity_leases(mover);
    assert_eq!(leases[0].unwrap().cell, side);
    assert_eq!(leases[1].unwrap().cell, travel.to);
}

#[test]
fn occupant_in_the_other_side_does_not_block_the_traced_side() {
    let (sim, _, mut travel) = setup(false, false, true);
    std::mem::swap(&mut travel.current.x, &mut travel.current.y);
    std::mem::swap(&mut travel.target.x, &mut travel.target.y);
    travel.speed = 1_i64 << 30;
    let direct = loose_step(&sim, travel)
        .step
        .expect("the traced side is empty");
    assert_eq!(direct.side_lease.unwrap().cell, CellCoord { x: 3, y: 4 });
}

#[test]
fn loose_travel_stages_the_crossed_side_until_the_frame_finishes() {
    let (mut sim, mover, travel) = setup(false, false, false);
    let walker = sim.entities.templates[mover.slot as usize];
    let side = CellCoord { x: 4, y: 3 };
    let from_other = CellCoord { x: 5, y: 3 };
    sim.step(&[
        Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        },
        Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(travel.to),
        },
        Command::Spawn {
            template: walker,
            house: HouseId(0),
            position: Position::at_cell_center(from_other),
        },
    ])
    .unwrap();
    let intruder = sim.registry.get(sim.entities().last().unwrap()).unwrap();
    sim.entities.positions[mover.slot as usize] = travel.current;
    for (entity, target, facing) in [(mover, travel.to, 8192), (intruder, side, 32768)] {
        sim.install_movement_order(entity, vec![target], false, OrderKind::Move);
        let unit = sim.movement.units.get_mut(entity.slot).unwrap();
        if let Some(request) = unit.request.take() {
            sim.movement.requests.remove(&request);
        }
        unit.path = route::Route::Flat(VecDeque::from([target]));
        unit.set_straight(false);
        sim.movement.set_facing(entity, facing);
    }
    let expected = straight::step(travel.current, travel.target, 1_i64 << 32).0;
    let intruder_start = sim.entities.positions[intruder.slot as usize];
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities.positions[mover.slot as usize], expected);
    assert_eq!(
        sim.entities.positions[intruder.slot as usize],
        intruder_start
    );
    let state = sim.movement.units.get(mover.slot).unwrap();
    assert_eq!(
        sim.movement.anchors[mover.slot as usize]
            .as_ref()
            .unwrap()
            .placement
            .unwrap()
            .cell,
        travel.to
    );
    assert!(state.reserved().is_none());
}

#[test]
fn deck_corner_ignores_ground_blockers_but_respects_the_deck_lease() {
    let (mut sim, _, mut travel) = setup_rules(
        false,
        false,
        true,
        "[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=3,3\nTo=4,4\nHeight=2\nLandType=Clear",
    );
    travel.surface = engine_map::SurfaceId(7);
    let template = sim.template_slot(travel.entity).unwrap();
    sim.step(&[Command::SpawnOnSurface {
        template,
        house: HouseId(0),
        surface_id: 7,
        position: Position::at_cell_center(travel.from),
    }])
    .unwrap();
    travel.entity = sim.registry.get(sim.entities().last().unwrap()).unwrap();
    assert!(loose_step(&sim, travel).step.is_some());
    sim.step(&[Command::SpawnOnSurface {
        template,
        house: HouseId(0),
        surface_id: 7,
        position: Position::at_cell_center(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    assert!(loose_step(&sim, travel).step.is_none());
    let other = sim.registry.get(sim.entities().last().unwrap()).unwrap();
    sim.install_movement_order(
        other,
        vec![CellCoord { x: 5, y: 3 }],
        false,
        OrderKind::Move,
    );
    assert!(loose_step(&sim, travel).step.is_some());
}
