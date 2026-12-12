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
    for mode in ["Ground", "Flight", "Ballistic"] {
        let rules = compile(mode, "Speed=25").unwrap().rules;
        assert_eq!(rules.locomotors[0].speed, Some(25_i64 << 26), "{mode}");
        assert_eq!(
            compile(mode, "Speed=6").unwrap().rules.locomotors[0].speed,
            Some(3_i64 << 27)
        );
        assert_eq!(
            compile(mode, "Speed=50").unwrap().rules.locomotors[0].speed,
            Some(25_i64 << 27)
        );
        let minimum = compile(mode, "Speed=0.000000014901161194").unwrap().rules;
        assert_eq!(minimum.locomotors[0].speed, Some(1), "{mode}");
        for speed in [
            "0",
            "-1",
            "100.01",
            "0.00000000001",
            "0.00000001",
            "0.000000014901161193",
        ] {
            assert!(
                compile(mode, &format!("Speed={speed}")).is_err(),
                "{mode}: {speed}"
            );
        }
        assert_eq!(
            compile(mode, "Speed=100").unwrap().rules.locomotors[0].speed,
            Some(25_i64 << 28)
        );
    }
    let ground = |speed: &str| compile("Ground", &format!("Speed={speed}"));
    for (value, expected) in [
        ("6", 3_i64 << 27),
        ("64", 1_i64 << 32),
        ("100", 25_i64 << 28),
        ("0.000000014901161194", 1),
    ] {
        assert_eq!(
            ground(value).unwrap().rules.locomotors[0].speed,
            Some(expected)
        );
    }
    for value in ["0", "-1", "100.01", "0.00000001", "0.000000014901161193"] {
        assert!(ground(value).is_err(), "{value}");
    }
    assert!(compile("Ground", "MinSpeed=1").is_err());
    let fast = compile("Ground", "Speed=100\nSpeedByLand=Road(2)").unwrap();
    let bytes =
        engine_schema::vrules::export_runtime_rules(&fast, engine_schema::vrules::StripMode::All)
            .unwrap();
    let loaded = engine_schema::vrules::read_runtime_rules(&bytes).unwrap();
    assert_eq!(loaded.rules, fast.rules);
    for mode in ["Flight", "Ballistic"] {
        let rules = compile(mode, "Speed=50\nMinSpeed=25").unwrap().rules;
        assert_eq!(
            rules.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .min_speed,
            25_i64 << 26
        );
        for fields in [
            "MinSpeed=-0.25",
            "MinSpeed=100.01",
            "Speed=25\nMinSpeed=50",
            "Speed=0.000000014901161194\nMinSpeed=0.000000023515895010",
        ] {
            assert!(compile(mode, fields).is_err(), "{mode}: {fields}");
        }
        assert!(compile(mode, "Speed=100\nMinSpeed=100").is_ok());
    }
}

#[test]
fn ground_turn_rate_accepts_fractional_values_and_preserves_default() {
    assert!(compile("Teleport", "TurnRate=128").is_err());
    assert!(compile("Teleport", "Speed=6").is_err());
    {
        let mode = "Ground";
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
            engine_schema::VectorTurn::Gain(1_i64 << 29)
        );
        assert!(compile(mode, "TurnRate=1.01").is_err());
    }
}

#[test]
fn controller_capabilities_are_checked_for_base_and_mounted_statuses() {
    assert!(compile_ini("mode", "[Locomotor:L]\nSpeed=6\n").is_err());
    assert!(compile_ini("no_lease", "[Entity:E]\nOccupiesCell=no\nSubCellSlots=3\n").is_err());
    for (profile, fields) in [
        ("Mode=Ground\nCornerArc=CellArc", "OccupiesCell=no"),
        ("Mode=Ground\nCornerArc=CellArc", "SubCellSlots=3"),
        ("Mode=Ground", "Footprint=Rect(2,2)"),
        ("Mode=Flight\nArc.Height=1\nArc.Frames=4", ""),
        ("Mode=Flight\nScatter=1", ""),
    ] {
        let lib = format!("[Locomotor:L]\n{profile}\n");
        assert!(compile_ini("free", &lib).is_ok());
        for mount in ["Locomotor=L", "Statuses=S\n[Status:S]\nOverrideLocomotor=L"] {
            let ini = format!("{lib}[Entity:E]\n{fields}\n{mount}\n");
            assert!(compile_ini("mounted", &ini).is_err(), "{ini}");
        }
    }
}
