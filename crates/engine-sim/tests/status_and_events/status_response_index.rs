// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, Position, ScopeTarget, Sim};

#[test]
fn shared_damage_response_tracks_disable_resume_remove_and_slot_reuse() {
    let ini = "[Counter:Hit]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Off]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Gone]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Seen]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Condition:Enabled]\nOp=Cond_ValueLT(Counter(Self,Off),1)\n\
[Condition:Keep]\nOp=Cond_ValueLT(Counter(Self,Gone),1)\n\
[Status:One]\nDamageResponse=Hook\nDisableValidator=Enabled\nRemoveValidator=Keep\n\
[Status:Two]\nDamageResponse=Hook\nDisableValidator=Enabled\nRemoveValidator=Keep\n\
[Entity:Protected]\nVitality.MaxHP=100\nStatuses=One,Two\nEvents=Attack\n\
[Entity:Plain]\nVitality.MaxHP=100\nEvents=Attack\n\
[Event:Attack]\nEvent=OnCounterChanged(Hit)\nEffect=Eff_DealDamage(Self,1)\n\
[Event:Hook]\nEvent=OnPreTakeDamage\nEffect=Eff_AddCounter(Self,Seen,1)\n";
    let c = compile_ini("status-response-index.ini", ini).unwrap();
    let protected = c.symbols.template("Protected").unwrap();
    let plain = c.symbols.template("Plain").unwrap();
    let hit = c.symbols.counter("Hit").unwrap();
    let off = c.symbols.counter("Off").unwrap();
    let gone = c.symbols.counter("Gone").unwrap();
    let seen = c.symbols.counter("Seen").unwrap();
    let position = Position {
        x: SimFixed::from_bits(0),
        y: SimFixed::from_bits(0),
    };
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[Command::Spawn {
        template: protected,
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    let target = ScopeTarget::Entity(unit);
    let add = |counter, delta| Command::AddCounter {
        target,
        counter,
        delta,
    };
    sim.step(&[add(hit, 1)]).unwrap();
    assert_eq!(sim.counter(target, seen), Some(1)); // A shared hook runs once.
    sim.step(&[add(off, 1), add(hit, 1)]).unwrap();
    assert_eq!(sim.counter(target, seen), Some(1));
    sim.step(&[add(off, -1), add(hit, 1)]).unwrap();
    assert_eq!(sim.counter(target, seen), Some(2));
    sim.step(&[add(gone, 1), add(hit, 1)]).unwrap();
    assert_eq!(sim.counter(target, seen), Some(2));
    assert_eq!(sim.status_count(unit), Some(0));
    sim.step(&[
        Command::Despawn { entity: unit },
        Command::Spawn {
            template: plain,
            house: HouseId(0),
            position,
        },
    ])
    .unwrap();
    let reused = sim.entities().next().unwrap();
    assert_ne!(reused, unit);
    let target = ScopeTarget::Entity(reused);
    sim.step(&[Command::AddCounter {
        target,
        counter: hit,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.counter(target, seen), Some(0));
}
