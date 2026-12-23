// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn manual_first_target_respects_search_radius_and_range_modifier_before_payment() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared\nEvents=Buff\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[Event:Buff]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,Range,2)\n\
[SearchArea:Aim]\nRadius=2\n\
[Ability:Shared]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";
    for (target_x, expected_hp, expected_wallet) in [(3, 90, 90), (5, 100, 100)] {
        let (mut sim, symbols) = setup_sample(ini);
        let ability = symbols.ability("Shared").unwrap();
        sim.step(&[
            spawn_at(&symbols, "Caster", 0, 0),
            spawn_at(&symbols, "Enemy", 1, target_x),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0])[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: ids[0].into(),
            cast,
            target: AbilityTarget::Entity(ids[1]),
        }])
        .unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((expected_hp, 100)),
            "target_x={target_x}"
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("Wallet").unwrap()
            ),
            Some(expected_wallet),
            "target_x={target_x}"
        );
    }
}

#[test]
fn manual_multistep_search_ability_checks_first_cell_then_selects_entity() {
    let ini = "\
[Tag:Ready]\n[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=3\n\
[Ability:Shared]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=20\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=CellPick,EntityPick\n\
[CastStep:CellPick]\nInput=Cell\nEffects=Eff_SetTag(Self,Ready,true)\n\
[CastStep:EntityPick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";
    for (cell_x, valid) in [(2, true), (5, false)] {
        let (mut sim, symbols) = setup_sample(ini);
        let ability = symbols.ability("Shared").unwrap();
        let ready = symbols.tag("Ready").unwrap();
        let wallet = symbols.counter("Wallet").unwrap();
        sim.step(&[
            spawn_at(&symbols, "Caster", 0, 0),
            spawn_at(&symbols, "Enemy", 1, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0])[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(ids[0]),
            cast,
            target: AbilityTarget::Cell(CellCoord { x: cell_x, y: 0 }),
        }])
        .unwrap();
        if valid {
            for _ in 0..5 {
                if sim.has_tag(ScopeTarget::Entity(ids[0]), ready) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert!(sim.has_tag(ScopeTarget::Entity(ids[0]), ready));
            sim.step(&[Command::SelectAbilityTarget {
                stage: 1,
                attempt: 0,
                house: HouseId(0),
                caster: ids[0].into(),
                cast,
                target: AbilityTarget::Entity(ids[1]),
            }])
            .unwrap();
            for _ in 0..5 {
                if sim.health(ids[1]) == Some((90, 100)) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.health(ids[1]), Some((90, 100)));
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                Some(90)
            );
        } else {
            for _ in 0..5 {
                sim.step(&[]).unwrap();
            }
            assert!(!sim.has_tag(ScopeTarget::Entity(ids[0]), ready));
            assert_eq!(sim.health(ids[1]), Some((100, 100)));
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), wallet),
                Some(100)
            );
        }
    }
}

#[test]
fn ordinary_ability_without_search_area_checks_select_condition() {
    let ini = "\
[Tag:Eligible]\n[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Caster]\nAbilities=Shared\n\
[Entity:Allowed]\nVitality.MaxHP=100\nTags=Eligible\n\
[Entity:Denied]\nVitality.MaxHP=100\n\
[Ability:Shared]\nTriggerMode=Active\nSelectCondition=Cond_HasTag(Target,Eligible)\nCostMode=PayOnCast\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup_sample(ini);
    let ability = symbols.ability("Shared").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn_at(&symbols, "Caster", 0, 0),
        spawn_at(&symbols, "Denied", 1, 2),
        spawn_at(&symbols, "Allowed", 1, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(100)
    );
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: sim.cast_session(ids[0], cast).unwrap().attempt,
        house: HouseId(0),
        caster: ids[0].into(),
        cast,
        target: AbilityTarget::Entity(ids[2]),
    }])
    .unwrap();
    for _ in 0..5 {
        if sim.health(ids[2]) == Some((90, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(90)
    );
}
