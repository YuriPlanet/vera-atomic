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
[QueueManager:Q]\nScope=Entity\nCapacity=1\n\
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
[QueueManager:Q]\nScope=Entity\nCapacity=1\n\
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

#[test]
fn queued_birth_resolves_by_explicit_placement_not_by_trigger() {
    for (placement, x) in [("Target", 3), ("Exit", 1)] {
        let input = format!(
            "[Entity:Maker]\nAbilities=Place\n[Entity:Product]\n\
        [QueueManager:Q]\nExitOffsets=Offset(1,0)\n\
        [Ability:Place]\nTriggerMode=Active\nQueueManager=Q\nProduceEntity=Product\nProductPlacement={placement}\nCastSteps=Point\n\
        [CastStep:Point]\nInput=Cell\n"
        );
        let c = compile_ini("placement.ini", &input).unwrap();
        let house = HouseId(0);
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            house,
            template: c.symbols.template("Maker").unwrap(),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let caster = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house,
            caster: caster.into(),
            ability: c.symbols.ability("Place").unwrap(),
        }])
        .unwrap();
        for _ in 0..5 {
            if !sim.cast_sessions(caster).is_empty() {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let cast = sim.cast_sessions(caster)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: engine_sim::AbilityTarget::Cell(CellCoord { x: 3, y: 0 }),
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        let product = sim.entities().find(|&e| e != caster).unwrap();
        assert_eq!(
            sim.position(product).unwrap().cell_floor(),
            CellCoord { x, y: 0 }
        );
    }
}

#[test]
fn charge_channels_are_independent_of_queue_ownership() {
    // The omitted ChargeModifier always samples RechargeSpeed; queued
    // production opts into BuildSpeed through its authoring binding instead of
    // changing the skill's meaning merely by joining a queue.
    for queued in [true, false] {
        for frozen in ["RechargeSpeed", "BuildSpeed"] {
            for channel in [Some("RechargeSpeed"), Some("BuildSpeed"), None] {
                let binding = if queued { "QueueManager=Q" } else { "" };
                let modifier = channel
                    .map(|channel| format!("ChargeModifier={channel}\n"))
                    .unwrap_or_default();
                let finished = match (channel, frozen) {
                    (Some(channel), frozen) => channel != frozen,
                    (None, frozen) => frozen != "RechargeSpeed",
                };
                let ini = format!(
                    "[Tag:Done]\n[Status:Frozen]\nModifiers={frozen}(0)\n[Entity:Maker]\nStatuses=Frozen\nAbilities=Build\n\
                [QueueManager:Q]\n[Ability:Build]\nTriggerMode=Active\n{binding}\n{modifier}ChargeTime=2\nEffects=Eff_SetTag(Self,Done,yes)\n"
                );
                let c = compile_ini("charge.ini", &ini).unwrap();
                let house = HouseId(0);
                let mut sim = Sim::try_new_on_map(
                    c.rules,
                    vec![HouseSetup {
                        side: 0,
                        alliance: 0,
                    }],
                    map(),
                )
                .unwrap();
                sim.step(&[Command::Spawn {
                    house,
                    template: c.symbols.template("Maker").unwrap(),
                    position: Position {
                        x: SimFixed::from_bits(1 << 31),
                        y: SimFixed::from_bits(1 << 31),
                    },
                }])
                .unwrap();
                let caster = sim.entities().next().unwrap();
                sim.step(&[Command::RequestAbility {
                    house,
                    caster: caster.into(),
                    ability: c.symbols.ability("Build").unwrap(),
                }])
                .unwrap();
                for _ in 0..8 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.has_tag(ScopeTarget::Entity(caster), c.symbols.tag("Done").unwrap()),
                    finished,
                    "queue={queued}, frozen={frozen}, channel={channel:?}"
                );
            }
        }
    }
}

#[test]
fn queued_search_uses_the_same_birth_checks_for_manual_and_automatic_hosts() {
    for mode in ["Active", "Auto"] {
        for exit in ["", "\nExitOffsets=Offset(1,0)"] {
            for controller in ["", "\nLocomotor=Air"] {
                let ini = format!(
                    "[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.25\nPreferredHeight=2\nLiftRate=0.5\n[Entity:Parent]\nAbilities=Make{controller}\n[Entity:Child]\n[SearchArea:Area]\nRadius=4\n[QueueManager:Q]{exit}\n[Ability:Make]\nTriggerMode={mode}\nSearchArea=Area\nQueueManager=Q\nCastSteps=Pick\nProduceEntity=Child\n[CastStep:Pick]\nInput=Cell\n"
                );
                let c = compile_ini("queue-host.ini", &ini).unwrap();
                Sim::try_new_on_map(
                    c.rules,
                    vec![HouseSetup {
                        side: 0,
                        alliance: 0,
                    }],
                    map(),
                )
                .unwrap();
            }
        }
    }
}
