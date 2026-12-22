// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Layer, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..20)
                .map(|x| {
                    (
                        CellCoord { x, y: 2 },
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

fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini(
        "status-presets.ini",
        &format!(
            "{}\n{input}",
            include_str!("../../../engine-schema/tests/fixtures/test-mechanics-presets.ini")
        ),
    )
    .unwrap();
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map()).unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, x: i32, house: u32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((2_i64 << 32) + (1_i64 << 31)),
        },
    }
}

fn by_template(sim: &Sim, symbols: &Symbols, name: &str) -> engine_sim::EntityId {
    let template = symbols.template(name).unwrap();
    sim.entities()
        .find(|&entity| sim.template(entity) == Some(template))
        .unwrap()
}

fn point_defense(config: &str, vital: bool) -> String {
    let fixture = include_str!("../fixtures/search-area-intercept.ini").replace("\r\n", "\n");
    let fixture = fixture
        .replace("Events=Intercept", config)
        .replace("SpeedPerTick=1", "SpeedPerTick=0.125");
    if vital {
        fixture.replace("[Entity:Bolt]\n", "[Entity:Bolt]\nVitality.MaxHP=100\n")
    } else {
        fixture
    }
}

#[test]
fn point_defense_compat_and_explicit_preset_compile_and_intercept_the_same_flights() {
    for vital in [false, true] {
        let explicit = point_defense("@Preset=PointDefense(Range=4,Period=15)", vital);
        let compat = point_defense("Interceptor.Range=4", vital);
        let a = compile_ini("explicit.ini", &explicit).unwrap();
        let b = compile_ini("compat.ini", &compat).unwrap();
        assert_eq!(a.rules, b.rules);
        for input in [&explicit, &compat] {
            let (mut sim, symbols) = setup(input);
            sim.step(&[
                spawn(&symbols, "Launcher", 2, 0),
                spawn(&symbols, "DecoyLauncher", 1, 0),
                spawn(&symbols, "Target", 12, 1),
                spawn(&symbols, "Target", 13, 0),
                spawn(&symbols, "Defender", 4, 1),
                spawn(&symbols, "Launcher", 5, 1),
            ])
            .unwrap();
            let bolt_def = symbols.template("Bolt").unwrap();
            let find_bolt = |house| {
                sim.entities()
                    .find(|&id| sim.template(id) == Some(bolt_def) && sim.owner(id) == Some(house))
                    .unwrap()
            };
            let bolt = find_bolt(HouseId(0));
            let friendly_bolt = find_bolt(HouseId(1));
            let decoy = by_template(&sim, &symbols, "Decoy");
            assert_eq!(sim.health(bolt).is_some(), vital);
            assert_eq!(sim.spatial_pose(bolt).unwrap().layer, Layer::Air);
            assert!(sim.health(decoy).is_none());
            for _ in 0..14 {
                sim.step(&[]).unwrap();
            }
            assert!(sim.is_alive(bolt), "period must delay interception");
            sim.step(&[]).unwrap();
            assert!(
                !sim.is_alive(bolt),
                "tagged enemy projectile survives pulse"
            );
            assert!(sim.is_alive(decoy), "untagged projectile was intercepted");
            assert!(
                sim.is_alive(friendly_bolt),
                "friendly projectile was intercepted"
            );
            assert!(sim.diagnostics().is_empty());
        }
    }
}

fn shield_ini(period: u32) -> String {
    format!(
        "[Armor:ShieldArmor]\n[Warhead:Hit]\nVerses=ShieldArmor(0.5)\n\
[Counter:Trigger]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nVitality.MaxHP=300\n@Preset=ArmoredShield(Max=40,Armor=ShieldArmor,Cap=30,Penetration=0.25,Period={period},Recovery=10)\nEvents=Hit\n\
[Event:Hit]\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_DealDamage(Self,80,Warhead=Hit)\n"
    )
}

