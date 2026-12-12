// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{InitialAim, compile_ini};

#[test]
fn ini_profiles_compile_into_typed_and_fingerprinted_rules() {
    let input = "[Locomotor:A]\nMode=Ballistic\nArc.Height=2\nArc.Frames=4\nScatter=0.25\n\
[Locomotor:B]\nMode=Ballistic\nGuided.Speed=50\nGuided.TurnRate=0.125\nLifetime=30\n\
[Locomotor:C]\nMode=Ballistic\nVertical.Height=5\n\
[Locomotor:D]\nMode=Ballistic\nRaise.Height=3\n";
    let compiled = compile_ini("profiles.ini", input).unwrap();
    let profiles: Vec<_> = compiled
        .rules
        .locomotors
        .iter()
        .map(|x| x.vector_motion.as_ref().unwrap())
        .collect();
    assert!(profiles[0].initial_aim == engine_schema::InitialAim::Ballistic);
    assert_eq!(profiles[0].gravity, 1_i64 << 32);
    assert_eq!(profiles[0].flight_time, 4);
    assert_eq!(profiles[0].scatter, 1_i64 << 30);
    assert!(profiles[1].homing);
    assert_eq!(profiles[1].turn_rate, 1_i64 << 29);
    assert_eq!(profiles[1].lifetime, Some(30));
    assert_eq!(profiles[2].homing_altitude, 5_i64 << 32);
    assert_eq!(profiles[3].homing_altitude, 3_i64 << 32);
    assert_eq!(profiles[2].initial_aim, InitialAim::Horizontal);
    assert_eq!(profiles[3].initial_aim, InitialAim::None);
    assert_eq!(profiles[3].launch_velocity, (0, 0, 1_i64 << 32));
    let changed = compile_ini("profiles.ini", &input.replace("Height=2", "Height=3")).unwrap();
    assert_ne!(compiled.rules.fingerprint(), changed.rules.fingerprint());
}

#[test]
fn ini_rejects_unsupported_combinations_and_ranges() {
    for fields in [
        "Mode=Ground\nArc.Height=1\nArc.Frames=4",
        "Mode=Ballistic\nTrajectory=Unknown",
        "Mode=Ballistic\nTrajectory=Arc\nHeight=1",
        "Mode=Ballistic\nArc.Height=1\nArc.Frames=4\nArc.Speed=1",
        "Mode=Ballistic\nArc.Height=1\nArc.Frames=4\nLifetime=3",
        "Mode=Ballistic\nGuided.Speed=64\nGuided.TurnRate=0",
        "Mode=Ballistic\nGuided.Speed=64\nGuided.TurnRate=1.1",
        "Mode=Ballistic\nVertical.Height=0",
        "Mode=Ballistic\nRaise.Height=1025",
        "Mode=Ballistic\nScatter=-1",
        "Mode=Ballistic\nScatter=65",
        "Mode=Ballistic\nLifetime=0",
        "Mode=Ballistic\nInitialAim=Full\nHeight=1",
    ] {
        let input = format!("[Locomotor:L]\n{fields}\n");
        assert!(
            compile_ini("invalid.ini", &input).is_err(),
            "accepted {fields}"
        );
    }
}

#[test]
fn warhead_rejects_removed_splash_geometry_keys() {
    for field in [
        "CellSpread=2",
        "PercentAtMax=0.5",
        "SplashShape=Sphere",
        "SplashLayer=Air",
        "SplashSurfaceId=7",
    ] {
        let errors = compile_ini("warhead.ini", &format!("[Warhead:X]\n{field}\n")).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains("unknown key")),
            "{field}: {errors:?}"
        );
    }
}

#[test]
fn arc_bindings_compile_to_the_same_fixed_fields() {
    let get = |tail: &str| {
        compile_ini("x", &format!("[Locomotor:Shell]\nMode=Ballistic\n{tail}"))
            .unwrap()
            .rules
            .to_bytes()
    };
    let direct = get("InitialAim=Ballistic\nFlightTime=4\nGravity=0.5");
    for tail in [
        "Arc.Height=1\nArc.Frames=4",
        "@Preset=ArcMotion(Height=1,Frames=4)",
    ] {
        assert_eq!(direct, get(tail));
    }
    for bad in [
        "BallisticAim=yes",
        "Trajectory=Linear",
        "Height=1",
        "FlightTime=5",
    ] {
        assert!(compile_ini("bad", &format!("[Locomotor:L]\nMode=Ballistic\n{bad}")).is_err());
    }
    for bad in [
        "CornerArc=TwoCellArc",
        "CarryOverResidual=no",
        "CornerArcRadius=0.5",
    ] {
        assert!(compile_ini("bad", &format!("[Locomotor:L]\nMode=Ground\n{bad}")).is_err());
    }
}
