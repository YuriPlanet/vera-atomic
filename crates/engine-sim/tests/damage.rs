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
fn destruction_from_any_damage_hook_stops_the_hit_at_that_generation() {
    for hook in [
        "OnPreTakeDamage",
        "OnPreFatalDamage",
        "OnPostTakeDamage",
        "OnDeath",
    ] {
        let ini = format!(
            "[Counter:Hit]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
             [Entity:Victim]\nVitality.MaxHP=100\nEvents=Attack,Remove\n\
             [Entity:Replacement]\nVitality.MaxHP=77\n\
             [Event:Attack]\nEvent=OnCounterChanged(Hit)\nEffect=Eff_DealDamage(Self,100)\n\
             [Event:Remove]\nEvent={hook}\nEffect=Cleanup\n\
             [Effect:Cleanup]\nSet=Destroy\n\
             [Effect:Destroy]\nOp=Eff_DestroyEntity(Target)\n",
        );
        let program = compile_ini("destroy-in-hit.ini", &ini).unwrap();
        let mut sim = Sim::new(program.rules, 1);
        sim.step(&[spawn(program.symbols.template("Victim").unwrap())])
            .unwrap();
        let victim = sim.entities().next().unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(victim),
            counter: program.symbols.counter("Hit").unwrap(),
            delta: 1,
        }])
        .unwrap();
        assert!(!sim.is_alive(victim), "{hook}");
        assert_eq!(sim.entities().count(), 0, "{hook}");
        sim.step(&[spawn(program.symbols.template("Replacement").unwrap())])
            .unwrap();
        let replacement = sim.entities().next().unwrap();
        assert_ne!(replacement, victim, "{hook}");
        assert_eq!(sim.health(replacement), Some((77, 77)), "{hook}");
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

#[test]
fn damage_phases_keep_the_command_root_budget() {
    let count = engine_sim::MAX_DERIVED_EVENTS;
    let counters: String = (0..count)
        .map(|i| format!("[Counter:C{i}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..count)
        .map(|i| format!("Eff_AddCounter(Self,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "{counters}[Entity:Unit]\nVitality.MaxHP=100\nEvents=Hit,Pre\n[Event:Hit]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,1)\n[Event:Pre]\nEvent=OnPreTakeDamage\nEffect={effects}\n"
    );
    let compiled = compile_ini("budget.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let first = compiled.symbols.counter("C0").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((99, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), first), Some(0));
    assert_eq!(
        sim.diagnostics()[0].kind,
        engine_sim::DiagnosticKind::EventLimit
    );
}

#[test]
fn later_frame_fuse_preserves_an_accepted_earlier_hit() {
    let compiled = compile_ini(
        "fuse.ini",
        "
[Counter:C]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Victim]
Vitality.MaxHP=100
Events=Hit
[Entity:Overflow]
Events=Tick
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,10)
[Event:Tick]
Event=OnSpawn
Effect=Eff_AddCounter(Self,C,1)
",
    )
    .unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let overflow = compiled.symbols.template("Overflow").unwrap();
    let mut inputs = vec![spawn(victim)];
    inputs.extend(std::iter::repeat_n(
        spawn(overflow),
        engine_sim::MAX_FRAME_DERIVED_EVENTS,
    ));
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&inputs).unwrap();
    let victim = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(victim))
        .unwrap();
    assert_eq!(sim.health(victim), Some((90, 100)));
    assert_eq!(
        sim.diagnostics()[0].kind,
        engine_sim::DiagnosticKind::FrameEventLimit
    );
}

#[test]
fn competing_interceptions_diagnose_without_implicit_counter_priority() {
    let compiled = compile_ini(
        "shield.ini",
        "
[Counter:A]
Scope=Entity
Min=0
Max=10
Initial=10
[Counter:B]
Scope=Entity
Min=0
Max=10
Initial=10
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Intercept
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,5)
[Event:Intercept]
Event=OnPreTakeDamage
Effect=Eff_InterceptDamageToCounter(Self,A),Eff_InterceptDamageToCounter(Self,B)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((95, 100)));
    for name in ["A", "B"] {
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(entity),
                compiled.symbols.counter(name).unwrap()
            ),
            Some(10)
        );
    }
    assert_eq!(
        sim.diagnostics()[0].kind,
        engine_sim::DiagnosticKind::AmbiguousInterception
    );
}
