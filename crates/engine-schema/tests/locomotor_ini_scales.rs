// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

fn compile(
    mode: &str,
    fields: &str,
) -> Result<engine_schema::Compilation, Vec<engine_schema::Diagnostic>> {
    compile_ini(
        "scales.ini",
        &format!("[Locomotor:L]\nMode={mode}\n{fields}\n"),
    )
}

#[test]
fn speed_and_min_speed_convert_after_fixed_parsing() {
    for mode in ["Ground", "Teleport", "Flight", "Ballistic"] {
        let rules = compile(mode, "Speed=25").unwrap().rules;
        assert_eq!(rules.locomotors[0].speed, Some(1_i64 << 30), "{mode}");
        assert_eq!(
            compile(mode, "Speed=6").unwrap().rules.locomotors[0].speed,
            Some(257_698_037)
        );
        assert_eq!(
            compile(mode, "Speed=50").unwrap().rules.locomotors[0].speed,
            Some(1_i64 << 31)
        );
        let minimum = compile(mode, "Speed=0.000000023283064366").unwrap().rules;
        assert_eq!(minimum.locomotors[0].speed, Some(1), "{mode}");
        for speed in [
            "0",
            "-1",
            "100.01",
            "0.00000000001",
            "0.00000001",
            "0.000000023283064365",
        ] {
            assert!(
                compile(mode, &format!("Speed={speed}")).is_err(),
                "{mode}: {speed}"
            );
        }
        assert_eq!(
            compile(mode, "Speed=100").unwrap().rules.locomotors[0].speed,
            Some(1_i64 << 32)
        );
    }
    for mode in ["Flight", "Ballistic"] {
        let rules = compile(mode, "Speed=50\nMinSpeed=25").unwrap().rules;
        assert_eq!(
            rules.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .min_speed,
            1_i64 << 30
        );
        for fields in [
            "MinSpeed=-0.25",
            "MinSpeed=100.01",
            "Speed=25\nMinSpeed=50",
            "Speed=0.000000023283064366\nMinSpeed=0.000000023515895010",
        ] {
            assert!(compile(mode, fields).is_err(), "{mode}: {fields}");
        }
        assert!(compile(mode, "Speed=100\nMinSpeed=100").is_ok());
    }
}

#[test]
fn ground_turn_rate_accepts_fractional_values_and_preserves_default() {
    for mode in ["Ground", "Teleport"] {
        for (value, expected) in [
            ("0", 0),
            ("0.00390625", 1),
            ("5", 1280),
            ("7", 1792),
            ("10", 2560),
            ("16", 4096),
            ("42.5", 10880),
            ("128", 32768),
        ] {
            let rules = compile(mode, &format!("TurnRate={value}")).unwrap().rules;
            assert_eq!(rules.locomotors[0].turn_rate, expected, "{mode}: {value}");
        }
        assert_eq!(
            compile(mode, "").unwrap().rules.locomotors[0].turn_rate,
            32768
        );
        for value in ["-0.5", "128.01"] {
            assert!(
                compile(mode, &format!("TurnRate={value}")).is_err(),
                "{mode}: {value}"
            );
        }
    }
}

#[test]
fn vector_turn_rate_keeps_its_existing_fractional_unit() {
    for mode in ["Flight", "Ballistic"] {
        let rules = compile(mode, "TurnRate=0.125").unwrap().rules;
        assert_eq!(
            rules.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .turn_rate,
            1_i64 << 29
        );
        assert!(compile(mode, "TurnRate=1.01").is_err());
    }
}
