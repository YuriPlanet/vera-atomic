// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{IniLayer, RuleKind, Scope, StatusId, UiButtonId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim, UiButtonContext,
};

#[test]
fn classic_research_queue_and_timed_grant_use_authored_rules() {
    let c = compile_layers(&[
        IniLayer {
            name: "base.ini",
            text: include_str!("../fixtures/classic-rules/base.ini"),
        },
        IniLayer {
            name: "extra.ini",
            text: include_str!("../fixtures/classic-rules/extra.ini"),
        },
        IniLayer {
            name: "extended.ini",
            text: include_str!("../fixtures/classic-rules/extended.ini"),
        },
    ])
    .unwrap();
    let template = c.symbols.template("TechCenter").unwrap();
    let place = c.symbols.ability("PlaceTechCenter").unwrap();
    let research = c.symbols.ability("ResearchGrant").unwrap();
    let claim = c.symbols.ability("ClaimGrant").unwrap();
    let grants = c.symbols.counter("ResearchGrants").unwrap();
    let power = c.symbols.counter("PowerSupply").unwrap();
    let manager = c.rules.abilities[research.0 as usize]
        .queue_manager
        .unwrap();
    assert_eq!(
        c.rules.queue_managers[manager.0 as usize].scope,
        Scope::House
    );
    let find = |kind, name: &str| {
        c.symbols
            .iter()
            .find(|s| s.kind == kind && s.name == name)
            .unwrap()
            .id
    };
    let status = StatusId(find(RuleKind::Status, "GrantWindow"));
    let button = UiButtonId(find(RuleKind::UiButton, "ClaimGrantButton"));
    let map = Arc::new(
        StaticMap::from_cells(
            (0..28)
                .flat_map(|y| {
                    (0..48).map(move |x| {
                        (
                            CellCoord { x, y },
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
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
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
        map,
    )
    .unwrap();
    let position = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((1_i64 << 32) + (1 << 31)),
    };
    sim.step(
        &[(0, 1), (0, 10), (1, 20)].map(|(house, x)| Command::Spawn {
            template,
            house: HouseId(house),
            position: position(x),
        }),
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for (index, &caster) in ids.iter().enumerate() {
        let house = HouseId(if index == 2 { 1 } else { 0 });
        sim.step(&[Command::RequestAbility {
            house,
            caster: caster.into(),
            ability: place,
        }])
        .unwrap();
        let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: AbilityTarget::Cell(CellCoord {
                x: [1, 10, 20][index],
                y: 4,
            }),
        }])
        .unwrap();
    }
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: power,
        delta: 100,
    }])
    .unwrap();
    let visible = |sim: &Sim, caster| {
        sim.observe_ui_button(
            HouseId(0),
            UiButtonContext::Entity(caster),
            button,
            &mut 256,
        )
        .unwrap()
        .visible
    };
    assert!(!visible(&sim, ids[0]));
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: claim,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), grants), Some(0));
    sim.step(&[
        Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: research,
        },
        Command::RequestAbility {
            house: HouseId(0),
            caster: ids[1].into(),
            ability: research,
        },
    ])
    .unwrap();
    assert_eq!(sim.house_production_queue(HouseId(0), manager).len(), 2);
    assert!(sim.house_production_queue(HouseId(1), manager).is_empty());
    for _ in 0..48 {
        sim.step(&[]).unwrap();
    }
    assert!(visible(&sim, ids[0]));
    assert!(!visible(&sim, ids[1]));
    let (remaining, total) = sim.observe_status_remaining(ids[0], status).unwrap();
    assert!(remaining > 0 && remaining <= total);
    assert_eq!(total, 150);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: claim,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), grants), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), grants), Some(0));
    assert!(!visible(&sim, ids[0]));
    for _ in 0..200 {
        sim.step(&[]).unwrap();
    }
    assert!(!visible(&sim, ids[1]));
    assert_eq!(sim.observe_status_remaining(ids[1], status), None);
}

#[test]
fn classic_superweapon_admission_uses_each_houses_power() {
    let c = compile_layers(&[
        IniLayer {
            name: "base.ini",
            text: include_str!("../fixtures/classic-rules/base.ini"),
        },
        IniLayer {
            name: "extra.ini",
            text: include_str!("../fixtures/classic-rules/extra.ini"),
        },
        IniLayer {
            name: "extended.ini",
            text: include_str!("../fixtures/classic-rules/extended.ini"),
        },
    ])
    .unwrap();
    let template = c.symbols.template("TechCenter").unwrap();
    let launch = c.symbols.ability("LaunchSuperweapon").unwrap();
    let place = c.symbols.ability("PlaceTechCenter").unwrap();
    let supply = c.symbols.counter("PowerSupply").unwrap();
    let button = UiButtonId(
        c.symbols
            .iter()
            .find(|s| s.kind == RuleKind::UiButton && s.name == "LaunchSuperweaponButton")
            .unwrap()
            .id,
    );
    let map = Arc::new(
        StaticMap::from_cells(
            (0..28)
                .flat_map(|y| {
                    (0..48).map(move |x| {
                        (
                            CellCoord { x, y },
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
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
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
        map,
    )
    .unwrap();
    sim.step(&[(0, 1_i64), (1, 6)].map(|(house, x)| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits((1_i64 << 32) + (1 << 31)),
        },
    }))
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for (index, &caster) in ids.iter().enumerate() {
        let house = HouseId(index as u32);
        sim.step(&[Command::RequestAbility {
            house,
            caster: caster.into(),
            ability: place,
        }])
        .unwrap();
        let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: AbilityTarget::Cell(CellCoord {
                x: [1, 6][index],
                y: 4,
            }),
        }])
        .unwrap();
    }
    let low = sim
        .observe_ui_button(
            HouseId(0),
            UiButtonContext::Entity(ids[0]),
            button,
            &mut 256,
        )
        .unwrap();
    assert!(low.visible && !low.enabled);
    let request = |house, caster: engine_sim::EntityId| Command::RequestAbility {
        house: HouseId(house),
        caster: caster.into(),
        ability: launch,
    };
    sim.step(&[request(0, ids[0]), request(1, ids[1])]).unwrap();
    assert!(
        ids.iter()
            .all(|&id| sim.cast_sessions(id).into_iter().next().is_none())
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: 25,
    }])
    .unwrap();
    let powered = sim
        .observe_ui_button(
            HouseId(0),
            UiButtonContext::Entity(ids[0]),
            button,
            &mut 256,
        )
        .unwrap();
    assert!(powered.visible && powered.enabled);
    sim.step(&[request(0, ids[0]), request(1, ids[1])]).unwrap();
    assert!(sim.cast_sessions(ids[0]).into_iter().next().is_some());
    assert!(sim.cast_sessions(ids[1]).into_iter().next().is_none());
}
