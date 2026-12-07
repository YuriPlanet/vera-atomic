// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, Position, ScopeTarget, Sim};

#[test]
fn simultaneous_status_pulses_share_prestate_and_record_each_signal_once() {
    for (first, second) in [("First", "Second"), ("Zulu", "Alpha")] {
        let ini = format!(
            "[Tag:Flag]\n[Tag:SignalSeen]\n[Tag:TooMany]\n[Tag:Unwanted]\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Unit]\nStatuses=One,Two,Duplicate,Observer\n\
[Status:One]\nPeriod=1\nPulse={first}\n\
[Status:Two]\nPeriod=1\nPulse={second}\n\
[Status:Duplicate]\nPeriod=1\nPulse={first}\n\
[Status:Observer]\nPeriod=1\nPulse=Observe\n\
[Event:Signal]\nEvent=OnCustomSignal(Signal)\nEffect=Eff_SetTag(Self,Unwanted,true)\n\
[Event:{first}]\nEvent=OnCustomSignal(Signal)\n\
Condition=Cond_TriggeredTimesGTE(Self,Signal,1)\n\
Effect=Eff_SetTag(Self,Flag,true),Eff_SetTag(Self,SignalSeen,true),Eff_AddCounter(Self,Hits,1)\n\
[Event:{second}]\nEvent=OnCustomSignal(Signal)\n\
Condition=Cond_HasTag(Self,Flag,false)\n\
Effect=Eff_SetTag(Self,Flag,false),Eff_AddCounter(Self,Hits,1)\n\
[Event:Observe]\nEvent=OnCustomSignal(Signal)\n\
Condition=Cond_TriggeredTimesGTE(Self,Signal,2)\nEffect=Eff_SetTag(Self,TooMany,true)\n"
        );
        let c = compile_ini("status-pulse-bucket.ini", &ini).unwrap();
        let unit = c.symbols.template("Unit").unwrap();
        let flag = c.symbols.tag("Flag").unwrap();
        let seen = c.symbols.tag("SignalSeen").unwrap();
        let too_many = c.symbols.tag("TooMany").unwrap();
        let unwanted = c.symbols.tag("Unwanted").unwrap();
        let hits = c.symbols.counter("Hits").unwrap();
        let mut sim = Sim::try_new(c.rules, 1).unwrap();
        sim.step(&[Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        let target = ScopeTarget::Entity(entity);
        sim.step(&[]).unwrap();
        assert_eq!(sim.counter(target, hits), Some(2), "{first}/{second}");
        assert!(!sim.has_tag(target, flag), "{first}/{second}");
        assert!(sim.has_tag(target, seen), "{first}/{second}");
        assert!(!sim.has_tag(target, too_many), "{first}/{second}");
        assert!(!sim.has_tag(target, unwanted), "{first}/{second}");
        assert!(sim.diagnostics().is_empty());
    }
}
