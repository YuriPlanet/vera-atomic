// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    EventOp, compile_ini,
    vrules::{StripMode, export_runtime_rules, read_runtime_rules},
};
const SAMPLE: &str = r#"
[Entity:A]
Abilities=Tap
[SearchArea:Near]
Radius=2
[Ability:Tap]
TriggerMode=Active
SearchArea=Near
Effects=Eff_Heal(Target,3)
Sustain.Area=Near
Sustain.Period=3
[Event:Feed]
Event=OnSustain(Tap)
Global=yes
Effect=Eff_Heal(Target,2),Eff_Heal(Source,1)
"#;
#[test]
fn channel_is_typed_and_retained_under_both_strip_modes() {
    let c = compile_ini("test.ini", SAMPLE).unwrap();
    let channel = c.rules.abilities[0].activation.sustain.unwrap();
    assert_eq!(channel.period, 3);
    assert_eq!(channel.key, None);
    assert_eq!(
        c.rules.events[0].event,
        EventOp::Sustain(c.symbols.ability("Tap").unwrap())
    );
    for strip in [StripMode::All, StripMode::Bindings] {
        let bytes = export_runtime_rules(&c, strip).unwrap();
        assert_eq!(read_runtime_rules(&bytes).unwrap().rules, c.rules);
    }
}
#[test]
fn reject_unbound_unreachable_or_ambiguous_channels() {
    for source in [
        SAMPLE.replace("SearchArea=Near", ""),
        SAMPLE.replace("Sustain.Area=Near", ""),
        SAMPLE.replace("Sustain.Area=Near", "Sustain.Area=Far"),
        SAMPLE.replace("Sustain.Period=3", "Sustain.Period=0"),
        SAMPLE.replace("Sustain.Period=3", "Sustain.Key=Tap"),
        SAMPLE.replace("Sustain.Period=3", "Burst=2\nBurstDelay=1"),
        SAMPLE.replace("Global=yes", ""),
        SAMPLE.replace("Sustain.Area=Near\nSustain.Period=3", ""),
        SAMPLE.replace("OnSustain(Tap)", "OnFire"),
        SAMPLE.replace("Eff_Heal(Source,1)", "Eff_Heal(PreviousOwner,1)"),
    ] {
        assert!(compile_ini("bad.ini", &source).is_err(), "{source}");
    }
}
