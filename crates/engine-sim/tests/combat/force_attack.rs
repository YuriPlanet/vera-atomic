// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, PresentationEvent, Sim,
};
use std::sync::Arc;

const RULES: &str = "[Entity:Shooter]\nAbilities=Fire\n[Entity:Victim]\nVitality.MaxHP=100\n[SearchArea:Area]\nRadius=8\n[Ability:Fire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n";

fn setup(rules: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("force.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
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
    );
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, x: i32, house: u32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn force(shooter: EntityId, target: AbilityTarget) -> Command {
    Command::ForceAttack {
        house: HouseId(0),
        entities: vec![shooter],
        target,
    }
}

#[test]
fn render_view_reads_existing_attack_intent_without_changing_state() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    let hash = sim.state_hash();
    let mut aim = None;
    sim.visit_render_entities(|view| {
        if view.entity == ids[0] {
            aim = view.aim_target();
        }
    });
    assert_eq!(aim, Some(engine_sim::RenderAimTarget::Entity(ids[1])));
    assert_eq!(sim.state_hash(), hash);
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 4, y: 0 }))])
        .unwrap();
    sim.visit_render_entities(|view| {
        if view.entity == ids[0] {
            aim = view.aim_target();
        }
    });
    assert_eq!(
        aim,
        Some(engine_sim::RenderAimTarget::Cell(CellCoord { x: 4, y: 0 }))
    );
}

#[test]
fn force_fire_allows_allies_and_preserves_explicit_relation_filters() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)), "cooldown must apply");

    let filtered = RULES.replace("SearchArea=Area\n", "SearchArea=Area\nTargetFilter=Enemy\n")
        + "[Filter:Enemy]\nAllowRelation=Enemy\n";
    let (mut sim, symbols) = setup(&filtered);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn destroyed_target_cannot_retarget_a_reused_slot() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    sim.step(&[
        Command::Despawn { entity: ids[1] },
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let replacement = sim.entities().find(|&id| id != ids[0]).unwrap();
    assert_ne!(replacement, ids[1]);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
}

#[test]
fn mixed_house_force_attack_rejects_the_whole_group() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Shooter", 9, 1),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    // Avoid interpreting an ordinary shot by the foreign shooter as force-fire.
    let before = sim.health(ids[2]).unwrap().0;
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0], ids[1]],
        target: AbilityTarget::Entity(ids[2]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[2]).unwrap().0, before);
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == engine_sim::WeaponDiagnosticKind::NotOwner)
    );
}

#[test]
fn ground_aim_applies_splash_at_selected_cell() {
    let rules = RULES.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_SearchArea(TargetCell,BlastArea,BlastHit)",
    ) + "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n";
    let (mut sim, symbols) = setup(&rules);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

fn fired_abilities(sim: &Sim) -> Vec<engine_schema::AbilityId> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::WeaponFired { ability, .. } => Some(*ability),
            _ => None,
        })
        .collect()
}

