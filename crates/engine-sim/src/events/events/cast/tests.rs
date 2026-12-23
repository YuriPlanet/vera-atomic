// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn placement_budget_exhaustion_is_an_error_and_does_not_charge() {
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAbilities=Use\n\
[Ability:Use]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(5)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)\n";
    let compiled = engine_schema::compile_ini("placement-budget.ini", ini).unwrap();
    let template = compiled.symbols.template("Plan").unwrap();
    let ability = compiled.symbols.ability("Use").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let map = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        engine_map::TerrainCell {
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
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let caster = sim.registry.get(entity).unwrap();
    sim.topology_work_remaining = 0;
    let mut derived = 0;
    let mut fused = false;
    assert_eq!(
        sim.execute_cast_step::<false>(
            CastExecution {
                burst_index: 0,
                id: CastId(0),
                caster: crate::AbilityCaster::Entity(caster),
                house: HouseId(0),
                ability,
                stage: 0,
                target: None,
                target_cell: Some(CellCoord { x: 1, y: 0 }),
                target_surface: None,
                previous: None,
                captured: &[],
                had_prior_commit: false,
                pay_on_cast: Some((
                    crate::operation_store::PayerAccount::House(HouseId(0)),
                    money,
                    5
                )),
            },
            &mut derived,
            &mut fused
        ),
        CastStepResult::Rejected
    );
    assert!(!fused);
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind
                == AbilityDiagnosticKind::EffectFailure(DiagnosticKind::TopologyWorkLimit))
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money),
        Some(100)
    );
    assert_eq!(sim.is_blueprint_pending(entity), Some(true));
}

#[test]
fn paid_topology_preflight_charges_shared_frame_work_on_success_and_failure() {
    for sequence in [false, true] {
        for (op, work, expected, remaining) in [
            ("Eff_RecordOwner(Self)", 1, CastStepResult::Rejected, 0),
            ("Eff_RecordOwner(Self)", 2, CastStepResult::Completed, 0),
            ("Eff_RestoreOwner(Self)", 2, CastStepResult::Rejected, 1),
        ] {
            let effect = if sequence { "Chain" } else { op };
            let ini = format!(
                "\
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Entity:Caster]
Abilities=Use
[Ability:Use]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects={effect}
[Effect:Chain]
Sequence=Leaf
[Effect:Leaf]
Op={op}
"
            );
            let compiled = engine_schema::compile_ini("paid-topology.ini", &ini).unwrap();
            let template = compiled.symbols.template("Caster").unwrap();
            let ability = compiled.symbols.ability("Use").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let map = std::sync::Arc::new(
                engine_map::StaticMap::from_cells(vec![(
                    CellCoord { x: 0, y: 0 },
                    engine_map::TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )])
                .unwrap(),
            );
            let mut sim = Sim::try_new_on_map(
                compiled.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                map,
            )
            .unwrap();
            sim.step(&[Command::Spawn {
                template,
                house: HouseId(0),
                position: Position {
                    x: SimFixed::from_bits(1 << 31),
                    y: SimFixed::from_bits(1 << 31),
                },
            }])
            .unwrap();
            let entity = sim.entities().next().unwrap();
            let caster = sim.registry.get(entity).unwrap();
            sim.topology_work_remaining = work;
            let mut derived = 0;
            let mut fused = false;
            assert_eq!(
                sim.execute_cast_step::<false>(
                    CastExecution {
                        burst_index: 0,
                        id: CastId(0),
                        caster: crate::AbilityCaster::Entity(caster),
                        house: HouseId(0),
                        ability,
                        stage: 0,
                        target: None,
                        target_cell: None,
                        target_surface: None,
                        previous: None,
                        captured: &[],
                        had_prior_commit: false,
                        pay_on_cast: Some((
                            crate::operation_store::PayerAccount::House(HouseId(0)),
                            money,
                            5
                        )),
                    },
                    &mut derived,
                    &mut fused
                ),
                expected,
                "{sequence} {op} {work}"
            );
            assert_eq!(
                sim.topology_work_remaining, remaining,
                "{sequence} {op} {work}"
            );
            assert_eq!(
                sim.counter(ScopeTarget::House(HouseId(0)), money),
                Some(if expected == CastStepResult::Completed {
                    95
                } else {
                    100
                })
            );
            assert_eq!(
                sim.saved_owner(caster),
                (expected == CastStepResult::Completed).then_some(HouseId(0))
            );
            if op == "Eff_RestoreOwner(Self)" {
                assert_eq!(
                    sim.execute_cast_step::<false>(
                        CastExecution {
                            burst_index: 0,
                            id: CastId(1),
                            caster: crate::AbilityCaster::Entity(caster),
                            house: HouseId(0),
                            ability,
                            stage: 0,
                            target: None,
                            target_cell: None,
                            target_surface: None,
                            previous: None,
                            captured: &[],
                            had_prior_commit: false,
                            pay_on_cast: Some((
                                crate::operation_store::PayerAccount::House(HouseId(0)),
                                money,
                                5
                            )),
                        },
                        &mut derived,
                        &mut fused
                    ),
                    CastStepResult::Rejected
                );
                assert_eq!(sim.topology_work_remaining, 0);
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), money),
                    Some(100)
                );
            }
        }
    }
}

