// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn independently_granted_drop_uses_a_real_projectile_without_a_shooter() {
    let ini = SCAN.replace(
        "Eff_RevealArea(TargetCell,1,3)",
        "Eff_EmitAt(TargetCell,Drop)",
    ) + "
[Entity:Drop]
Locomotor=Fall
Events=Impact
[Locomotor:Fall]
Mode=Ballistic
InitialAim=Full
SpeedPerTick=1
LaunchOffset=Vector3(0,0,6)
Lifetime=20
[Event:Impact]
Event=OnReachTarget
Effect=Eff_AddCounter(OwnerHouse,Hits,1),Eff_DestroyEntity(Self)
[Counter:Hits]
Scope=House
Min=0
Max=10
Initial=0";
    for invalid in ["0", "-1", "128.01"] {
        assert!(compile_ini("bad.ini", &ini.replace("0,0,6", &format!("0,0,{invalid}"))).is_err());
    }
    let (mut sim, s) = setup_raw(&ini);
    sim.step(&[issue(&s, 1, 1)]).unwrap();
    sim.step(&[select(1, 1, cast_id(&sim, 1))]).unwrap();
    let id = sim.entities().next().unwrap();
    assert_eq!(sim.entities().count(), 1);
    assert_eq!(sim.owner(id), Some(HouseId(1)));
    assert!(sim.projectile_altitude(id).unwrap() > SimFixed::from_int(0));
    for _ in 0..22 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 0);
    for (house, hits) in [(0, 0), (1, 1)] {
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(house)),
                s.counter("Hits").unwrap()
            ),
            Some(hits)
        );
    }
}
#[test]
fn global_gate_is_revalidated_between_same_tick_casts() {
    let ini =
        SCAN.replace(
            "StartCondition=",
            "SelectCondition=Cond_HasTag(Global,Busy,false)\nStartCondition=Cond_HasTag(Global,Busy,false),",
        )
        .replace(
            "Eff_RevealArea(TargetCell,1,3)",
            "Eff_EmitAt(TargetCell,Marker),Eff_SetTag(Global,Busy,true)",
        ) + "
[Tag:Busy]
[Entity:Marker]
OccupiesCell=no
Events=Start,End
[Event:Start]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,End,5)
[Event:End]
Event=OnCustomSignal(End)
Effect=Eff_SetTag(Global,Busy,false),Eff_DestroyEntity(Self)";
    for invalid in [
        "TargetCell,Marker,65,1,1",
        "TargetCell,Marker,2,0,1",
        "TargetCell,Marker,2,33,1",
        "TargetCell,Marker,1,2,17",
    ] {
        assert!(compile_ini("bounds.ini", &ini.replace("TargetCell,Marker", invalid)).is_err());
    }
    assert!(
        compile_ini(
            "lease.ini",
            &ini.replace("OccupiesCell=no", "OccupiesCell=yes")
        )
        .is_err()
    );
    let (mut sim, s) = setup_raw(&ini);
    sim.set_presentation_enabled(true);
    sim.step(&[issue(&s, 0, 0), issue(&s, 1, 1)]).unwrap();
    sim.step(&[
        select(0, 0, cast_id(&sim, 0)),
        select(1, 1, cast_id(&sim, 1)),
    ])
    .unwrap();
    assert_eq!(sim.entities().count(), 1);
    assert!(
        matches!(sim.presentation_events(),[engine_sim::PresentationEvent::Emitted{entity,template,..}] if Some(*template)==s.template("Marker") && sim.owner(*entity)==Some(HouseId(0)))
    );
    for (h, v) in [(0, 0), (1, 1)] {
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(h)), s.counter("Grant").unwrap()),
            Some(v)
        );
    }
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 0);
    assert!(!sim.has_tag(ScopeTarget::Global, s.tag("Busy").unwrap()));
    if sim
        .cast_sessions(AbilityCaster::House(HouseId(1)))
        .is_empty()
    {
        sim.step(&[issue(&s, 1, 1)]).unwrap();
    }
    let mut retry = select(1, 1, cast_id(&sim, 1));
    if let Command::SelectAbilityTarget { attempt, .. } = &mut retry {
        *attempt = sim.cast_sessions(AbilityCaster::House(HouseId(1)))[0].attempt;
    }
    sim.step(&[retry]).unwrap();
    assert_eq!(sim.entities().count(), 1);
}
