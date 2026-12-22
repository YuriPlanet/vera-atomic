// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 A2: native INI motion semantics and mode restrictions.
use engine_schema::compile_ini;

fn ok(mode: &str, fields: &str) -> engine_schema::Rules {
    compile_ini("a2.ini", &format!("[Locomotor:L]\nMode={mode}\n{fields}\n"))
        .unwrap_or_else(|errors| panic!("{mode}: {fields}\n{errors:?}"))
        .rules
}

fn err(mode: &str, fields: &str) -> Vec<engine_schema::Diagnostic> {
    match compile_ini("a2.ini", &format!("[Locomotor:L]\nMode={mode}\n{fields}\n")) {
        Ok(_) => panic!("accepted {mode}: {fields}"),
        Err(errors) => errors,
    }
}

#[test]
fn native_motion_keys_use_explicit_units_and_retire_old_spellings() {
    for (mode, fields) in [
        (
            "Ground",
            "SpeedPerTick=0.09375\nAccelFraction=0.25\nBrakeFraction=0.5\nTurnSpeed=0.01953125",
        ),
        (
            "Flight",
            "SpeedPerTick=0.21875\nMinSpeedPerTick=0.021875\nThrust=0.02\nTurnSpeed=0.01171875",
        ),
        ("Ballistic", "SpeedPerTick=0.5\nSteeringGain=0.125"),
        ("Teleport", "Surfaces=Ground|Water\nNavClearance=2"),
    ] {
        ok(mode, fields);
    }
    for (mode, fields) in [
        ("Ground", "Speed=6"),
        ("Ground", "MinSpeed=1"),
        ("Ground", "Acceleration=0.25"),
        ("Ground", "Deceleration=0.25"),
        ("Ground", "TurnRate=5"),
        ("Flight", "AngularTurns=yes\nTurnRate=0.125"),
        ("Flight", "AngularTurns=no"),
        ("Ballistic", "Speed=25"),
    ] {
        let errors = err(mode, fields);
        assert!(
            errors.iter().any(|e| e.message.contains("retired")),
            "{mode}: {fields}: {errors:?}"
        );
    }
}

#[test]
fn mode_specific_motion_fields_are_restricted_to_their_readers() {
    for (mode, fields) in [
        ("Teleport", "SpeedPerTick=1"),
        ("Teleport", "MinSpeedPerTick=0"),
        ("Teleport", "TurnSpeed=0.25"),
        ("Teleport", "SteeringGain=0.5"),
        ("Teleport", "SpeedByLand=Road(1)"),
        ("Teleport", "AccelFraction=0.25"),
        ("Teleport", "Thrust=0.25"),
        ("Ground", "SteeringGain=0"),
        ("Ground", "Thrust=0.25"),
        ("Ground", "MinSpeedPerTick=0.5"),
        ("Flight", "AccelFraction=0.25"),
        ("Flight", "BrakeFraction=0.25"),
        ("Flight", "SpeedByLand=Road(1)"),
        ("Flight", "Surfaces=Air"),
        ("Flight", "NavClearance=2"),
        ("Ballistic", "SpeedByLand=Road(1)"),
        ("Ballistic", "Surfaces=Air"),
        ("Ballistic", "NavClearance=2"),
        ("Flight", "TurnSpeed=0.25\nSteeringGain=0.125"),
        ("Flight", "TurnSpeed=0.501"),
        ("Ground", "TurnSpeed=0.501"),
        ("Ground", "AccelFraction=1.01"),
        ("Ground", "BrakeFraction=1.01"),
        ("Flight", "SteeringGain=1.01"),
        ("Ground", "SpeedPerTick=0"),
        ("Ground", "SpeedPerTick=1.5626"),
        ("Flight", "SpeedPerTick=0.21875\nMinSpeedPerTick=0.25"),
        ("Flight", "MinSpeedPerTick=1.01"),
    ] {
        err(mode, fields);
    }
    ok("Ground", "SpeedPerTick=1.5625");
    ok("Ground", "AccelFraction=0\nBrakeFraction=0");
    ok("Ground", "TurnSpeed=0");
    ok("Ground", "TurnSpeed=0.5");
    ok("Flight", "TurnSpeed=0.0000152587890625");
    ok("Flight", "TurnSpeed=0.5");
    ok("Flight", "SteeringGain=0");
    ok("Flight", "SteeringGain=1");
    ok("Flight", "MinSpeedPerTick=1");
    ok(
        "Ground",
        "Surfaces=Ground|Water\nNavClearance=2\nSpeedByLand=Road(1.5)",
    );
}

#[test]
fn guided_preset_turn_inputs_keep_angular_and_gain_units_separate() {
    let angular = compile_ini(
        "a2.ini",
        "[Locomotor:L]\nMode=Ballistic\n@Preset=GuidedMotion(Speed=32,TurnSpeed=0.125)\n",
    )
    .unwrap()
    .rules;
    let angular = &angular.locomotors[0];
    assert_eq!(angular.speed_per_tick, Some(1_i64 << 31));
    assert_eq!(angular.turn_speed, 1_i64 << 29);
    assert_eq!(angular.turn_step(), 8192);
    assert_eq!(
        angular.vector_motion.as_ref().unwrap().steering_gain,
        0,
        "turn input must not become a gain"
    );

    for fields in [
        "@Preset=GuidedSteeringMotion(Speed=32,SteeringGain=0.125)",
        "GuidedSteer.Speed=32\nGuidedSteer.SteeringGain=0.125",
    ] {
        let rules = compile_ini(
            "a2.ini",
            &format!("[Locomotor:L]\nMode=Ballistic\n{fields}\n"),
        )
        .unwrap_or_else(|errors| panic!("{fields}\n{errors:?}"))
        .rules;
        let gain = &rules.locomotors[0];
        assert_eq!(gain.speed_per_tick, Some(1_i64 << 31), "{fields}");
        assert_eq!(gain.turn_speed, 0, "{fields}");
        assert_eq!(gain.turn_step(), 0, "{fields}");
        assert_eq!(
            gain.vector_motion.as_ref().unwrap().steering_gain,
            1_i64 << 29,
            "{fields}: a gain of 0.125 must stay a gain, never a 45 degree step"
        );
    }
}