#[test]
fn armored_shield_applies_cap_penetration_armor_and_spills_when_exhausted() {
    let (mut sim, symbols) = setup(&shield_ini(100));
    let shield = symbols.counter("Unit_ArmoredShieldCharge").unwrap();
    let trigger = symbols.counter("Trigger").unwrap();
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = by_template(&sim, &symbols, "Unit");
    let target = ScopeTarget::Entity(unit);
    assert_eq!(sim.counter(target, shield), Some(40));
    for (charge, hp) in [(25, 250), (10, 200), (0, 140)] {
        sim.step(&[Command::AddCounter {
            target,
            counter: trigger,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.counter(target, shield), Some(charge));
        assert_eq!(sim.health(unit), Some((hp, 300)));
    }
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn armored_shield_recovers_a_flat_amount_on_periodic_pulses_up_to_max() {
    let (mut sim, symbols) = setup(&shield_ini(3));
    let shield = symbols.counter("Unit_ArmoredShieldCharge").unwrap();
    let trigger = symbols.counter("Trigger").unwrap();
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = by_template(&sim, &symbols, "Unit");
    let target = ScopeTarget::Entity(unit);
    sim.step(&[Command::AddCounter {
        target,
        counter: trigger,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.counter(target, shield), Some(25));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(target, shield), Some(25));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(target, shield), Some(35));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(target, shield), Some(40));
    assert_eq!(sim.health(unit), Some((250, 300)));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn armored_shield_due_recovery_observes_damage_from_the_same_frame() {
    let (mut sim, symbols) = setup(&shield_ini(1));
    let shield = symbols.counter("Unit_ArmoredShieldCharge").unwrap();
    let trigger = symbols.counter("Trigger").unwrap();
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = by_template(&sim, &symbols, "Unit");
    let target = ScopeTarget::Entity(unit);
    sim.step(&[Command::AddCounter {
        target,
        counter: trigger,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.health(unit), Some((250, 300)));
    assert_eq!(sim.counter(target, shield), Some(35));
}

fn combat_ini(shooter_preset: &str, victim_preset: &str) -> String {
    format!(
        "[Tag:EnemyTarget]\n[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Fire\nEvents=Injury\n{shooter_preset}\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=EnemyTarget\n{victim_preset}\n\
[SearchArea:GunAcquisition]\nRadius=8\n\
[Filter:Enemies]\nAllowRelation=Enemy\nRequireTags=EnemyTarget\n\
[Ability:Fire]\nSearchArea=GunAcquisition\nTargetFilter=Enemies\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,20)\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,40)\n"
    )
}

#[test]
fn lifesteal_heals_the_damage_source_and_reflect_damages_the_attacker() {
    for (shooter_preset, victim_preset, delta) in [
        ("@Preset=LifeSteal(Rate=0.5)", "", 10),
        ("", "@Preset=ReflectDamage(Rate=0.5)", -10),
    ] {
        let (mut sim, symbols) = setup(&combat_ini(shooter_preset, victim_preset));
        sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
        let shooter = by_template(&sim, &symbols, "Shooter");
        let before = sim.health(shooter).unwrap().0;
        assert!(before <= 90);
        sim.step(&[spawn(&symbols, "Victim", 3, 1)]).unwrap();
        let victim = by_template(&sim, &symbols, "Victim");
        assert_eq!(sim.health(victim), Some((80, 100)));
        assert_eq!(sim.health(shooter), Some((before + delta, 100)));
        assert!(sim.diagnostics().is_empty());
    }
}

#[test]
fn lifesteal_uses_actual_loss_without_scaling_through_the_damage_pipeline() {
    let ini = combat_ini("@Preset=LifeSteal(Rate=0.5)\nStatuses=Resistant", "")
        + "\n[Status:Resistant]\nModifiers=DamageTaken(0.5)\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
    let shooter = by_template(&sim, &symbols, "Shooter");
    let before = sim.health(shooter).unwrap().0;
    sim.step(&[spawn(&symbols, "Victim", 3, 1)]).unwrap();
    let victim = by_template(&sim, &symbols, "Victim");
    assert_eq!(sim.health(victim), Some((80, 100)));
    assert_eq!(sim.health(shooter), Some((before + 10, 100)));
}

#[test]
fn lethal_reflection_credits_the_reflector_house() {
    let ini = combat_ini("", "@Preset=ReflectDamage(Rate=0.5)")
        .replace("Eff_DealDamage(Self,40)", "Eff_DealDamage(Self,90)")
        + "\n[Counter:Kills]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
           [Event:Award]\nGlobal=yes\nEvent=OnDeath\nEffect=Eff_AddCounter(CasterHouse,Kills,1)\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
    let shooter = by_template(&sim, &symbols, "Shooter");
    sim.step(&[spawn(&symbols, "Victim", 3, 1)]).unwrap();
    assert!(!sim.is_alive(shooter));
    let kills = symbols.counter("Kills").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), kills), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), kills), Some(1));
}

