// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..20)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn has(sim: &Sim, symbols: &Symbols, entity: EntityId, tag: &str) -> bool {
    sim.has_tag(ScopeTarget::Entity(entity), symbols.tag(tag).unwrap())
}

fn visible(sim: &Sim, house: u32, entity: EntityId) -> bool {
    sim.visible_to(HouseId(house), entity, &mut 65_536).unwrap()
}

#[test]
fn authored_transitions_detection_and_cleanup_are_observer_relative() {
    let compiled = compile_ini(
        "observer-visibility.ini",
        include_str!("../fixtures/observer-visibility.ini"),
    )
    .unwrap();
    let houses: Vec<_> = [0, 1, 2, 1]
        .into_iter()
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    assert!(Sim::try_new(compiled.rules.clone(), 4).is_err());
    let mut a = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), map()).unwrap();
    let mut b = Sim::try_new_on_map(compiled.rules.clone(), houses, map()).unwrap();
    let symbols = &compiled.symbols;
    macro_rules! step {
        ($commands:expr) => {{
            let commands = $commands;
            a.step(&commands).unwrap();
            b.step(&commands).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
        }};
    }
    step!(vec![spawn(symbols, "Stealth", 0, 2)]);
    let stealth = a.entities().next().unwrap();
    assert!(has(&a, symbols, stealth, "Cloaking"));
    assert!(visible(&a, 1, stealth));
    for _ in 0..4 {
        step!(vec![]);
    }
    assert!(has(&a, symbols, stealth, "Cloaked"));
    assert!(!visible(&a, 1, stealth));
    assert!(visible(&a, 0, stealth));

    step!(vec![spawn(symbols, "Sensor", 1, 8)]);
    let sensor = a
        .entities()
        .find(|&e| a.template(e) == symbols.template("Sensor"))
        .unwrap();
    assert!(visible(&a, 1, stealth));
    assert!(visible(&a, 3, stealth));
    assert!(!visible(&a, 2, stealth));
    step!(vec![Command::SetAlliance {
        house: HouseId(1),
        alliance: 2
    }]);
    assert!(!visible(&a, 3, stealth));
    assert!(visible(&a, 2, stealth));
    step!(vec![Command::Despawn { entity: sensor }]);
    assert!(!visible(&a, 2, stealth));

    step!(vec![spawn(symbols, "Victim", 1, 3)]);
    assert!(has(&a, symbols, stealth, "Decloaking"));
    assert!(visible(&a, 2, stealth));
    for _ in 0..2 {
        step!(vec![]);
    }
    assert!(has(&a, symbols, stealth, "Visible"));
    for _ in 0..2 {
        step!(vec![]);
    }
    assert!(has(&a, symbols, stealth, "Cloaking"));
    for _ in 0..3 {
        step!(vec![]);
    }
    assert!(has(&a, symbols, stealth, "Cloaked"));
    assert!(!visible(&a, 2, stealth));
}

#[test]
fn automatic_targeting_uses_the_same_observer_visibility() {
    let compiled = compile_ini(
        "observer-visibility.ini",
        include_str!("../fixtures/observer-visibility.ini"),
    )
    .unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
    let symbols = &compiled.symbols;
    sim.step(&[spawn(symbols, "Stealth", 0, 2)]).unwrap();
    let stealth = sim.entities().next().unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[spawn(symbols, "Hunter", 1, 8)]).unwrap();
    assert_eq!(sim.health(stealth), Some((100, 100)));
    sim.step(&[spawn(symbols, "Sensor", 1, 7)]).unwrap();
    assert_eq!(sim.health(stealth), Some((90, 100)));
    let sensor = sim
        .entities()
        .find(|&e| sim.template(e) == symbols.template("Sensor"))
        .unwrap();
    sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
    for _ in 0..15 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(stealth), Some((90, 100)));
}
