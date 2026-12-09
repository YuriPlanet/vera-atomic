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
    let corner = if strict { "Strict" } else { "Loose" };
    let ini = format!(
        "[Pathfinding]\nCornerMode={corner}\n{rules}\n\
         [Locomotor:Walk]\nMode=Ground\nSpeed=64\nSubCellSlots=5\n\
         [Entity:Walker]\nLocomotor=Walk\n[Entity:Wall]\n[Entity:Gate]\nOccupiesCell=no\n"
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
            "[Locomotor:Walk]\nMode=Ground\nSpeed=64\nSubCellSlots=5\n\
             [Entity:Walker]\nLocomotor=Walk\n[Entity:Wall]\n[Entity:Gate]\nOccupiesCell=no\n",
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
}

#[test]
fn direct_motion_never_ends_in_an_unleased_side_cell() {
    let (sim, _, mut travel) = setup(false, false, false);
    travel.speed = 1_i64 << 30;
    assert_eq!(
        straight::step(travel.current, travel.target, travel.speed)
            .0
            .cell_floor(),
        CellCoord { x: 4, y: 3 }
    );
    assert!(loose_step(&sim, travel).step.is_none());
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
