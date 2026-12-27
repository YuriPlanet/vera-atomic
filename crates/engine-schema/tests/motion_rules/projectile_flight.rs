// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{InitialAim, compile_ini};

#[test]
fn ini_profiles_compile_into_typed_and_fingerprinted_rules() {
    let input = "[Locomotor:A]\nMode=Ballistic\nArc.Height=2\nArc.Frames=4\nScatter=0.25\n\
[Locomotor:B]\nMode=Ballistic\nGuidedSteer.Speed=50\nGuidedSteer.SteeringGain=0.125\nLifetime=30\n\
[Locomotor:C]\nMode=Ballistic\nVertical.Height=5\n\
[Locomotor:D]\nMode=Ballistic\nRaise.Height=3\n\
[Locomotor:E]\nMode=Ballistic\nGuided.Speed=50\nGuided.TurnSpeed=0.125\n";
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
    assert_eq!(profiles[1].steering_gain, 1_i64 << 29);
    assert_eq!(compiled.rules.locomotors[1].turn_speed, 0);
    assert_eq!(profiles[1].lifetime, Some(30));
    assert_eq!(profiles[2].homing_altitude, 5_i64 << 32);
    assert_eq!(profiles[3].homing_altitude, 3_i64 << 32);
    assert_eq!(profiles[2].initial_aim, InitialAim::Horizontal);
    assert_eq!(profiles[3].initial_aim, InitialAim::None);
    assert_eq!(profiles[3].launch_velocity, (0, 0, 255_i64 << 24));
    assert_eq!(compiled.rules.locomotors[4].turn_speed, 1_i64 << 29);
    assert_eq!(compiled.rules.locomotors[4].turn_step(), 8192);
    assert_eq!(profiles[4].steering_gain, 0);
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
        "Mode=Ballistic\nGuidedSteer.Speed=64\nGuidedSteer.SteeringGain=0",
        "Mode=Ballistic\nGuidedSteer.Speed=64\nGuidedSteer.SteeringGain=1.1",
        "Mode=Ballistic\nVertical.Height=0",
        "Mode=Ballistic\nRaise.Height=1025",
        "Mode=Ballistic\nScatter=-1",
        "Mode=Ballistic\nScatter=65",
        "Mode=Ballistic\nLifetime=0",
        "Mode=Ballistic\nSpeedPerTick=0.5\nReachTolerance=1",
        "Mode=Ballistic\nSpeedPerTick=0.5\nHoming=yes\nReachTolerance=1\nPassRadius=0.5",
        "Mode=Flight\nSpeedPerTick=0.5\nHoming=yes\nExpireOnTargetLoss=yes",
        "Mode=Flight\nSpeedPerTick=0.5\nTurnSpeed=0.6",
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
    for bad in [
        "Speed=32",
        "MinSpeed=1",
        "Acceleration=0.5",
        "Deceleration=0.5",
        "TurnRate=0.125",
        "AngularTurns=yes",
    ] {
        let errors =
            compile_ini("retired", &format!("[Locomotor:L]\nMode=Ballistic\n{bad}")).unwrap_err();
        assert!(
            errors.iter().any(|error| error.message.contains("retired")),
            "{bad}: {errors:?}"
        );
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
    for (preset, bare_prefix, args, fields) in [
        (
            "LinearMotion",
            "Linear",
            "Speed=25",
            "SpeedPerTick=0.390625\nInitialAim=Full",
        ),
        (
            "GuidedMotion",
            "Guided",
            "Speed=16,TurnSpeed=0.25",
            "SpeedPerTick=0.25\nInitialAim=Full\nHoming=yes\nTurnSpeed=0.25",
        ),
        (
            "GuidedSteeringMotion",
            "GuidedSteer",
            "Speed=16,SteeringGain=0.25",
            "SpeedPerTick=0.25\nInitialAim=Full\nHoming=yes\nSteeringGain=0.25",
        ),
        (
            "ArcMotion",
            "Arc",
            "Height=1,Frames=4",
            "InitialAim=Ballistic\nFlightTime=4\nGravity=0.5",
        ),
        (
            "VerticalMotion",
            "Vertical",
            "Height=2,Speed=32",
            "InitialAim=Horizontal\nSpeedPerTick=0.5\nLaunchVelocity=Vector3(0,0,0.5)\nHoming=yes\nHomingAltitude=2\nHomingDelay=1",
        ),
        (
            "RaiseMotion",
            "Raise",
            "Height=2,Speed=32",
            "InitialAim=None\nSpeedPerTick=0.5\nLaunchVelocity=Vector3(0,0,0.5)\nHoming=yes\nHomingAltitude=2\nHomingDelay=0",
        ),
    ] {
        let direct = compile(fields);
        let bare = args
            .split(',')
            .map(|arg| {
                let (name, value) = arg.split_once('=').unwrap();
                format!("{bare_prefix}.{name}={value}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        for form in [bare, format!("@Preset={preset}({args})")] {
            let expanded = compile(&form);
            assert_eq!(expanded.to_bytes(), direct.to_bytes(), "{form}");
            assert_eq!(expanded.fingerprint(), direct.fingerprint());
        }
    }
    for aim in ["yes", "no", "true", "false"] {
        assert!(
            compile_ini(
                "old",
                &format!("[Locomotor:L]\nMode=Ballistic\nInitialAim={aim}\nSpeedPerTick=0.390625")
            )
            .is_err()
        );
    }
}
