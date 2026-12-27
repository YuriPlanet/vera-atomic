// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{ModifierKind, compile_ini};
use engine_sim::{Command, HouseId, Position, RuleTraceEvent, ScopeTarget, Sim, TraceStatusChange};

fn position() -> Position {
    Position {
        x: SimFixed::from_bits(0),
        y: SimFixed::from_bits(0),
    }
}

const STATUS: &str = "[Counter:Off]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Remove]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Pulses]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Entity:Unit]\nStatuses=Slow\n\
[Status:Slow]\nModifiers=MoveSpeed(0.5)\nPeriod=2\nPulse=Pulse\nDisableValidator=Enabled\nRemoveValidator=Keep\n\
[Condition:Enabled]\nOp=Cond_ValueLT(Counter(Self,Off),1)\n\
[Condition:Keep]\nOp=Cond_ValueLT(Counter(Self,Remove),1)\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_AddCounter(Self,Pulses,1)\n";

#[test]
fn validator_pause_resume_restarts_period_and_remove_wins() {
    let c = compile_ini("status.ini", STATUS).unwrap();
    let template = c.symbols.template("Unit").unwrap();
    let off = c.symbols.counter("Off").unwrap();
    let remove = c.symbols.counter("Remove").unwrap();
    let pulses = c.symbols.counter("Pulses").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.set_rule_trace_enabled(true);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(unit);
    let traced = |sim: &Sim, change, has_validator| {
        assert!(
            sim.rule_trace()
                .iter()
                .any(|record| record.context.subject == Some(target)
                    && matches!(record.event, RuleTraceEvent::Status {
                change: actual, validator, ..
            } if actual == change && validator.is_some() == has_validator))
        );
    };
    assert_eq!(sim.status_count(unit), Some(1));
    assert_eq!(
        sim.modifier_factor(unit, ModifierKind::MoveSpeed),
        Some(1_i64 << 31)
    );
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(target, pulses), Some(1));
    traced(&sim, TraceStatusChange::Pulse, false);
    sim.step(&[Command::AddCounter {
        target,
        counter: off,
        delta: 1,
    }])
    .unwrap();
    traced(&sim, TraceStatusChange::Disabled, true);
    assert_eq!(
        sim.modifier_factor(unit, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(target, pulses), Some(1));
    sim.step(&[Command::AddCounter {
        target,
        counter: off,
        delta: -1,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(target, pulses), Some(1));
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(target, pulses), Some(2));
    sim.step(&[
        Command::AddCounter {
            target,
            counter: off,
            delta: 1,
        },
        Command::AddCounter {
            target,
            counter: remove,
            delta: 1,
        },
    ])
    .unwrap();
    traced(&sim, TraceStatusChange::Removed, true);
    sim.step(&[
        Command::AddCounter {
            target,
            counter: off,
            delta: -1,
        },
        Command::AddCounter {
            target,
            counter: remove,
            delta: -1,
        },
    ])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(target, pulses), Some(2));
    assert_eq!(sim.status_count(unit), Some(0));
    assert_eq!(
        sim.modifier_factor(unit, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
}

#[test]
fn same_bucket_remove_wins_and_slot_reuse_has_no_status() {
    let ini = "[Counter:Control]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
[Entity:Unit]\nEvents=A,B\n[Status:Slow]\nModifiers=MoveSpeed(0.5)\n\
[Event:A]\nEvent=OnCounterChanged(Control)\nEffect=Eff_ApplyStatus(Self,Slow)\n\
[Event:B]\nEvent=OnCounterChanged(Control)\nEffect=Eff_RemoveStatus(Self,Slow)\n";
    let c = compile_ini("status-writes.ini", ini).unwrap();
    let template = c.symbols.template("Unit").unwrap();
    let control = c.symbols.counter("Control").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    assert_eq!(sim.status_count(old), Some(0));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: control,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(
        sim.modifier_factor(old, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
    sim.step(&[
        Command::Despawn { entity: old },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(),
        },
    ])
    .unwrap();
    let new = sim.entities().next().unwrap();
    assert_ne!(old, new);
    assert_eq!(sim.status_count(old), None);
    assert_eq!(sim.status_count(new), Some(0));
    assert_eq!(sim.modifier_factor(old, ModifierKind::MoveSpeed), None);
    assert_eq!(
        sim.modifier_factor(new, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
}

#[test]
fn damage_response_is_synchronous_and_requires_an_active_mount() {
    let ini = "[Counter:Hit]\nScope=Entity\nMin=0\nMax=5\nInitial=0\n\
[Counter:Off]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Shield]\nScope=Entity\nMin=0\nMax=15\nInitial=15\n\
[Entity:Protected]\nVitality.MaxHP=100\nStatuses=Barrier\nEvents=Attack\n\
[Entity:Unprotected]\nVitality.MaxHP=100\nEvents=Attack\n\
[Status:Barrier]\nDamageResponse=Response\nDisableValidator=Enabled\n\
[Condition:Enabled]\nOp=Cond_ValueLT(Counter(Self,Off),1)\n\
[Event:Attack]\nEvent=OnCounterChanged(Hit)\nEffect=Eff_DealDamage(Self,10)\n\
[Event:Response]\nEvent=OnPreTakeDamage\nOrder=0\nEffect=Eff_SetDamage(Sub(DamageContext.Final,Min(DamageContext.Final,Counter(Self,Shield)))),Eff_AddCounter(Self,Shield,Sub(0,Min(DamageContext.Final,Counter(Self,Shield))))\n";
    let c = compile_ini("status-response.ini", ini).unwrap();
    let protected = c.symbols.template("Protected").unwrap();
    let unprotected = c.symbols.template("Unprotected").unwrap();
    let hit = c.symbols.counter("Hit").unwrap();
    let off = c.symbols.counter("Off").unwrap();
    let shield = c.symbols.counter("Shield").unwrap();
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[
        Command::Spawn {
            template: protected,
            house: HouseId(0),
            position: position(),
        },
        Command::Spawn {
            template: unprotected,
            house: HouseId(0),
            position: position(),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    let a = ScopeTarget::Entity(units[0]);
    let b = ScopeTarget::Entity(units[1]);
    sim.step(&[
        Command::AddCounter {
            target: a,
            counter: hit,
            delta: 1,
        },
        Command::AddCounter {
            target: b,
            counter: hit,
            delta: 1,
        },
    ])
    .unwrap();
    assert_eq!(sim.health(units[0]), Some((100, 100)));
    assert_eq!(sim.counter(a, shield), Some(5));
    assert_eq!(sim.health(units[1]), Some((90, 100)));
    assert_eq!(sim.counter(b, shield), Some(15));
    sim.step(&[
        Command::AddCounter {
            target: a,
            counter: off,
            delta: 1,
        },
        Command::AddCounter {
            target: a,
            counter: hit,
            delta: 1,
        },
    ])
    .unwrap();
    assert_eq!(sim.health(units[0]), Some((90, 100)));
    assert_eq!(sim.counter(a, shield), Some(5));
}

#[test]
fn repeated_mounts_are_unique_and_lifecycle_hashes_replay() {
    let ini = "[Entity:Unit]\nStatuses=Slow\nEvents=A,B\n\
[Status:Slow]\nModifiers=MoveSpeed(0.5)\n\
[Event:A]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Slow)\n\
[Event:B]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Slow)\n";
    let compiled = compile_ini("status-hash.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let mut a = Sim::new(compiled.rules.clone(), 1);
    let mut b = Sim::new(compiled.rules, 1);
    let spawn = || Command::Spawn {
        template,
        house: HouseId(0),
        position: position(),
    };
    a.step(&[spawn()]).unwrap();
    b.step(&[spawn()]).unwrap();
    let old_a = a.entities().next().unwrap();
    let old_b = b.entities().next().unwrap();
    assert_eq!(a.status_count(old_a), Some(1));
    assert_eq!(a.state_hash(), b.state_hash());
    a.step(&[Command::Despawn { entity: old_a }, spawn()])
        .unwrap();
    b.step(&[Command::Despawn { entity: old_b }, spawn()])
        .unwrap();
    let new_a = a.entities().next().unwrap();
    assert_ne!(old_a, new_a);
    assert_eq!(a.status_count(old_a), None);
    assert_eq!(a.status_count(new_a), Some(1));
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn unsupported_status_is_validated_only_when_reachable() {
    let ini = "[Entity:Unit]\n[Status:Scan]\nPeriod=1\nPulse=Pulse\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_SearchArea(Self,Area,Leaf)\n\
[SearchArea:Area]\nRadius=1\n[Effect:Leaf]\nOp=Eff_DestroyEntity(Target)\n";
    let unattached = compile_ini("unused-status.ini", ini).unwrap();
    assert!(Sim::try_new(unattached.rules, 1).is_ok());
    let mounted = compile_ini(
        "mounted-status.ini",
        &ini.replace("[Entity:Unit]", "[Entity:Unit]\nStatuses=Scan"),
    )
    .unwrap();
    let error = Sim::try_new(mounted.rules, 1).err().unwrap();
    assert!(
        error
            .unsupported_operations
            .contains(&engine_sim::RuntimeUnsupported::Status(
                engine_schema::StatusId(0)
            ))
    );
}

fn status_timer_ini(dynamic: bool, response: bool, bound: bool, operation: &str) -> String {
    let mut events = Vec::new();
    if dynamic {
        events.push("Apply");
    }
    if bound {
        events.push("Receiver");
    }
    let mount = if dynamic { "" } else { "Statuses=Mode\n" };
    let status = if response {
        "DamageResponse=StatusEvent\n"
    } else {
        "Period=2\nPulse=StatusEvent\n"
    };
    let event = if response {
        "OnPreTakeDamage"
    } else {
        "OnCustomSignal(StatusEvent)"
    };
    format!(
        "[Counter:Received]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nVitality.MaxHP=100\n{mount}Events={}\n\
[Status:Mode]\n{status}\
[Event:StatusEvent]\nEvent={event}\nEffect={operation}\n\
[Event:Apply]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Mode)\n\
[Event:Receiver]\nEvent=OnCustomSignal(Receiver)\nEffect=Eff_AddCounter(Self,Received,1)\n\
[Condition:Yes]\nOp=Cond_Always\n",
        events.join(",")
    )
}

#[test]
fn standalone_status_timer_operations_require_a_receiver_on_every_possible_template() {
    for dynamic in [false, true] {
        for response in [false, true] {
            for operation in [
                "Eff_SignalAfter(Self,Receiver,1)",
                "Eff_SignalAfterIf(Self,Receiver,1,Yes)",
                "Eff_ResetTimer(Self,Receiver,1)",
                "Eff_CancelTimer(Self,Receiver)",
                "Eff_AddTimerDuration(Self,Receiver,1)",
            ] {
                let ini = status_timer_ini(dynamic, response, false, operation);
                let compiled = compile_ini("unbound-status-timer.ini", &ini).unwrap();
                let error = Sim::try_new(compiled.rules, 1).err().unwrap();
                assert!(
                    error
                        .unsupported_operations
                        .contains(&engine_sim::RuntimeUnsupported::Status(
                            engine_schema::StatusId(0)
                        )),
                    "dynamic={dynamic}, response={response}, operation={operation}"
                );
            }
        }
    }
    let ini = status_timer_ini(true, false, true, "Eff_SignalAfter(Self,Receiver,1)");
    let partially_bound = format!("{ini}\n[Entity:Other]\n");
    let compiled = compile_ini("partially-bound-status-timer.ini", &partially_bound).unwrap();
    let error = Sim::try_new(compiled.rules, 1).err().unwrap();
    assert!(
        error
            .unsupported_operations
            .contains(&engine_sim::RuntimeUnsupported::Status(
                engine_schema::StatusId(0)
            ))
    );
}

#[test]
fn standalone_status_timer_executes_with_a_bound_receiver() {
    for dynamic in [false, true] {
        let ini = status_timer_ini(dynamic, false, true, "Eff_SignalAfter(Self,Receiver,1)");
        let compiled = compile_ini("bound-status-timer.ini", &ini).unwrap();
        let template = compiled.symbols.template("Unit").unwrap();
        let counter = compiled.symbols.counter("Received").unwrap();
        let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: position(),
        }])
        .unwrap();
        let unit = sim.entities().next().unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::Entity(unit), counter), Some(1));
    }
}

#[test]
fn removing_an_unmounted_status_does_not_require_its_runtime_capabilities() {
    let ini = "[Entity:Unit]\nEvents=Remove\n\
[Event:Remove]\nEvent=OnSpawn\nEffect=Eff_RemoveStatus(Self,Scan)\n\
[Status:Scan]\nPeriod=1\nPulse=Pulse\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_SearchArea(Self,Area,Leaf)\n\
[SearchArea:Area]\nRadius=1\n[Effect:Leaf]\nOp=Eff_DestroyEntity(Target)\n";
    let compiled = compile_ini("remove-unmounted-status.ini", ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: position(),
    }])
    .unwrap();
    assert_eq!(sim.status_count(sim.entities().next().unwrap()), Some(0));
}

#[test]
fn statically_mounted_status_timer_ignores_unrelated_templates() {
    let ini = status_timer_ini(false, false, true, "Eff_SignalAfter(Self,Receiver,1)");
    let ini = format!("{ini}\n[Entity:Other]\n");
    let compiled = compile_ini("static-status-owner.ini", &ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let counter = compiled.symbols.counter("Received").unwrap();
    let mut sim = Sim::try_new(compiled.rules, 1).unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), counter), Some(1));
}

