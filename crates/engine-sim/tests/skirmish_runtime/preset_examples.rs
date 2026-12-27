// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn setup() -> (Sim, Symbols) {
    let compiled = compile_ini(
        "basic-presets.ini",
        include_str!("../fixtures/basic-presets.ini"),
    )
    .unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let cells = (0..3)
        .flat_map(|y| (0..8).map(move |x| (cell(x, y), terrain)))
        .collect();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(
            compiled.rules,
            houses,
            Arc::new(StaticMap::from_cells(cells).unwrap()),
        )
        .unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }
}

#[test]
fn crush_preset_uses_enemy_passage_and_preserves_allied_occupants() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0, 0),
        spawn(&symbols, "Infantry", 1, 1, 0),
        spawn(&symbols, "Infantry", 0, 2, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(1, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(ids[1]));
    assert!(sim.is_alive(ids[2]));
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(1, 0));
    let contacts = symbols.counter("CrushContacts").unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), contacts),
        Some(1)
    );
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(2, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(ids[2]));
    assert_eq!(sim.position(ids[2]).unwrap().cell_floor(), cell(2, 0));
    assert_ne!(sim.position(ids[0]).unwrap().cell_floor(), cell(2, 0));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), contacts),
        Some(1)
    );
}

#[test]
fn splash_preset_damages_around_the_chosen_empty_cell_with_falloff() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Emitter", 0, 0, 0),
        spawn(&symbols, "Infantry", 1, 4, 1),
        spawn(&symbols, "Infantry", 1, 5, 1),
        spawn(&symbols, "Infantry", 1, 6, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: symbols.ability("Pulse").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Cell(cell(3, 1)),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((70, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(sim.health(ids[3]), Some((100, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("PulseCount").unwrap()
        ),
        Some(1)
    );
}

#[test]
fn primary_precedes_secondary_and_falls_back_when_out_of_range() {
    for (target_x, expected_hp) in [(2, 89), (4, 77)] {
        let (mut sim, symbols) = setup();
        sim.step(&[
            spawn(&symbols, "Armed", 0, 1, 1),
            spawn(&symbols, "Target", 1, target_x, 1),
        ])
        .unwrap();
        let target = sim.entities().nth(1).unwrap();
        assert_eq!(sim.health(target), Some((expected_hp, 100)));
    }
}
