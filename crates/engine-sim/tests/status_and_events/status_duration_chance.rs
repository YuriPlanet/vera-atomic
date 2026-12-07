// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{CounterId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, Position, ScopeTarget, Sim};

const DURATIONS: &str = include_str!("../fixtures/status-duration.ini");
const ODDS: &str = r"
[Entity:Unit]
Events=Choose,Always,Never
[Counter:Rolled]
Scope=Entity
Min=0
Max=500
Initial=0
[Counter:Guaranteed]
Scope=Entity
Min=0
Max=500
Initial=0
[Counter:Impossible]
Scope=Entity
Min=0
Max=500
Initial=0
[Event:Choose]
Event=OnPeriodicTick(2)
Condition=Cond_Chance(50%,59)
Effect=Eff_AddCounter(Self,Rolled,1)
[Event:Always]
Event=OnPeriodicTick(2)
Condition=Cond_Chance(100%,59)
Effect=Eff_AddCounter(Self,Guaranteed,1)
[Event:Never]
Event=OnPeriodicTick(2)
Condition=Cond_Chance(0%,59)
Effect=Eff_AddCounter(Self,Impossible,1)
";

fn spawn(template: engine_schema::TemplateId) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn counter(sim: &Sim, entity: EntityId, id: CounterId) -> i64 {
    sim.counter(ScopeTarget::Entity(entity), id).unwrap()
}

fn increment(entity: EntityId, counter: CounterId) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter,
        delta: 1,
    }
}

#[test]
fn duration_refreshes_without_a_pulse_on_the_expiration_frame() {
    let c = compile_ini("duration.ini", DURATIONS).unwrap();
    let pulses = c.symbols.counter("Pulses").unwrap();
    let expirations = c.symbols.counter("Expirations").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(c.symbols.template("Wearer").unwrap())])
        .unwrap();
    let wearer = sim.entities().next().unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[increment(wearer, c.symbols.counter("Renew").unwrap())])
        .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(counter(&sim, wearer, pulses), 3);
    assert_eq!(counter(&sim, wearer, expirations), 0);
    sim.step(&[]).unwrap();
    assert_eq!(counter(&sim, wearer, pulses), 4);
    sim.step(&[]).unwrap();
    assert_eq!(sim.status_count(wearer), Some(0));
    assert_eq!(counter(&sim, wearer, expirations), 1);
    assert_eq!(counter(&sim, wearer, pulses), 4);
    sim.step(&[]).unwrap();
    assert_eq!(counter(&sim, wearer, expirations), 1);
}

#[test]
fn removing_or_reusing_a_status_handle_disarms_its_previous_deadline() {
    let c = compile_ini("duration.ini", DURATIONS).unwrap();
    let template = c.symbols.template("Wearer").unwrap();
    let expirations = c.symbols.counter("Expirations").unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[spawn(template)]).unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[increment(old, c.symbols.counter("Discard").unwrap())])
        .unwrap();
    assert_eq!(sim.status_count(old), Some(0));
    assert_eq!(counter(&sim, old, expirations), 0);
    sim.step(&[Command::Despawn { entity: old }, spawn(template)])
        .unwrap();
    let wearer = sim.entities().next().unwrap();
    assert_ne!(old, wearer);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.status_count(wearer), Some(1));
    assert_eq!(counter(&sim, wearer, expirations), 0);
    sim.step(&[]).unwrap();
    assert_eq!(counter(&sim, wearer, expirations), 1);
    assert_eq!(sim.status_count(wearer), Some(0));
}

#[test]
fn probability_is_frame_stable_under_tracing_and_event_renaming() {
    let c = compile_ini("chance.ini", ODDS).unwrap();
    let renamed = compile_ini("renamed.ini", &ODDS.replace("Choose", "A_Renamed")).unwrap();
    let mut plain = Sim::try_new(c.rules.clone(), 1).unwrap();
    let mut traced = Sim::try_new(c.rules, 1).unwrap();
    let mut alternate = Sim::try_new(renamed.rules, 1).unwrap();
    traced.set_rule_trace_enabled(true);
    let initial = [spawn(c.symbols.template("Unit").unwrap())];
    for sim in [&mut plain, &mut traced, &mut alternate] {
        sim.step(&initial).unwrap();
    }
    let entity = plain.entities().next().unwrap();
    let rolled = c.symbols.counter("Rolled").unwrap();
    for _ in 0..400 {
        for sim in [&mut plain, &mut traced, &mut alternate] {
            sim.step(&[]).unwrap();
            assert!(sim.diagnostics().is_empty());
        }
        assert_eq!(plain.state_hash(), traced.state_hash());
        assert_eq!(
            counter(&plain, entity, rolled),
            counter(&alternate, entity, rolled)
        );
    }
    assert!((60..140).contains(&counter(&plain, entity, rolled)));
    assert_eq!(
        counter(&plain, entity, c.symbols.counter("Guaranteed").unwrap()),
        200
    );
    assert_eq!(
        counter(&plain, entity, c.symbols.counter("Impossible").unwrap()),
        0
    );
}
