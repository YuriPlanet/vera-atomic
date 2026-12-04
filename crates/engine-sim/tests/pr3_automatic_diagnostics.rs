// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::StaticMap;
use engine_schema::compile_ini;
use engine_sim::{HouseSetup, RuntimeUnsupported, RuntimeUnsupportedReason, Sim};
use std::sync::Arc;

fn rules(step: &str) -> String {
    format!(
        "[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=Research\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[SearchArea:Find]\nRadius=4\n\
[Ability:Research]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=1\nCastSteps=Pick\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[CastStep:Pick]\nInput=Entity\n{step}"
    )
}

#[test]
fn automatic_input_without_source_is_rejected_at_initialization() {
    let compiled = compile_ini("auto-missing-target.ini", &rules("")).unwrap();
    let entity = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let error = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(Vec::new()).unwrap()),
    )
    .err()
    .expect("automatic queue has no target to bind");
    assert!(
        error.details.iter().any(|detail| {
            detail.subject == RuntimeUnsupported::Entity(entity)
                && matches!(detail.reason, RuntimeUnsupportedReason::Ability(id, field)
                if id == ability && field.contains("automatic target"))
        }),
        "{error:?}"
    );
}

#[test]
fn mapless_automatic_cast_reports_ability_and_required_map() {
    let compiled = compile_ini("auto-mapless.ini", &rules("AutoSearchArea=Find\n")).unwrap();
    let entity = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let error = Sim::try_new(compiled.rules, 1)
        .err()
        .expect("automatic search requires a map");
    assert!(
        error.details.iter().any(|detail| {
            detail.subject == RuntimeUnsupported::Entity(entity)
                && matches!(detail.reason, RuntimeUnsupportedReason::Ability(id, field)
                if id == ability && field.contains("automatic cast requires a map"))
        }),
        "{error:?}"
    );
}

#[test]
fn cell_step_rejects_entity_target_operations_and_values_with_typed_site() {
    use engine_schema::CastStepId;
    use engine_sim::{AbilityEffectSite, RuntimeUnsupportedEffect};
    for effect in [
        "Eff_SetTag(Target,Marked,true)",
        "Eff_AddCounter(OwnerHouse,Done,Counter(Target,Score))",
    ] {
        let ini = format!(
            "\
[Tag:Marked]\n\
[Counter:Score]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=Research\n\
[Ability:Research]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects={effect}\n"
        );
        let compiled = compile_ini("cell-target.ini", &ini).unwrap();
        let ability = compiled.symbols.ability("Research").unwrap();
        let error = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(StaticMap::from_cells(Vec::new()).unwrap()),
        )
        .err()
        .expect("Cell does not bind an entity Target");
        assert!(error.details.iter().any(|detail| matches!(detail.reason,
            RuntimeUnsupportedReason::AbilityEffect(id, AbilityEffectSite::CastStep(CastStepId(0)), RuntimeUnsupportedEffect::Operation { .. }) if id == ability)), "{effect}: {error:?}");
    }
}
