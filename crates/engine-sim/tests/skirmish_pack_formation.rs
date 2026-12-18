// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime regression compiled from the shipped Atomic skirmish rules.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{CornerArc, IniLayer, RuleSources, SubCellSlots, Symbols, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};

fn pack_sources() -> RuleSources {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    RuleSources::read(&path).unwrap()
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn setup() -> (Sim, Symbols) {
    setup_with_override("")
}

fn setup_with_override(overlay: &str) -> (Sim, Symbols) {
    let sources = pack_sources();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "test-override.ini",
        text: overlay,
    });
    let compiled = compile_layers(&layers).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..9)
                .flat_map(|y| (0..20).map(move |x| (cell(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    (sim, compiled.symbols)
}

#[test]
fn sample_speed_and_frame_cap_are_observable_on_clear_ground() {
    for (overlay, expected) in [
        ("", 3_i64 << 27),
        ("[Locomotor:RhinoTrack]\nSpeed=100\n", 1_i64 << 32),
    ] {
        let (mut sim, symbols) = setup_with_override(overlay);
        let unit = spawn(&mut sim, &symbols, "HTNK", cell(2, 3));
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![unit],
            target: cell(16, 3),
            append: false,
        }])
        .unwrap();
        let mut saw_expected = false;
        for _ in 0..400 {
            let before = sim.position(unit).unwrap();
            sim.step(&[]).unwrap();
            let after = sim.position(unit).unwrap();
            let dx = after.x.to_bits() - before.x.to_bits();
            assert!(
                (0..=(1_i64 << 32)).contains(&dx),
                "unexpected frame displacement: {dx}"
            );
            saw_expected |= dx == expected;
            if sim.movement_status(unit).unwrap().arrivals > 0 {
                break;
            }
        }
        assert!(saw_expected, "missing expected speed for {overlay:?}");
        assert!(sim.movement_status(unit).unwrap().arrivals > 0);
    }
}

fn spawn(sim: &mut Sim, symbols: &Symbols, name: &str, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
        },
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn sample_units_use_the_authored_track_and_foot_profiles() {
    let compiled = compile_layers(&pack_sources().layers().collect::<Vec<_>>()).unwrap();
    let locomotor = |name| {
        let entity = compiled.symbols.template(name).unwrap();
        let id = compiled.rules.entities[entity.0 as usize]
            .locomotor
            .unwrap();
        &compiled.rules.locomotors[id.0 as usize]
    };
    let heavy = locomotor("AMCV");
    let tank = locomotor("HTNK");
    assert_eq!(locomotor("GTNK").speed, Some(7_i64 << 26));
    assert_eq!(heavy.speed, Some(1_i64 << 28));
    assert_eq!(tank.speed, Some(3_i64 << 27));
    assert_eq!(tank.corner_arc, CornerArc::Cut(3_006_477_107));
    assert_eq!(tank.corner_arc_radius, heavy.corner_arc_radius);
    assert_eq!(tank.turn_rate, 1280);
    assert_eq!(heavy.turn_rate, 1280);
    assert_eq!(
        tank.move_while_turning_angle,
        heavy.move_while_turning_angle
    );
    assert_eq!(tank.corner_speed_factor, heavy.corner_speed_factor);
    assert_eq!(
        (tank.acceleration, tank.deceleration, tank.slowdown_distance),
        (0, 0, 0)
    );
    assert_eq!(
        (
            heavy.acceleration,
            heavy.deceleration,
            heavy.slowdown_distance
        ),
        (644_245_094, 150_323_855, 7_i64 << 30)
    );
    assert_eq!(
        compiled.rules.entities[compiled.symbols.template("GI").unwrap().0 as usize].sub_cell_slots,
        SubCellSlots::Three
    );
    let p = &compiled.rules.pathfinding;
    assert_eq!(
        (
            p.moving_ally_cost,
            p.jammed_ally_cost,
            p.route_around_ally_cost,
            p.idle_ally_cost,
            p.blocked_neighbor_penalty
        ),
        (0, 3, 999, 7, 0)
    );
}

#[test]
fn three_friendly_infantry_share_distinct_slots() {
    let (mut sim, symbols) = setup();
    let at = cell(3, 3);
    let units: Vec<_> = (0..3)
        .map(|_| spawn(&mut sim, &symbols, "GI", at))
        .collect();
    let mut slots: Vec<_> = units
        .iter()
        .map(|&id| {
            let (position, slot, _) = sim.ground_subcell(id).unwrap();
            assert_eq!(position, at);
            slot
        })
        .collect();
    slots.sort_unstable();
    assert_eq!(slots, [0, 1, 2]);
}

#[test]
fn mixed_formation_arrives_without_lateral_reversals() {
    let (mut sim, symbols) = setup();
    let units = [
        spawn(&mut sim, &symbols, "HTNK", cell(2, 3)),
        spawn(&mut sim, &symbols, "GI", cell(2, 5)),
    ];
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.to_vec(),
        target: cell(16, 4),
        append: false,
    }])
    .unwrap();
    let mut last_y = units.map(|id| sim.position(id).unwrap().cell_floor().y);
    let mut direction = [0_i8; 2];
    for frame in 0..1000 {
        for (i, &unit) in units.iter().enumerate() {
            let position = sim.position(unit).unwrap();
            let y = position.cell_floor().y;
            let sign = (y - last_y[i]).signum() as i8;
            if sign != 0 {
                assert!(
                    direction[i] == 0 || direction[i] == sign,
                    "unit {i} reversed lateral direction at frame {frame}"
                );
                direction[i] = sign;
            }
            last_y[i] = y;
        }
        if units
            .iter()
            .all(|&unit| sim.movement_status(unit).unwrap().arrivals > 0)
        {
            for unit in units {
                let destination = sim.position(unit).unwrap().cell_floor();
                assert!(
                    (14..=18).contains(&destination.x) && (2..=6).contains(&destination.y),
                    "formation member stopped away from target: {destination:?}"
                );
            }
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!("mixed formation failed to arrive");
}
