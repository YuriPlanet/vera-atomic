// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, RuntimeUnsupportedReason, ScopeTarget,
    Sim,
};

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..4)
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

#[test]
fn event_without_automatic_target_is_rejected_before_prepay() {
    let ini = "[Counter:Money]\nScope=House\nMin=0\nMax=20\nInitial=20\n\
[Entity:Caster]\nAbilities=Cast\nEvents=Start\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Cast)\n\
[SearchArea:Aim]\nRadius=2\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Cast]\nTriggerMode=Active\nSearchArea=Aim\nQueueManager=Q\nCostMode=Prepay\nCost=Money(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("queue-target.ini", ini).unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: caster,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::InvalidAbilityTarget)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(20));
    let id = sim.entities().next().unwrap();
    assert!(sim.production_queue_is_empty(id));
}

#[test]
fn invalid_authored_auto_search_is_still_rejected_with_ability_id() {
    let ini = "[Entity:Caster]\nAbilities=Cast\nEvents=Start\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Cast)\n\
[Filter:Unsupported]\nAllowRelation=Neutral\n\
[SearchArea:Aim]\nRadius=2\n[SearchArea:Find]\nRadius=2\nTargetFilter=Unsupported\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Cast]\nTriggerMode=Active\nSearchArea=Aim\nQueueManager=Q\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nAutoSearchArea=Find\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("invalid-auto.ini", ini).unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let error = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .unwrap();
    assert!(error.details.iter().any(|detail| matches!(detail.reason,
        RuntimeUnsupportedReason::Ability(id, field) if id == ability && field.contains("AutoSearchArea"))), "{error:?}");
}

#[test]
fn selection_conditions_without_search_require_a_compatible_first_input() {
    let ini = "[Tag:Eligible]\n[Entity:Caster]\nAbilities=Cast\n\
[Ability:Cast]\nTriggerMode=Active\nSelectCondition=Cond_HasTag(Target,Eligible)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("target-condition.ini", ini).unwrap();
    assert!(
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map()
        )
        .is_ok()
    );
    for changed in [
        ini.replace("Input=Entity", "Input=Cell"),
        ini.replace("CastSteps=Pick", ""),
    ] {
        let compiled = compile_ini("target-condition-invalid.ini", &changed).unwrap();
        let ability = compiled.symbols.ability("Cast").unwrap();
        let error = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .err()
        .unwrap();
        assert!(error.details.iter().any(|detail| matches!(detail.reason,
            RuntimeUnsupportedReason::Ability(id, field) if id == ability && field.contains("SelectCondition"))), "{error:?}");
    }
}
