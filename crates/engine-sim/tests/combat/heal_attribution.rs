// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim};

fn spawn(template: TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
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

const PROJECTILE: &str = "[Tag:Target]\n[Warhead:Acquire]\n\
[Counter:Dealt]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Shell]\nMode=Ballistic\nTrajectory=Arc\nHeight=1\nFlightTime=4\n\
[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\nEvents=Dealt\n\
[Entity:Replacement]\nVitality.MaxHP=100\nEvents=Dealt\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[Entity:Shot]\nComponents=Transform,EcaHost\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[SearchArea:GunAcquisition]\nRadius=8\n[WeaponSlot:Gun]\nSearchArea=GunAcquisition\nAbility=Fire\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shot)\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,20),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[Event:Dealt]\nEvent=OnPostDealDamage\nEffect=Eff_AddCounter(Global,Dealt,1)\n";

#[test]
fn projectile_does_not_credit_a_reused_source_slot() {
    for reuse_source in [false, true] {
        let compiled = compile_ini("heal-source-generation.ini", PROJECTILE).unwrap();
        let shooter = compiled.symbols.template("Shooter").unwrap();
        let replacement = compiled.symbols.template("Replacement").unwrap();
        let victim = compiled.symbols.template("Victim").unwrap();
        let counter = compiled.symbols.counter("Dealt").unwrap();
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ];
        let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
        sim.step(&[spawn(shooter, 0, 0), spawn(victim, 1, 2)])
            .unwrap();
        let source = sim
            .entities()
            .find(|&id| sim.template(id) == Some(shooter))
            .unwrap();
        let target = sim
            .entities()
            .find(|&id| sim.template(id) == Some(victim))
            .unwrap();
        assert_eq!(sim.entities().next(), Some(source));
        if reuse_source {
            sim.step(&[
                Command::Despawn { entity: source },
                spawn(replacement, 0, 0),
            ])
            .unwrap();
            let new_source = sim
                .entities()
                .find(|&id| sim.template(id) == Some(replacement))
                .unwrap();
            assert_ne!(new_source, source);
            // entities() walks slots: the replacement has reused the first slot.
            assert_eq!(sim.entities().next(), Some(new_source));
        } else {
            sim.step(&[]).unwrap();
        }
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(target), Some((80, 100)));
        assert_eq!(
            sim.counter(ScopeTarget::Global, counter),
            Some(i64::from(!reuse_source))
        );
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn self_damage_and_fully_absorbed_hit_do_not_fire_post_deal() {
    let ini = "[Tag:Target]\n\
[Counter:Dealt]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Counter:Shield]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:Shooter]\nVitality.MaxHP=100\nWeapons.Slots=Gun\nEvents=SelfHit,Dealt\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\nEvents=Absorb\n\
[SearchArea:GunAcquisition]\nRadius=8\n[WeaponSlot:Gun]\nSearchArea=GunAcquisition\nAbility=Fire\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,20)\n\
[Event:SelfHit]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,10)\n\
[Event:Absorb]\nEvent=OnPreTakeDamage\nOrder=0\nEffect=Eff_SetDamage(Sub(DamageContext.Final,Min(DamageContext.Final,Counter(Self,Shield)))),Eff_AddCounter(Self,Shield,Sub(0,Min(DamageContext.Final,Counter(Self,Shield))))\n\
[Event:Dealt]\nEvent=OnPostDealDamage\nEffect=Eff_AddCounter(Global,Dealt,1)\n";
    let compiled = compile_ini("no-post-deal.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let dealt = compiled.symbols.counter("Dealt").unwrap();
    let shield = compiled.symbols.counter("Shield").unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
    sim.step(&[spawn(shooter, 0, 0)]).unwrap();
    let source = sim.entities().next().unwrap();
    assert_eq!(sim.health(source), Some((90, 100)));
    assert_eq!(sim.counter(ScopeTarget::Global, dealt), Some(0));
    sim.step(&[spawn(victim, 1, 2)]).unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(victim))
        .unwrap();
    assert_eq!(sim.health(target), Some((100, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(target), shield), Some(80));
    assert_eq!(sim.counter(ScopeTarget::Global, dealt), Some(0));
    assert!(sim.diagnostics().is_empty());
}

fn balanced_sum(depth: usize) -> String {
    if depth == 0 {
        "1".to_owned()
    } else {
        let child = balanced_sum(depth - 1);
        format!("Add({child},{child})")
    }
}

#[test]
fn heal_is_discarded_when_the_bucket_exceeds_effect_or_derived_budget() {
    for effect_budget in [true, false] {
        let mut extra = String::new();
        let effects = if effect_budget {
            extra.push_str(&format!(
                "[ValueExpr:Expensive]\nExpr={}\n",
                balanced_sum(5)
            ));
            std::iter::repeat_n(
                "Eff_Heal(Self,Expensive)".to_owned(),
                engine_sim::MAX_FRAME_EFFECT_WORK / 63 + 1,
            )
            .collect::<Vec<_>>()
        } else {
            (0..=engine_sim::MAX_DERIVED_EVENTS)
                .map(|index| {
                    extra.push_str(&format!(
                        "[Counter:C{index}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"
                    ));
                    format!("Eff_AddCounter(Self,C{index},1)")
                })
                .collect()
        };
        let ini = format!(
            "[Counter:Trigger]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[ValueExpr:Heal]\nExpr=25\n{extra}\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Injury,Recover\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,40)\n\
[Event:Recover]\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_Heal(Self,Heal),{}\n",
            effects.join(",")
        );
        let compiled = compile_ini("heal-budget.ini", &ini).unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let trigger = compiled.symbols.counter("Trigger").unwrap();
        let checked = (!effect_budget).then(|| compiled.symbols.counter("C0").unwrap());
        let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
        sim.step(&[spawn(unit, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        assert_eq!(sim.health(entity), Some((60, 100)));
        let target = ScopeTarget::Entity(entity);
        sim.step(&[Command::AddCounter {
            target,
            counter: trigger,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(
            sim.health(entity),
            Some((60, 100)),
            "effect_budget={effect_budget}"
        );
        if let Some(counter) = checked {
            assert_eq!(sim.counter(target, counter), Some(0));
        }
        let kind = if effect_budget {
            DiagnosticKind::EffectWorkLimit
        } else {
            DiagnosticKind::EventLimit
        };
        assert!(
            sim.diagnostics().iter().any(|d| d.kind == kind),
            "effect_budget={effect_budget}"
        );
    }
}