#[test]
fn ground_aim_ignores_entity_filters_but_splash_uses_its_own_hit_policy() {
    let base = RULES.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_SearchArea(TargetCell,BlastArea,BlastHit)",
    ) + "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n[Filter:Enemy]\nAllowRelation=Enemy\n[Tag:Indexed]\n";
    for rules in [
        base.replace("Radius=8\n", "Radius=8\nTargetFilter=Enemy\n"),
        base.replace("SearchArea=Area\n", "SearchArea=Area\nTargetFilter=Enemy\n"),
        base.replace(
            "TriggerMode=Auto\n",
            "TriggerMode=Auto\nTargetFilter=Enemy\n",
        ),
        base.replace("Radius=8\n", "Radius=8\nIndexTag=Indexed\n"),
    ] {
        let (mut sim, symbols) = setup(&rules);
        sim.set_presentation_enabled(true);
        sim.step(&[
            spawn(&symbols, "Shooter", 1, 0),
            spawn(&symbols, "Victim", 4, 0),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
            .unwrap();
        assert_eq!(
            sim.health(ids[1]),
            Some((100, 100)),
            "entity filter remains authoritative"
        );
        assert!(fired_abilities(&sim).is_empty());
        sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
            .unwrap();
        assert_eq!(
            fired_abilities(&sim),
            vec![symbols.ability("Fire").unwrap()]
        );
        assert_eq!(
            sim.health(ids[1]),
            Some((80, 100)),
            "splash uses its hit policy, including allied contacts"
        );
    }
}

#[test]
fn ground_aim_retains_layer_surface_and_target_condition_checks() {
    let base = RULES.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_SearchArea(TargetCell,BlastArea,BlastHit)",
    ) + "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n[Tag:Chosen]\n";
    for rules in [
        base.replace("Radius=8\n", "Radius=8\nLayer=Air\n"),
        base.replace("Radius=8\n", "Radius=8\nSurfaceId=1\n"),
        base.replace(
            "SearchArea=Area\n",
            "SearchArea=Area\nSelectCondition=Cond_HasTag(Target,Chosen)\n",
        ),
    ] {
        let (mut sim, symbols) = setup(&rules);
        sim.set_presentation_enabled(true);
        sim.step(&[
            spawn(&symbols, "Shooter", 1, 0),
            spawn(&symbols, "Victim", 4, 0),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
            .unwrap();
        assert!(fired_abilities(&sim).is_empty());
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
    }
}

#[test]
fn ground_blast_respects_area_hit_layer_independently() {
    let rules = RULES.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_SearchArea(TargetCell,BlastArea,BlastHit)",
    ) + "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nLayer=Air\nSurfaceId=0\nMaxTargets=256\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n";
    let (mut sim, symbols) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
        .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("Fire").unwrap()]
    );
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn no_ground_effect_does_not_fire_or_consume_cooldown() {
    let (mut sim, symbols) = setup(RULES);
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 8, y: 0 }))])
        .unwrap();
    assert!(fired_abilities(&sim).is_empty());
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("Fire").unwrap()]
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

#[test]
fn ground_selection_skips_empty_direct_area_and_sequence_slots() {
    let rules = "[Entity:Shooter]\nAbilities=DirectFire,AreaFire,SequenceFire,AreaSpawnFire,BlastFire\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=FlightArrived,FlightTimeout\n\
[Event:FlightArrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[SearchArea:Area]\nRadius=8\n\
[Ability:DirectFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n\
[Ability:AreaFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(Target,Area,Hit)\n\
[Ability:SequenceFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=EmptySequence\n\
[Ability:AreaSpawnFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(Target,Area,Launch)\n\
[Ability:BlastFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[Effect:Hit]\nOp=Eff_DealDamage(Target,20)\n\
[Effect:EmptySequence]\nSequence=Hit\n\
[Effect:Launch]\nOp=Eff_SpawnEntity(Shot)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n";
    let (mut sim, symbols) = setup(rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&symbols, "Shooter", 1, 0)]).unwrap();
    let shooter = sim.entities().next().unwrap();
    sim.step(&[force(
        shooter,
        AbilityTarget::Cell(CellCoord { x: 4, y: 0 }),
    )])
    .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("BlastFire").unwrap()]
    );
    assert_eq!(
        sim.entities().count(),
        1,
        "target-only area must not manufacture a projectile"
    );
    sim.step(&[]).unwrap();
    assert!(
        fired_abilities(&sim).is_empty(),
        "only the successful slot enters cooldown"
    );
}

