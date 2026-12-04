// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{LocomotorMode, compile_ini};

fn compile(
    mode: &str,
    fields: &str,
) -> Result<engine_schema::Rules, Vec<engine_schema::Diagnostic>> {
    compile_ini(
        "ground.ini",
        &format!("[Locomotor:L]\nMode={mode}\n{fields}\n"),
    )
    .map(|compiled| compiled.rules)
}

#[test]
fn aliases_compile_to_one_profile_and_encoding() {
    let expected = compile("Ground", "").unwrap();
    for alias in ["GroundTrack", "GroundWheel", "Infantry"] {
        let rules = compile(alias, "").unwrap();
        assert_eq!(rules.locomotors[0].mode, Some(LocomotorMode::Ground));
        assert_eq!(rules.to_bytes(), expected.to_bytes());
    }
}

#[test]
fn ground_turn_fields_compile_and_validate() {
    let defaults = compile("Ground", "").unwrap();
    let l = &defaults.locomotors[0];
    assert_eq!(l.move_while_turning_angle, 0);
    assert_eq!(l.corner_speed_factor, 1_i64 << 32);
    assert!(l.carry_over_residual);
    for (degrees, angle) in [
        ("0", 0),
        ("0.5", 91),
        ("45", 8192),
        ("60", 10923),
        ("180", 32768),
    ] {
        let rules = compile(
            "Ground",
            &format!(
                "MoveWhileTurningAngle={degrees}\nCornerSpeedFactor=0.75\nCarryOverResidual=false"
            ),
        )
        .unwrap();
        assert_eq!(rules.locomotors[0].move_while_turning_angle, angle);
        assert_eq!(rules.locomotors[0].corner_speed_factor, 3_i64 << 30);
        assert!(!rules.locomotors[0].carry_over_residual);
    }
    for field in [
        "MoveWhileTurningAngle=-1",
        "MoveWhileTurningAngle=181",
        "CornerSpeedFactor=0",
        "CornerSpeedFactor=1.01",
        "CarryOverResidual=maybe",
    ] {
        assert!(compile("Ground", field).is_err(), "{field}");
    }
    assert!(compile("Flight", "MoveWhileTurningAngle=45").is_err());
}
