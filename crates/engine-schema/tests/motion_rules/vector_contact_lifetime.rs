// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{GroundContactPolicy, compile_ini, vrules};

#[test]
fn contact_lifetime_defaults_overrides_and_runtime_pack_round_trip() {
    let ini = "\
[Preset:Contact]\nHostKinds=Locomotor\nBindings=ContactBinding\n\
[PresetBinding:ContactBinding]\nSelect=Self\nField=GroundContact\nValue=HoverClamp\n\
[Locomotor:A]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\nLiftRate=1\n\
[Locomotor:B]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\nLiftRate=1\nGroundContact=LandToGrid\nLifetime=15\n\
[Locomotor:C]\nMode=Flight\n@Preset=Contact()\n\
[Locomotor:D]\nMode=Ballistic\n\
[Locomotor:E]\nMode=Flight\nArc.Height=1\nArc.Frames=4\n";
    let compiled = compile_ini("vector.ini", ini).unwrap();
    let motion = |i: usize| compiled.rules.locomotors[i].vector_motion.as_ref().unwrap();
    assert_eq!(motion(0).ground_contact, GroundContactPolicy::HoverClamp);
    assert_eq!(motion(0).lifetime, None);
    assert_eq!(motion(1).ground_contact, GroundContactPolicy::LandToGrid);
    assert_eq!(motion(1).lifetime, Some(15));
    assert_eq!(motion(2).ground_contact, GroundContactPolicy::HoverClamp);
    assert_eq!(motion(3).ground_contact, GroundContactPolicy::LandToGrid);
    assert_eq!(motion(3).lifetime, Some(3600));
    assert_eq!(motion(4).lifetime, None);
    let bytes = vrules::export_runtime_rules(&compiled, vrules::StripMode::All).unwrap();
    assert_eq!(
        vrules::read_runtime_rules(&bytes).unwrap().rules,
        compiled.rules
    );
}

#[test]
fn contact_and_lifetime_validate_mode_range_and_arc() {
    for fields in [
        "Mode=Ground\nGroundContact=HoverClamp",
        "Mode=Teleport\nGroundContact=LandToGrid",
        "Mode=Flight\nGroundContact=Unknown",
        "Mode=Flight\nLifetime=0",
        "Mode=Ballistic\nLifetime=65536",
        "Mode=Flight\nInitialAim=Ballistic\nFlightTime=4\nLifetime=3",
        "Mode=Flight\nArc.Height=1\nArc.Frames=4\nLifetime=3",
    ] {
        assert!(
            compile_ini("invalid.ini", &format!("[Locomotor:L]\n{fields}\n")).is_err(),
            "{fields}"
        );
    }
    assert!(
        compile_ini(
            "valid.ini",
            "[Locomotor:L]\nMode=Flight\nInitialAim=Ballistic\nFlightTime=4\n"
        )
        .is_ok()
    );
    let max_default = compile_ini(
        "default.ini",
        "[Locomotor:L]\nMode=Flight\nMinSpeedPerTick=1\n",
    )
    .unwrap();
    let bytes = vrules::export_runtime_rules(&max_default, vrules::StripMode::All).unwrap();
    assert_eq!(
        vrules::read_runtime_rules(&bytes).unwrap().rules,
        max_default.rules
    );
    assert!(
        compile_ini(
            "invalid.ini",
            "[Locomotor:L]\nMode=Flight\nMinSpeedPerTick=1.015625\n"
        )
        .is_err()
    );
}

#[test]
fn drift_and_lifetime_range_are_bounded_orthogonal_launch_options() {
    let ini = "[Locomotor:Free]\nMode=Ballistic\nSpeedPerTick=0.25\nInitialAim=None\nVelocitySpread=Vector3(0.25,0,64)\nDrift.Step=0.125\nDrift.Interval=2\nDrift.Chance=12.5%\nLifetime=200\nLifetimeMax=65535\n";
    let c = compile_ini("drift.ini", ini).unwrap();
    let motion = c.rules.locomotors[0].vector_motion.as_ref().unwrap();
    assert_eq!(motion.lifetime, Some(200));
    assert_eq!(motion.lifetime_max, Some(65535));
    assert_eq!(
        motion.launch.velocity_spread,
        Some((1 << 30, 0, 64_i64 << 32))
    );
    assert_eq!(
        motion.drift,
        Some(engine_schema::Drift {
            chance: 1 << 29,
            step: 1 << 29,
            interval: 2
        })
    );
    let bytes = vrules::export_runtime_rules(&c, vrules::StripMode::All).unwrap();
    assert_eq!(vrules::read_runtime_rules(&bytes).unwrap().rules, c.rules);
    for (from, to) in [
        ("0.25,0,64", "0,0,0"),
        ("0.25,0,64", "-0.1,0,0"),
        ("0.25,0,64", "0,0,65"),
        ("Interval=2", "Interval=0"),
        ("Step=0.125", "Step=0"),
        ("Step=0.125", "Step=0.251"),
        ("Chance=12.5%", "Chance=0"),
        ("Chance=12.5%", "Chance=101%"),
        ("Drift.Step=0.125", ""),
        ("Max=65535", "Max=200"),
        ("Max=65535", "Max=199"),
        ("Max=65535", "Max=65536"),
        ("Aim=None", "Aim=Full"),
        ("Aim=None", "Aim=None\nThrust=0.25"),
        ("Ballistic", "Flight"),
    ] {
        let bad = ini.replace(from, to);
        assert!(compile_ini("bad.ini", &bad).is_err(), "{bad}");
    }
}
