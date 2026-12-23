// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support::{setup, spawn};
use engine_map::CellCoord;
use engine_sim::{AbilityTarget, Command, HouseId, ScopeTarget};

#[test]
fn cell_input_allows_search_leaf_and_captured_group_to_bind_entities() {
    for group in [false, true] {
        let effects = if group {
            "CaptureArea=Find\nEffects=Eff_SetTag(TargetGroup,Marked,true)\n"
        } else {
            "Effects=Eff_SearchArea(Self,Find,Leaf)\n[Effect:Leaf]\nOp=Eff_SetTag(Target,Marked,true)\n"
        };
        let ini = format!(
            "\
[Tag:Marked]\n[Tag:Candidate]\n\
[Entity:Lab]\nAbilities=Research\n\
[Entity:Target]\nTags=Candidate\n\
[SearchArea:Find]\nRadius=5\nIndexTag=Candidate\n\
[Ability:Research]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\n{effects}"
        );
        let (mut sim, symbols) = setup(&ini);
        sim.step(&[
            spawn(symbols.template("Lab").unwrap(), 0, 1, 1),
            spawn(symbols.template("Target").unwrap(), 0, 3, 1),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: symbols.ability("Research").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0])[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(ids[0]),
            cast,
            target: AbilityTarget::Cell(CellCoord { x: 3, y: 1 }),
        }])
        .unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Entity(ids[1]), symbols.tag("Marked").unwrap()),
            "group={group}"
        );
    }
}

#[test]
fn weapon_step_without_input_keeps_its_pinned_entity_target() {
    let ini = "\
[Entity:Shooter]\nAbilities=Shot\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=5\n\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nChargeTime=2\nCooldown=100\nCastSteps=Begin\n\
[CastStep:Begin]\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
        spawn(symbols.template("Victim").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let victim = sim.entities().nth(1).unwrap();
    for _ in 0..10 {
        if sim.health(victim) == Some((90, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(victim), Some((90, 100)));
}
