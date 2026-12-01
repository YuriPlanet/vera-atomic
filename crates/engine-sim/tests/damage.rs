// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{IniLayer, TemplateId, compile_ini, compile_layers};
use engine_sim::{Command, HouseId, Position, ScopeTarget, Sim};

fn spawn(template: TemplateId) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    }
}

#[test]
fn uses_the_same_inherited_armor_response_for_damage_and_target_permissions() {
    let compiled = compile_ini(
        "armor.ini",
        "
[Armor:Base]
[Armor:Child]
Parent=Base
[Warhead:Round]
Verses=Base(50%,no,yes,yes)
[Entity:Unit]
Vitality.MaxHP=100
Vitality.Armor=Child
Events=Hit
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,40,Round)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let armor = compiled.rules.templates()[unit.0 as usize].armor;
    let response = compiled
        .rules
        .damage_response(Some(engine_schema::WarheadId(0)), armor);
    assert_eq!(response.factor, 1 << 31);
    assert!(!response.acquire);
    assert!(response.retaliate && response.force);
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    assert_eq!(sim.health(sim.entities().next().unwrap()), Some((80, 100)));
}

#[test]
fn lethal_hooks_can_prevent_death_and_death_rules_run_before_slot_reuse() {
    let compiled = compile_ini(
        "fatal.ini",
        "
[Tag:Dead]
[Counter:Trigger]
Scope=Entity
Min=0
Max=2
Initial=0
[Entity:Unit]
Vitality.MaxHP=80
Events=Hit,Save,Death
[Event:Hit]
Event=OnCounterChanged(Trigger)
Effect=Eff_DealDamage(Self,100)
[Event:Save]
Event=OnPreFatalDamage
Condition=Cond_CounterLT(Target,Trigger,2)
Effect=Eff_PreventDeath()
[Event:Death]
Event=OnDeath
Condition=Cond_CounterGTE(Self,Trigger,2)
Effect=Eff_SetTag(OwnerHouse,Dead,true)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let trigger = compiled.symbols.counter("Trigger").unwrap();
    let dead = compiled.symbols.tag("Dead").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    let entity = sim.entities().next().unwrap();
    let hit = Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: trigger,
        delta: 1,
    };
    sim.step(std::slice::from_ref(&hit)).unwrap();
    assert_eq!(sim.health(entity), Some((1, 80)));
    assert!(!sim.has_tag(ScopeTarget::House(HouseId(0)), dead));
    sim.step(&[hit]).unwrap();
    assert_eq!(sim.health(entity), None);
    assert!(sim.has_tag(ScopeTarget::House(HouseId(0)), dead));
    sim.step(&[spawn(unit)]).unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(entity, replacement);
    assert_eq!(sim.health(replacement), Some((80, 80)));
}

#[test]
fn golden_shield_absorbs_spillover_and_a_due_frame_hit_delays_recovery() {
    let compiled = compile_layers(&[
        IniLayer {
            name: "03_shield.ini",
            text: include_str!("../../engine-schema/tests/fixtures/rule_compiler/03_shield.ini"),
        },
        IniLayer {
            name: "script.ini",
            text: "
[Entity:Shield_Unit]
Events=Shield_Unit_ShieldAbsorb,Shield_Unit_ShieldRegen,InitialHit,LaterHit
[Counter:Trigger]
Scope=Entity
Min=0
Max=1
Initial=0
[Event:InitialHit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,350)
[Event:LaterHit]
Event=OnCounterChanged(Trigger)
Effect=Eff_DealDamage(Self,20)
",
        },
    ])
    .unwrap();
    let unit = compiled.symbols.template("Shield_Unit").unwrap();
    let shield = compiled.symbols.counter("Shield_Unit_Shield").unwrap();
    let trigger = compiled.symbols.counter("Trigger").unwrap();
    let mut sim = Sim::try_new(compiled.rules.clone(), 1)
        .unwrap_or_else(|error| panic!("{error:?}: {:?}", compiled.rules.templates()));
    sim.step(&[spawn(unit)]).unwrap();
    let entity = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(entity);
    assert_eq!(sim.counter(target, shield), Some(0));
    assert_eq!(sim.health(entity), Some((250, 300)));
    while sim.frame() < 90 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::AddCounter {
        target,
        counter: trigger,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.frame(), 91);
    assert_eq!(sim.counter(target, shield), Some(0));
    assert_eq!(sim.health(entity), Some((230, 300)));
    while sim.frame() < 181 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(target, shield), Some(10));
}
