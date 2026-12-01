// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, Position, ScopeTarget, Sim};

#[test]
fn simultaneous_delayed_signals_keep_caster_house_after_death_and_share_prestate() {
    for (first, second) in [("A", "Z"), ("Z", "A")] {
        let ini = format!(
            r"
[Tag:Gate]
[Tag:Marked]
[Counter:Reward]
Scope=House
Min=0
Max=10
Initial=0
[Entity:First]
Events=StartFirst
[Entity:Second]
Events=StartSecond
[Entity:Replacement]
[Event:StartFirst]
Event=OnSpawn
Effect=Eff_SignalAfter(Global,{first},3)
[Event:StartSecond]
Event=OnSpawn
Effect=Eff_SignalAfter(Global,{second},3)
[Event:{first}]
Global=yes
Event=OnCustomSignal({first})
Effect=Eff_SetTag(Global,Gate,true),Eff_AddCounter(CasterHouse,Reward,1),Eff_SetTag(Source,Marked,true)
[Event:{second}]
Global=yes
Event=OnCustomSignal({second})
Condition=Cond_HasTag(Global,Gate,false)
Effect=Eff_AddCounter(CasterHouse,Reward,1),Eff_SetTag(Source,Marked,true)
"
        );
        let compiled = compile_ini("delayed-caster.ini", &ini).unwrap();
        let first_template = compiled.symbols.template("First").unwrap();
        let second_template = compiled.symbols.template("Second").unwrap();
        let replacement = compiled.symbols.template("Replacement").unwrap();
        let reward = compiled.symbols.counter("Reward").unwrap();
        let marked = compiled.symbols.tag("Marked").unwrap();
        let mut sim = Sim::new(compiled.rules, 2);
        let position = Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        };
        sim.step(&[
            Command::Spawn {
                template: first_template,
                house: HouseId(0),
                position,
            },
            Command::Spawn {
                template: second_template,
                house: HouseId(1),
                position,
            },
        ])
        .unwrap();
        let old: Vec<_> = sim.entities().collect();
        sim.step(&[
            Command::Despawn { entity: old[0] },
            Command::Despawn { entity: old[1] },
            Command::Spawn {
                template: replacement,
                house: HouseId(1),
                position,
            },
        ])
        .unwrap();
        let new_entity = sim.entities().next().unwrap();
        sim.step(&[]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), reward), Some(1));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), reward), Some(1));
        assert!(!sim.has_tag(ScopeTarget::Entity(new_entity), marked));
    }
}
