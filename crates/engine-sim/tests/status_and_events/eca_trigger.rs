// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget};
use pr3_support::{map, setup, spawn};

fn rules(search: &str) -> String {
    format!(
        "[Tag:Candidate]\n[Tag:Chosen]\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=Research\nEvents=Start\n\
[Entity:Target]\nTags=Candidate\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Research)\n\
[SearchArea:Find]\nRadius=5\nIndexTag=Candidate\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Research]\nQueueManager=Q\nChargeTime=2\nCastSteps=Pick\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[CastStep:Pick]\nInput=Entity\n{search}Effects=Eff_SetTag(Target,Chosen,true)\n"
    )
}

#[test]
fn triggerless_eca_queue_runs_once_without_enabling_manual_or_auto_scanning() {
    let (mut sim, symbols) = setup(&rules("AutoSearchArea=Find\n"));
    let lab = symbols.template("Lab").unwrap();
    let target = symbols.template("Target").unwrap();
    let ability = symbols.ability("Research").unwrap();
    let done = symbols.counter("Done").unwrap();
    let chosen = symbols.tag("Chosen").unwrap();
    sim.step(&[spawn(lab, 0, 1, 1), spawn(target, 0, 3, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..12 {
        if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[1]), chosen));
    assert!(sim.production_queue(ids[0]).is_empty());
    let (_, receipt) = sim
        .step_with_ability_receipt(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0],
            ability,
        }])
        .unwrap();
    assert!(
        receipt.is_none(),
        "ECA-only ability is not an active button"
    );
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), done),
        Some(1),
        "no auto scan"
    );
}

#[test]
fn triggerless_eca_input_still_requires_a_resolvable_automatic_target() {
    let compiled = engine_schema::compile_ini("eca-missing-target.ini", &rules("")).unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let error = engine_sim::Sim::try_new_on_map(
        compiled.rules,
        vec![engine_sim::HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .expect("ECA enqueue cannot supply a target");
    assert!(
        error.details.iter().any(|detail| {
            matches!(detail.subject, engine_sim::RuntimeUnsupported::Event(_))
                && matches!(detail.reason, engine_sim::RuntimeUnsupportedReason::Ability(id, field)
                if id == ability && field.contains("automatic target"))
        }),
        "{error:?}"
    );
}
