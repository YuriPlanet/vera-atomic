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
fn uses_inherited_armor_factor_for_damage() {
    let compiled = compile_ini(
        "armor.ini",
        "
[Armor:Base]
[Armor:Child]
Parent=Base
[Warhead:Round]
Verses=Base(50%)
[Entity:Unit]
Vitality.MaxHP=100
Vitality.Armor=Child
Events=Hit
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,40,Warhead=Round)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let armor = compiled.rules.templates()[unit.0 as usize].armor;
    assert_eq!(
        compiled
            .rules
            .armor_factor(Some(engine_schema::WarheadId(0)), armor),
        1 << 31
    );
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
Condition=Cond_ValueLT(Counter(Target,Trigger),2)
Effect=Eff_PreventDeath()
[Event:Death]
Event=OnDeath
Condition=Cond_ValueGTE(Counter(Self,Trigger),2)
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
            text: include_str!("../../../engine-schema/tests/fixtures/rule_compiler/03_shield.ini"),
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
fn budget_failure_respects_the_ordered_damage_transaction_boundary() {
    let count = engine_sim::MAX_DERIVED_EVENTS;
    let counters: String = (0..count)
        .map(|i| format!("[Counter:C{i}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..count)
        .map(|i| format!("Eff_AddCounter(Self,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    for ordered in [true, false] {
        let order = if ordered { "Order=0" } else { "" };
        let source = format!(
            r"
{counters}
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
Events=Hit,First,Overflow,Recover
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,5)
[Event:First]
Event=OnPreTakeDamage
Order=-1
Effect=Eff_SetDamage(1),Eff_AddCounter(Self,A,-4),Eff_SignalAfter(Self,Recover,1)
[Event:Overflow]
Event=OnPreTakeDamage
{order}
Effect={effects}
[Event:Recover]
Event=OnCustomSignal(Recover)
Effect=Eff_AddCounter(Self,B,-3)
"
        );
        let compiled = compile_ini("shield-budget.ini", &source).unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[spawn(unit)]).unwrap();
        let entity = sim.entities().next().unwrap();
        let expected_hp = if ordered { 95 } else { 99 };
        assert_eq!(sim.health(entity), Some((expected_hp, 100)));
        assert_eq!(
            sim.diagnostics()[0].kind,
            engine_sim::DiagnosticKind::EventLimit
        );
        sim.step(&[]).unwrap();
        let expected_counters = if ordered { [10, 10] } else { [6, 7] };
        for (name, expected) in ["A", "B"].into_iter().zip(expected_counters) {
            assert_eq!(
                sim.counter(
                    ScopeTarget::Entity(entity),
                    compiled.symbols.counter(name).unwrap()
                ),
                Some(expected)
            );
        }
    }
}

#[test]
fn signed_damage_heals_without_firepower_armor_damage_taken_or_damage_hooks() {
    let compiled = compile_ini(
        "signed-healing.ini",
        r"
[Armor:Immune]
[Warhead:Blocked]
Verses=Immune(0%)
[Counter:Prepare]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Restore]
Scope=Entity
Min=0
Max=2
Initial=0
[Counter:Damaged]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Vitality.Armor=Immune
Events=Hit,Prepare,Restore,RestoreMax,Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,70)
[Event:Prepare]
Event=OnCounterChanged(Prepare)
Effect=Eff_SetModifier(Self,Self,WeaponDamage,0),Eff_SetModifier(Self,Self,DamageTaken,0)
[Event:Restore]
Event=OnCounterChanged(Restore)
Condition=Cond_ValueLT(Counter(Self,Restore),2)
Effect=Eff_DealDamage(Self,Sub(0,20),Warhead=Blocked,Source=Self)
[Event:RestoreMax]
Event=OnCounterChanged(Restore)
Condition=Cond_ValueGTE(Counter(Self,Restore),2)
Effect=Eff_DealDamage(Self,-9223372036854775808,Warhead=Blocked)
[Event:Observe]
Event=OnPostTakeDamage
Effect=Eff_AddCounter(Self,Damaged,1)
",
    )
    .unwrap();
    let id = |name| compiled.symbols.counter(name).unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(compiled.symbols.template("Unit").unwrap())])
        .unwrap();
    let entity = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(entity);
    assert_eq!(sim.health(entity), Some((30, 100)));
    for (counter, expected) in [("Prepare", 30), ("Restore", 50), ("Restore", 100)] {
        sim.step(&[Command::AddCounter {
            target,
            counter: id(counter),
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.health(entity), Some((expected, 100)));
        assert_eq!(sim.counter(target, id("Damaged")), Some(1));
    }
}

#[test]
fn a_bucket_keeps_healing_separate_from_positive_damage() {
    let compiled = compile_ini(
        "signed-pair.ini",
        r"
[Counter:Damaged]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Observe
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,30),Eff_DealDamage(Self,-30)
[Event:Observe]
Event=OnPostTakeDamage
Effect=Eff_AddCounter(Self,Damaged,DamageContext.Final)
",
    )
    .unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let damaged = compiled.symbols.counter("Damaged").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(unit)]).unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((100, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(entity), damaged), Some(10));
}
