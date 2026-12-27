// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::EntityId;

const LINK: &str = r#"
[Counter:Bank]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Score]
Scope=Entity
Min=0
Max=100
Initial=0
[Counter:Shots]
Scope=Entity
Min=0
Max=100
Initial=0
[Entity:Emitter]
Abilities=Connect
Counters=Score,Shots
Events=Shot
[Entity:Receiver]
Vitality.MaxHP=100
Counters=Score,Shots
[Event:Shot]
Event=OnFire
Effect=Eff_AddCounter(Self,Shots,1)
[SearchArea:Start]
Radius=6
[SearchArea:Hold]
Radius=4
[Ability:Connect]
TriggerMode=Active
SearchArea=Start
Cooldown=8
Sustain.Area=Hold
Sustain.Period=2
Cost=Bank(5)
CostMode=PayOnCast
Effects=Eff_AddCounter(Target,Shots,1)
[Event:Each]
Global=yes
Event=OnSustain(Connect)
Effect=Eff_AddCounter(Target,Score,1),Eff_AddCounter(Source,Score,1)
"#;

fn setup() -> (Sim, engine_schema::Symbols, [EntityId; 3]) {
    let (mut sim, s) = setup_sample(LINK);
    sim.step(&[
        spawn_at(&s, "Emitter", 0, 0),
        spawn_at(&s, "Emitter", 0, 1),
        spawn_at(&s, "Receiver", 1, 3),
    ])
    .unwrap();
    let ids = sim.entities().collect::<Vec<_>>().try_into().unwrap();
    (sim, s, ids)
}
fn fire(shooter: EntityId, target: EntityId) -> Command {
    Command::ForceAttack {
        house: HouseId(0),
        entities: vec![shooter],
        target: AbilityTarget::Entity(target),
    }
}
fn score(s: &Sim, symbols: &engine_schema::Symbols, actor: EntityId) -> i64 {
    s.counter(
        ScopeTarget::Entity(actor),
        symbols.counter("Score").unwrap(),
    )
    .unwrap()
}

#[test]
fn one_commit_pays_once_and_pulses_outlast_reload() {
    let (mut sim, s, [a, _, victim]) = setup();
    let bank = s.counter("Bank").unwrap();
    let link = s.ability("Connect").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: a.into(),
        ability: link,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), bank), Some(100));
    sim.step(&[fire(a, victim)]).unwrap();
    assert_eq!(
        sim.sustained_target(Some(HouseId(0)), a),
        Some((link, victim))
    );
    assert_eq!(sim.sustained_target(Some(HouseId(31)), a), None);
    for elapsed in 1..=16 {
        sim.step(&[]).unwrap();
        assert_eq!(score(&sim, &s, victim), elapsed / 2);
    }
    for e in [a, victim] {
        assert_eq!(
            sim.counter(ScopeTarget::Entity(e), s.counter("Shots").unwrap()),
            Some(1)
        );
    }
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![a],
    }])
    .unwrap();
    assert_eq!(sim.sustained_target(None, a), None);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), bank), Some(95));
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(score(&sim, &s, victim), 8);
}

#[test]
fn earliest_survivor_receives_credit_and_reused_slots_cannot_take_the_link() {
    let (mut sim, s, [a, b, victim]) = setup();
    sim.step(&[fire(b, victim)]).unwrap();
    sim.step(&[fire(a, victim)]).unwrap();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(score(&sim, &s, b), 2);
    assert_eq!(score(&sim, &s, a), 0);
    sim.step(&[
        Command::Despawn { entity: b },
        spawn_at(&s, "Emitter", 0, 1),
    ])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(score(&sim, &s, a), 1);
    sim.step(&[
        Command::Despawn { entity: victim },
        spawn_at(&s, "Receiver", 1, 3),
    ])
    .unwrap();
    assert_eq!(sim.sustained_target(None, a), None);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(score(&sim, &s, a), 1);
}

#[test]
fn hold_can_have_a_different_range_without_new_fire_or_refund() {
    let (mut sim, s) = setup_sample(LINK);
    sim.step(&[
        spawn_at(&s, "Emitter", 0, 0),
        spawn_at(&s, "Receiver", 1, 5),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[fire(ids[0], ids[1])]).unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), s.counter("Bank").unwrap()),
        Some(95)
    );
    assert_eq!(score(&sim, &s, ids[1]), 0);
    assert!(sim.cast_sessions(ids[0]).is_empty());
}