#[test]
fn heal_merges_in_a_bucket_caps_and_does_not_invoke_damage_hooks() {
    for (first, second) in [("AHeal", "ZHeal"), ("ZHeal", "AHeal")] {
        let ini = format!(
            "[Counter:Trigger]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[ValueExpr:Amount]\nExpr=30\n[ValueExpr:Negative]\nExpr=-100\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Injury,Count,{first},{second}\n\
[Event:Injury]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,40)\n\
[Event:Count]\nEvent=OnPostTakeDamage\nEffect=Eff_AddCounter(Self,Hits,1)\n\
[Event:{first}]\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_Heal(Self,Amount),Eff_Heal(Self,Negative)\n\
[Event:{second}]\nEvent=OnCounterChanged(Trigger)\nEffect=Eff_Heal(Self,Amount)\n"
        );
        let (mut sim, symbols) = setup(&ini);
        sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
        let unit = by_template(&sim, &symbols, "Unit");
        let target = ScopeTarget::Entity(unit);
        assert_eq!(sim.health(unit), Some((60, 100)));
        sim.step(&[Command::AddCounter {
            target,
            counter: symbols.counter("Trigger").unwrap(),
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.health(unit), Some((100, 100)));
        assert_eq!(
            sim.counter(target, symbols.counter("Hits").unwrap()),
            Some(1)
        );
    }
}

#[test]
fn post_deal_fires_for_full_health_attacker() {
    let ini = combat_ini("Events=Injury,Dealt", "")
        .replace("Events=Injury\nEvents=Injury,Dealt", "Events=Injury,Dealt")
        .replace("Eff_DealDamage(Self,40)", "Eff_DealDamage(Self,0)")
        + "\n[Counter:Dealt]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
           [Event:Dealt]\nEvent=OnPostDealDamage\nEffect=Eff_AddCounter(Self,Dealt,1)\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
    let shooter = by_template(&sim, &symbols, "Shooter");
    let target = ScopeTarget::Entity(shooter);
    assert_eq!(
        sim.counter(target, symbols.counter("Dealt").unwrap()),
        Some(0)
    );
    sim.step(&[spawn(&symbols, "Victim", 3, 1)]).unwrap();
    assert_eq!(
        sim.counter(target, symbols.counter("Dealt").unwrap()),
        Some(1)
    );
    assert_eq!(sim.health(shooter), Some((100, 100)));
}

#[test]
fn lethal_hit_runs_post_take_then_post_deal_then_death_with_actual_loss() {
    let ini = combat_ini(
        "@Preset=LifeSteal(Rate=0.5)\nEvents=Injury,Dealt",
        "Events=Taken,Death",
    )
    .replace(
        "Events=Injury\n@Preset=LifeSteal(Rate=0.5)\nEvents=Injury,Dealt",
        "Events=Injury,Dealt\n@Preset=LifeSteal(Rate=0.5)",
    )
    .replace(
        "[Entity:Victim]\nVitality.MaxHP=100",
        "[Entity:Victim]\nVitality.MaxHP=15",
    ) + "\n[Tag:Taken]\n[Tag:Dealt]\n[Tag:Observed]\n\
           [Event:Taken]\nEvent=OnPostTakeDamage\nEffect=Eff_SetTag(Self,Taken,true)\n\
           [Event:Dealt]\nEvent=OnPostDealDamage\nCondition=Cond_HasTag(Target,Taken)\nEffect=Eff_SetTag(Target,Dealt,true)\n\
           [Event:Death]\nEvent=OnDeath\nCondition=Cond_HasTag(Self,Dealt)\nEffect=Eff_SetTag(Global,Observed,true)\n";
    let (mut sim, symbols) = setup(&ini);
    sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
    let shooter = by_template(&sim, &symbols, "Shooter");
    let before = sim.health(shooter).unwrap().0;
    sim.step(&[spawn(&symbols, "Victim", 3, 1)]).unwrap();
    assert_eq!(sim.health(shooter), Some((before + 7, 100)));
    assert!(sim.has_tag(ScopeTarget::Global, symbols.tag("Observed").unwrap()));
}

#[test]
fn a_pre_fatal_heal_updates_the_health_seen_by_hit_settlement() {
    let ini = "\
[Counter:Trigger]
Scope=Entity
Min=0
Max=1
Initial=0
[ValueExpr:Healing]
Expr=20
[Tag:Saved]
[Entity:Unit]
Vitality.MaxHP=100
Events=Injury,Strike,Recover
[Event:Injury]
Event=OnSpawn
Effect=Eff_DealDamage(Self,70)
[Event:Strike]
Event=OnCounterChanged(Trigger)
Effect=Eff_DealDamage(Self,40)
[Event:Recover]
Event=OnPreFatalDamage
Effect=Eff_Heal(Self,Healing),Eff_SetTag(Self,Saved,true)
";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let unit = by_template(&sim, &symbols, "Unit");
    assert_eq!(sim.health(unit), Some((30, 100)));
    let target = ScopeTarget::Entity(unit);
    sim.step(&[Command::AddCounter {
        target,
        counter: symbols.counter("Trigger").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.health(unit), Some((10, 100)));
    assert!(sim.has_tag(target, symbols.tag("Saved").unwrap()));
}
