// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn request(s: &engine_schema::Symbols, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: s.ability(name).unwrap(),
    }
}
#[test]
fn skirmish_pack_repairs_have_a_switch_one_debit_per_pulse_and_stop_on_empty() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let money = s.counter("Money").unwrap();
    let house = ScopeTarget::House(PLAYER);
    let yard = spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 15, 10);
    assert_eq!(sim.is_blueprint_pending(plant), Some(false));
    let hostile = spawn_template(&mut sim, s, "HTNK", HouseId(1), 19, 10);
    for _ in 0..180 {
        sim.step(&[Command::Attack {
            house: HouseId(1),
            entities: vec![hostile],
            target: plant,
        }])
        .unwrap();
        if sim.health(plant).unwrap().0 < 725 {
            break;
        }
    }
    sim.step(&[Command::Despawn { entity: hostile }]).unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    let hp = sim.health(plant).unwrap().0;
    assert!(hp < 725);
    let balance = sim.counter(house, money).unwrap();
    sim.step(&[
        Command::AddCounter {
            target: house,
            counter: money,
            delta: 100 - balance,
        },
        request(s, plant, "RepairBuilding"),
    ])
    .unwrap();
    for _ in 0..15 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(house, money), Some(99));
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    assert_eq!(
        sim.counter(house, s.counter("PowerSupply").unwrap()),
        Some((hp + 8) * 200 / 750)
    );
    sim.step(&[request(s, plant, "RepairBuilding")]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    sim.step(&[
        Command::AddCounter {
            target: house,
            counter: money,
            delta: -99,
        },
        request(s, plant, "RepairBuilding"),
    ])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(plant).unwrap().0, hp + 8);
    assert!(!sim.has_tag(ScopeTarget::Entity(plant), s.tag("Repairing").unwrap()));
    assert!(sim.is_alive(yard));
}