#[test]
fn group_expansion_budget_failure_discards_the_whole_stage() {
    let ini = "\
[Tag:Mark]
[Entity:Caster]
Abilities=Use
[Entity:Victim]
[Ability:Use]
TriggerMode=Active
Effects=Eff_SetTag(Self,Mark,true),Eff_SetTag(TargetGroup,Mark,true)
";
    let compiled = engine_schema::compile_ini("group-budget.ini", ini).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let ability = compiled.symbols.ability("Use").unwrap();
    let tag = compiled.symbols.tag("Mark").unwrap();
    let map = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(
            (0..3)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        engine_map::TerrainCell {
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
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[
        spawn(caster_type, 0),
        spawn(victim_type, 1),
        spawn(victim_type, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let caster = sim.registry.get(ids[0]).unwrap();
    let captured: Vec<_> = ids[1..]
        .iter()
        .map(|&id| (sim.registry.get(id).unwrap(), 0, 0))
        .collect();
    sim.effect_work_remaining = 2;
    let mut derived = 0;
    let mut fused = false;
    assert_eq!(
        sim.execute_cast_step::<false>(
            CastExecution {
                burst_index: 0,
                id: CastId(0),
                caster: crate::AbilityCaster::Entity(caster),
                house: HouseId(0),
                ability,
                stage: 0,
                target: None,
                target_cell: None,
                target_surface: None,
                previous: None,
                captured: &captured,
                had_prior_commit: false,
                pay_on_cast: None,
            },
            &mut derived,
            &mut fused
        ),
        CastStepResult::Rejected
    );
    assert!(!fused);
    assert!(sim.ability_diagnostics().iter().any(|diagnostic| matches!(
        diagnostic.kind,
        AbilityDiagnosticKind::EffectFailure(DiagnosticKind::EffectWorkLimit)
    )));
    for entity in ids {
        assert!(!sim.has_tag(ScopeTarget::Entity(entity), tag));
    }
}

#[test]
fn cast_with_no_effective_root_writes_charges_in_its_first_committed_stage() {
    let ini = "\
[Entity:Caster]
Abilities=Use,HealOnly
Counters=Fired
Vitality.MaxHP=10
[Counter:Fired]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Money]
Scope=House
Min=0
Max=10
Initial=10
[Ability:Use]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects=Eff_Heal(Self,1),Fire
[Effect:Fire]
Sequence=Mark
[Effect:Mark]
Op=Eff_AddCounter(Self,Fired,1)
[Ability:HealOnly]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects=Eff_Heal(Self,1)";
    let compiled = engine_schema::compile_ini("sequence-cost.ini", ini).unwrap();
    let template = compiled.symbols.template("Caster").unwrap();
    let ability = compiled.symbols.ability("Use").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let fired = compiled.symbols.counter("Fired").unwrap();
    let house = HouseId(0);
    let map = std::sync::Arc::new(
        engine_map::StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house,
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    let handle = sim.registry.get(caster).unwrap();
    let request = || CastExecution {
        burst_index: 0,
        id: CastId(0),
        caster: crate::AbilityCaster::Entity(handle),
        house,
        ability,
        stage: 0,
        target: None,
        target_cell: None,
        target_surface: None,
        previous: None,
        captured: &[],
        had_prior_commit: false,
        pay_on_cast: Some((
            crate::operation_store::PayerAccount::House(HouseId(0)),
            money,
            5,
        )),
    };
    sim.set_rule_trace_enabled(true);
    sim.begin_rule_trace();
    let mut derived = MAX_FRAME_DERIVED_EVENTS - 2;
    let mut fused = false;
    assert_eq!(
        sim.execute_cast_step::<true>(request(), &mut derived, &mut fused),
        CastStepResult::Rejected
    );
    assert!(fused);
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(10));
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), fired), Some(0));
    sim.publish_rule_trace();
    assert!(sim.rule_trace().iter().any(|record| matches!(
        record.event,
        RuleTraceEvent::Outcome {
            outcome: CastTraceOutcome::Rejected(AbilityDiagnosticKind::EffectFailure(
                DiagnosticKind::FrameEventLimit
            )),
            ..
        }
    )));

    derived = 0;
    fused = false;
    assert_eq!(
        sim.execute_cast_step::<false>(request(), &mut derived, &mut fused),
        CastStepResult::Completed
    );
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(5));
    assert_eq!(sim.counter(ScopeTarget::Entity(caster), fired), Some(1));
    let heal = compiled.symbols.ability("HealOnly").unwrap();
    assert_eq!(
        sim.execute_cast_step::<false>(
            CastExecution {
                burst_index: 0,
                id: CastId(1),
                ability: heal,
                ..request()
            },
            &mut derived,
            &mut fused,
        ),
        CastStepResult::Rejected
    );
    assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(5));
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::NoEffect)
    );
}

#[test]
fn post_heal_observes_only_actual_merged_gains() {
    let c = engine_schema::compile_ini(
        "healing.ini",
        r#"
[Counter:Gain]
Scope=Entity
Min=0
Max=100
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Counters=Gain
Events=Report
Abilities=Hurt,Fix
[Ability:Hurt]
TriggerMode=Active
Effects=Eff_DealDamage(Self,11)
[Ability:Fix]
TriggerMode=Active
Effects=Eff_Heal(Self,6),Eff_Heal(Self,9)
[Event:Report]
Event=OnPostHeal
Effect=Eff_AddCounter(Source,Gain,Add(1,HealAmount()))
"#,
    )
    .unwrap();
    let map = engine_map::StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        engine_map::TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        std::sync::Arc::new(map),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: c.symbols.template("Unit").unwrap(),
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    for name in ["Fix", "Hurt", "Fix", "Fix"] {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability: c.symbols.ability(name).unwrap(),
        }])
        .unwrap();
    }
    assert_eq!(sim.health(caster), Some((100, 100)));
    assert_eq!(
        sim.counter(
            crate::ScopeTarget::Entity(caster),
            c.symbols.counter("Gain").unwrap()
        ),
        Some(12)
    );
}
