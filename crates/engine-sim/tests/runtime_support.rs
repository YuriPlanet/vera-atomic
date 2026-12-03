// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::StaticMap;
use engine_schema::{ActorSelector, CastStepId, EffectOp, EventId, compile_ini};
use engine_sim::{
    AbilityEffectSite, HouseSetup, RuntimeUnsupported, RuntimeUnsupportedEffect,
    RuntimeUnsupportedReason, Sim,
};

#[test]
fn unsupported_production_cost_mode_names_the_ability_and_field() {
    let compiled = compile_ini(
        "production.ini",
        "\
        [Entity:Factory]\nAbilities=Build\n[Entity:Unit]\n\
        [QueueManager:Queue]\nMode=SingleThread\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=2\n\
        ProduceEntity=Unit\nCostMode=PayOnCast\n",
    )
    .unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let build = compiled.symbols.ability("Build").unwrap();
    let map = Arc::new(StaticMap::from_cells(Vec::new()).unwrap());
    let error = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .err()
    .expect("unsupported production cost mode");
    assert_eq!(
        error.unsupported_operations,
        [RuntimeUnsupported::Entity(factory)]
    );
    assert!(
        matches!(error.details[0].reason, RuntimeUnsupportedReason::Ability(id, field)
        if id == build && field.starts_with("CostMode"))
    );
    assert!(error.to_string().contains("production accepts Prepay"));
}

#[test]
fn unsupported_named_leaf_names_the_operation_and_reference() {
    let compiled = compile_ini(
        "event.ini",
        "\
        [Entity:Unit]\nEvents=Spawn\n[Event:Spawn]\nEvent=OnSpawn\nEffect=Nested\n\
        [Effect:Nested]\nOp=Eff_ExitContainer(Self)\n",
    )
    .unwrap();
    let error = Sim::try_new(compiled.rules, 1)
        .err()
        .expect("mapped effect in a mapless simulation");
    assert_eq!(
        error.unsupported_operations,
        [RuntimeUnsupported::Event(EventId(0))]
    );
    assert!(matches!(
        error.details[0].reason,
        RuntimeUnsupportedReason::Effect(RuntimeUnsupportedEffect::Operation {
            operation: EffectOp::ExitContainer(ActorSelector::Self_),
            named: Some(_),
        })
    ));
    assert!(error.to_string().contains("ExitContainer"));
}

#[test]
fn landing_events_require_map_but_projectile_timeout_does_not() {
    for (trigger, kind) in [
        ("OnLanded", engine_schema::EventKind::Landed),
        ("OnLandingBlocked", engine_schema::EventKind::LandingBlocked),
        ("OnCellEntered", engine_schema::EventKind::CellEntered),
    ] {
        let input = format!("[Entity:Unit]\nEvents=Test\n[Event:Test]\nEvent={trigger}\n");
        let compiled = compile_ini("map-event.ini", &input).unwrap();
        let event = EventId(0);
        let error = Sim::try_new(compiled.rules, 1)
            .err()
            .expect("event requires a map");
        assert!(
            error
                .details
                .iter()
                .any(|detail| detail.subject == RuntimeUnsupported::Event(event)
                    && detail.reason == RuntimeUnsupportedReason::Trigger(kind))
        );
        let rules = compile_ini("map-event.ini", &input).unwrap().rules;
        assert!(
            Sim::try_new_on_map(
                rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0
                }],
                Arc::new(StaticMap::from_cells(Vec::new()).unwrap())
            )
            .is_ok()
        );
    }
    let rules = compile_ini("timeout.ini", "[Locomotor:F]\nMode=Ballistic\n[Entity:Shot]\nLocomotor=F\nEvents=Timeout\n[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n").unwrap().rules;
    assert!(Sim::try_new(rules, 1).is_ok());
}

#[test]
fn cast_and_ejection_rejections_retain_the_named_effect() {
    for (definition, site) in [
        (
            "CastSteps=Use\n[CastStep:Use]\nEffects=Nested\n",
            AbilityEffectSite::CastStep(CastStepId(0)),
        ),
        (
            "CastSteps=Use\nEffects=Nested\n[CastStep:Use]\nInput=Cell\n",
            AbilityEffectSite::Effects,
        ),
        (
            "QueueManager=Queue\nProduceEntity=Product\nChargeTime=1\nEjectEffect=Nested\n\
            [QueueManager:Queue]\nMode=SingleThread\nExitOffsets=Offset(1,0)\n[Entity:Product]\n",
            AbilityEffectSite::EjectEffect,
        ),
    ] {
        let ini = format!(
            "[Entity:Unit]\nAbilities=Use\n[Ability:Use]\nTriggerMode=Active\n{definition}\
            [Effect:Nested]\nOp=Eff_ExitContainer(Global)\n"
        );
        let compiled = compile_ini("effects.ini", &ini).unwrap();
        let ability = compiled.symbols.ability("Use").unwrap();
        let map = Arc::new(StaticMap::from_cells(Vec::new()).unwrap());
        let error = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .err()
        .expect("unsupported scope in a named effect");
        assert!(
            matches!(error.details[0].reason, RuntimeUnsupportedReason::AbilityEffect(id, observed_site,
            RuntimeUnsupportedEffect::Operation { operation: EffectOp::ExitContainer(ActorSelector::Global), named: Some(_) })
            if id == ability && observed_site == site)
        );
    }
}
