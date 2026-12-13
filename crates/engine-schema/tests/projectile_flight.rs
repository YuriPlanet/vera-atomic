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
    assert!(profiles[1].tracking.enabled());
    assert_eq!(
        profiles[1].turn_rate,
        engine_schema::VectorTurn::Gain(1_i64 << 29)
    );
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
        "Mode=Ballistic\nSpeed=32\nReachTolerance=1",
        "Mode=Ballistic\nSpeed=32\nHoming=yes\nReachTolerance=1\nPassRadius=0.5",
        "Mode=Flight\nSpeed=32\nHoming=yes\nExpireOnTargetLoss=yes",
        "Mode=Flight\nSpeed=32\nAngularTurns=yes\nTurnRate=0.6",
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
fn retired_and_inapplicable_motion_fields_are_errors() {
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

#[test]
fn all_motion_aliases_and_calls_match_native_fields_and_fingerprints() {
    let compile = |body: &str| {
        compile_ini(
            "motion",
            &format!("[Locomotor:Shell]\nMode=Ballistic\n{body}"),
        )
        .unwrap()
        .rules
    };
    for (preset, args, fields) in [
        ("Linear", "Speed=25", "Speed=25\nInitialAim=Full"),
        (
            "Guided",
            "Speed=16,TurnRate=0.25",
            "Speed=16\nInitialAim=Full\nHoming=yes\nTurnRate=0.25",
        ),
        (
            "Arc",
            "Height=1,Frames=4",
            "InitialAim=Ballistic\nFlightTime=4\nGravity=0.5",
        ),
        (
            "Vertical",
            "Height=2,Speed=32",
            "InitialAim=Horizontal\nSpeed=32\nLaunchVelocity=Vector3(0,0,0.5)\nHoming=yes\nHomingAltitude=2\nHomingDelay=1",
        ),
        (
            "Raise",
            "Height=2,Speed=32",
            "InitialAim=None\nSpeed=32\nLaunchVelocity=Vector3(0,0,0.5)\nHoming=yes\nHomingAltitude=2\nHomingDelay=0",
        ),
    ] {
        let direct = compile(fields);
        let bare = args
            .split(',')
            .map(|arg| format!("{preset}.{arg}"))
            .collect::<Vec<_>>()
            .join("\n");
        for form in [bare, format!("@Preset={preset}Motion({args})")] {
            let expanded = compile(&form);
            assert_eq!(expanded.to_bytes(), direct.to_bytes(), "{form}");
            assert_eq!(expanded.fingerprint(), direct.fingerprint());
        }
    }
    for aim in ["yes", "no", "true", "false"] {
        assert!(
            compile_ini(
                "old",
                &format!("[Locomotor:L]\nMode=Ballistic\nInitialAim={aim}\nSpeed=25")
            )
            .is_err()
        );
    }
}
