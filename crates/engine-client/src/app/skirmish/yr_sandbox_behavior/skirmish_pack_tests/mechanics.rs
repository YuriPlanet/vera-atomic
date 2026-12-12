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

#[test]
fn skirmish_pack_context_approach_claims_oil_and_cancels_invalid_targets() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for lost in [false, true] {
        let mut sim = flat_skirmish_sim(&compiled, 2);
        let e = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 4, 4);
        let o = spawn_template(&mut sim, s, "CAOILD", HouseId(1), 8, 4);
        assert_eq!(sim.context_cast(PLAYER, e, o), s.ability("CaptureBuilding"));
        sim.step(&[request(s, e, "CaptureBuilding")]).unwrap();
        let cast = sim.cast_sessions(e)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: e,
            cast,
            target: AbilityTarget::Entity(o),
        }])
        .unwrap();
        assert_eq!(sim.owner(o), Some(HouseId(1)));
        if lost {
            sim.step(&[Command::Despawn { entity: o }]).unwrap();
        }
        for _ in 0..160 {
            sim.step(&[]).unwrap();
        }
        if lost {
            assert!(sim.is_alive(e));
            assert!(sim.cast_sessions(e).is_empty());
        } else {
            assert_eq!(sim.owner(o), Some(PLAYER));
            assert!(!sim.is_alive(e));
        }
    }
}

#[test]
fn skirmish_pack_deployed_infantry_keep_value_and_skip_ranks() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    let mut sim = flat_skirmish_sim(&c, 2);
    let mut soldier = spawn_template(&mut sim, s, "GI", PLAYER, 4, 4);
    let xp = s.counter("CombatXP").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(soldier),
        counter: xp,
        delta: 1200,
    }])
    .unwrap();
    for (ability, template) in [("GIDeploy", "GI_Deployed"), ("GIUndeploy", "GI")] {
        sim.step(&[request(s, soldier, ability)]).unwrap();
        soldier = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(template))
            .unwrap();
        let subject = ScopeTarget::Entity(soldier);
        assert_eq!(sim.counter(subject, xp), Some(1200));
        assert!(sim.has_tag(subject, s.tag("Elite").unwrap()));
        assert!(!sim.has_tag(subject, s.tag("Veteran").unwrap()));
    }
}