#[test]
fn follow_transform_preserves_expiration_and_pulse_without_copying_unrelated_statuses() {
    for inplace in [false, true] {
        for mounted in [false, true] {
            let policy = if inplace { ",Inherit=InPlace" } else { "" };
            let mount = if mounted { "Statuses=Carry" } else { "" };
            let ini = format!(
                "[Counter:Switch]
Scope=Entity
Min=0
Max=2
Initial=0
[Counter:Hits]
Scope=House
Min=0
Max=100
Initial=0
[Entity:A]
Statuses=Carry,Other
Events=Swap
Counters=Switch
[Entity:B]
{mount}
Events=Back
Counters=Switch
[Event:Swap]
Event=OnCounterChanged(Switch)
Effect=Eff_TransformEntity(Self,B{policy})
[Event:Back]
Event=OnCounterChanged(Switch)
Effect=Eff_TransformEntity(Self,A{policy})
[Status:Other]
Duration=32
[Status:Carry]
Duration=7
FollowTransform=yes
Modifiers=DamageTaken(0)
Period=3
Pulse=Tick
[Event:Tick]
Event=OnCustomSignal(Tick)
Effect=Eff_AddCounter(OwnerHouse,Hits,1)
"
            );
            let (mut sim, symbols) = crate::test_support::setup(&ini);
            let status = engine_schema::StatusId(
                symbols
                    .iter()
                    .find(|x| x.kind == engine_schema::RuleKind::Status && x.name == "Carry")
                    .unwrap()
                    .id,
            );
            let house = HouseId(0);
            let spawn = |name| Command::Spawn {
                template: symbols.template(name).unwrap(),
                house,
                position: crate::test_support::position(3, 3),
            };
            sim.step(&[spawn("A")]).unwrap();
            let mut entity = sim.entities().next().unwrap();
            let step = |entity| Command::AddCounter {
                target: ScopeTarget::Entity(entity),
                counter: symbols.counter("Switch").unwrap(),
                delta: 1,
            };
            assert_eq!(sim.observe_status_remaining(entity, status), Some((7, 7)));
            for elapsed in 1..=8 {
                if [2, 5].contains(&elapsed) {
                    let old = entity;
                    sim.step(&[step(old)]).unwrap();
                    entity = sim.entities().next().unwrap();
                    let name = if elapsed == 2 { "B" } else { "A" };
                    assert_eq!(
                        sim.template(entity),
                        symbols.template(name),
                        "{:?}",
                        sim.diagnostics()
                    );
                    assert_eq!(old == entity, inplace);
                    if !inplace {
                        assert_eq!(sim.observe_status_remaining(old, status), None);
                        assert_eq!(
                            sim.status_count(entity),
                            Some(if elapsed == 2 { 1 } else { 2 })
                        );
                    }
                } else {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.observe_status_remaining(entity, status),
                    (elapsed < 7).then(|| (7 - elapsed, 7))
                );
                assert_eq!(
                    sim.counter(ScopeTarget::House(house), symbols.counter("Hits").unwrap()),
                    Some(elapsed as i64 / 3)
                );
            }
            assert_eq!(
                sim.modifier_factor(entity, ModifierKind::DamageTaken),
                Some(1_i64 << 32)
            );
        }
    }
}