#[test]
fn ground_sequence_splash_and_projectile_are_real_shots_without_victims() {
    let blast = RULES.replace(
        "Effects=Eff_DealDamage(Target,20)",
        "Effects=Sequence\n\
[Effect:Sequence]\nSequence=BlastLeaf\n\
[Effect:BlastLeaf]\nOp=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n",
    );
    let set = RULES.replace(
        "Effects=Eff_DealDamage(Target,20)",
        "Effects=Bundle\n\
[Effect:Bundle]\nSet=NoHit,BlastLeaf\n\
[Effect:NoHit]\nOp=Eff_DealDamage(Target,20)\n\
[Effect:BlastLeaf]\nOp=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n",
    );
    let projectile = RULES.replace("Effects=Eff_DealDamage(Target,20)", "Effects=Eff_SpawnEntity(Shot)\n[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n[Entity:Shot]\nLocomotor=Shell\nEvents=FlightArrived,FlightTimeout\n[Event:FlightArrived]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n[Event:FlightTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n");
    for (rules, launches) in [(blast, false), (set, false), (projectile, true)] {
        let (mut sim, symbols) = setup(&rules);
        sim.set_presentation_enabled(true);
        sim.step(&[spawn(&symbols, "Shooter", 1, 0)]).unwrap();
        let shooter = sim.entities().next().unwrap();
        sim.step(&[force(
            shooter,
            AbilityTarget::Cell(CellCoord { x: 4, y: 0 }),
        )])
        .unwrap();
        assert_eq!(
            fired_abilities(&sim),
            vec![symbols.ability("Fire").unwrap()]
        );
        if launches {
            assert!(sim.entities().count() > 1);
        }
    }
}

#[test]
fn ground_effect_budget_rejection_does_not_fire_a_fallback_slot() {
    use engine_sim::{DiagnosticKind, MAX_FRAME_EFFECT_WORK, WeaponDiagnosticKind};
    let mut rules = "[Entity:Shooter]\nAbilities=OverloadedFire,BlastFire\n\
[SearchArea:Area]\nRadius=8\n\
[Ability:OverloadedFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Overflow\n\
[Ability:BlastFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[Effect:Empty]\nOp=Eff_DealDamage(Target,20)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n\
[Effect:Overflow]\nSet=".to_owned();
    rules.push_str(&"Empty,".repeat(MAX_FRAME_EFFECT_WORK));
    rules.push_str(
        "BlastLeaf\n[Effect:BlastLeaf]\nOp=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n",
    );
    let (mut sim, symbols) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&symbols, "Shooter", 1, 0)]).unwrap();
    let shooter = sim.entities().next().unwrap();
    sim.step(&[force(
        shooter,
        AbilityTarget::Cell(CellCoord { x: 4, y: 0 }),
    )])
    .unwrap();
    assert!(fired_abilities(&sim).is_empty());
    assert!(sim.weapon_diagnostics().iter().any(|diagnostic| {
        diagnostic.kind == WeaponDiagnosticKind::EffectRejected(DiagnosticKind::EffectWorkLimit)
    }));
}

#[test]
fn runtime_zero_ground_blast_does_not_suppress_a_valid_fallback() {
    let rules = RULES
        .replace("Abilities=Fire", "Abilities=ZeroFire,Fire")
        .replace(
            "Eff_DealDamage(Target,20)",
            "Eff_SearchArea(TargetCell,BlastArea,BlastHit)",
        )
        + "[ValueExpr:Zero]\nExpr=0\n\
[Ability:ZeroFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=WrappedZero\n\
[Effect:WrappedZero]\nOp=Eff_DealDamage(Target,Zero,Warhead=Blast)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n";
    let (mut sim, symbols) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&symbols, "Shooter", 1, 0)]).unwrap();
    let shooter = sim.entities().next().unwrap();
    sim.step(&[force(
        shooter,
        AbilityTarget::Cell(CellCoord { x: 4, y: 0 }),
    )])
    .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("Fire").unwrap()]
    );
}

#[test]
fn zero_ground_damage_does_not_exhaust_area_budget_before_fallback() {
    let mut rules = "[Entity:Shooter]\nAbilities=ZeroFire,Fire\n\
[SearchArea:Area]\nRadius=32\n\
[Ability:Fire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[ValueExpr:Zero]\nExpr=0\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=16\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n\
[Ability:ZeroFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects="
        .to_owned();
    rules.push_str(&"Eff_DealDamage(Target,Zero,Warhead=Blast),".repeat(3_500));
    rules.push_str("Eff_DealDamage(Target,Zero,Warhead=Blast)\n");
    let compiled = compile_ini("zero-splash-budget.ini", &rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..48)
                .flat_map(|y| {
                    (0..48).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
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
    sim.set_presentation_enabled(true);
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template("Shooter").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((16_i64 << 32) + (1 << 31)),
            y: SimFixed::from_bits((16_i64 << 32) + (1 << 31)),
        },
    }])
    .unwrap();
    let shooter = sim.entities().next().unwrap();
    sim.step(&[force(
        shooter,
        AbilityTarget::Cell(CellCoord { x: 32, y: 16 }),
    )])
    .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![compiled.symbols.ability("Fire").unwrap()]
    );
    assert!(sim.weapon_diagnostics().is_empty());
}

#[test]
fn ground_weapon_area_can_bind_and_affect_a_real_entity() {
    for actor in ["Self", "Source"] {
        let rules = RULES.replace(
            "Eff_DealDamage(Target,20)",
            &format!("Eff_SearchArea({actor},Local,Hit)"),
        ) + "[SearchArea:Local]\nRadius=8\nTargetFilter=Allies\n\
[Filter:Allies]\nAllowRelation=Ally\n\
[Effect:Hit]\nOp=Eff_DealDamage(Target,20)\n";
        let (mut sim, symbols) = setup(&rules);
        sim.set_presentation_enabled(true);
        sim.step(&[
            spawn(&symbols, "Shooter", 1, 0),
            spawn(&symbols, "Victim", 4, 0),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
            .unwrap();
        assert_eq!(
            fired_abilities(&sim),
            vec![symbols.ability("Fire").unwrap()]
        );
        assert_eq!(sim.health(ids[1]), Some((80, 100)));
    }
}

#[test]
fn exhausted_lower_priority_ground_slot_preserves_the_checked_primary() {
    use engine_sim::WeaponDiagnosticKind;

    let mut rules = "\
[Tag:Allowed]\n\
[Entity:Shooter]\nAbilities=PrimaryFire,SecondaryFire\nTags=Allowed\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Area]\nRadius=8\n\
[Ability:PrimaryFire]\nSearchArea=Area\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n\
[Ability:SecondaryFire]\nSearchArea=Area\nSelectCondition="
        .to_owned();
    rules.push_str(&"Cond_HasTag(Self,Allowed),".repeat(2_100));
    rules.push_str(
        "Cond_HasTag(Self,Allowed)\n\
TriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit40)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Effect:BlastHit40]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n",
    );
    let (mut sim, symbols) = setup(&rules);
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
        .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("PrimaryFire").unwrap()]
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == WeaponDiagnosticKind::ShooterBudget)
    );
}

#[test]
fn failed_instant_burst_ground_shot_falls_back_to_the_next_mounted_ability() {
    let rules = "\
[Tag:Marked]\n\
[Entity:Shooter]\nAbilities=First,Utility,Second\nTags=Marked\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Marked\n\
[SearchArea:Aim]\nRadius=8\n\
[SearchArea:Blast]\nRadius=1\nIndexTag=Marked\nMaxTargets=256\n\
[Ability:First]\nSearchArea=Aim\nBurst=2\nBurstDelay=2\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SetTag(Self,Marked,true)\n\
[Ability:Utility]\nTriggerMode=Active\n\
[Ability:Second]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_SearchArea(TargetCell,Blast,Hit)\n\
[Effect:AlreadyMarked]\nOp=Eff_Heal(Target,10)\n\
[Effect:Hit]\nOp=Eff_DealDamage(Target,20)\n";
    let (mut sim, symbols) = setup(rules);
    sim.set_presentation_enabled(true);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
        .unwrap();
    assert_eq!(
        fired_abilities(&sim),
        vec![symbols.ability("Second").unwrap()]
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}
