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
fn speed_per_tick_and_min_speed_are_direct_units() {
    for mode in ["Ground", "Flight", "Ballistic"] {
        let rules = compile(mode, "SpeedPerTick=0.390625").unwrap().rules;
        assert_eq!(
            rules.locomotors[0].speed_per_tick,
            Some(25_i64 << 26),
            "{mode}"
        );
        assert_eq!(
            compile(mode, "SpeedPerTick=0.09375")
                .unwrap()
                .rules
                .locomotors[0]
                .speed_per_tick,
            Some(3_i64 << 27)
        );
        assert_eq!(
            compile(mode, "SpeedPerTick=0.78125")
                .unwrap()
                .rules
                .locomotors[0]
                .speed_per_tick,
            Some(25_i64 << 27)
        );
        let minimum = compile(mode, "SpeedPerTick=0.000000000232830644")
            .unwrap()
            .rules;
        assert_eq!(minimum.locomotors[0].speed_per_tick, Some(1), "{mode}");
        for speed in [
            "0",
            "-1",
            "1.5625001",
            "0.0000000001",
            "0.000000000232830643",
        ] {
            assert!(
                compile(mode, &format!("SpeedPerTick={speed}")).is_err(),
                "{mode}: {speed}"
            );
        }
        assert_eq!(
            compile(mode, "SpeedPerTick=1.5625")
                .unwrap()
                .rules
                .locomotors[0]
                .speed_per_tick,
            Some(25_i64 << 28)
        );
    }
    let ground = |speed: &str| compile("Ground", &format!("SpeedPerTick={speed}"));
    for (value, expected) in [
        ("0.09375", 3_i64 << 27),
        ("1", 1_i64 << 32),
        ("1.5625", 25_i64 << 28),
        ("0.000000000232830644", 1),
    ] {
        assert_eq!(
            ground(value).unwrap().rules.locomotors[0].speed_per_tick,
            Some(expected)
        );
    }
    for value in ["0", "-1", "1.5625001", "0.000000000232830643"] {
        assert!(ground(value).is_err(), "{value}");
    }
    assert!(compile("Ground", "MinSpeedPerTick=0.015625").is_err());
    let fast = compile("Ground", "SpeedPerTick=1.5625\nSpeedByLand=Road(2)").unwrap();
    let bytes =
        engine_schema::vrules::export_runtime_rules(&fast, engine_schema::vrules::StripMode::All)
            .unwrap();
    let loaded = engine_schema::vrules::read_runtime_rules(&bytes).unwrap();
    assert_eq!(loaded.rules, fast.rules);
    for mode in ["Flight", "Ballistic"] {
        let rules = compile(mode, "SpeedPerTick=0.78125\nMinSpeedPerTick=0.390625")
            .unwrap()
            .rules;
        assert_eq!(
            rules.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .min_speed_per_tick,
            25_i64 << 26
        );
        for fields in [
            "MinSpeedPerTick=-0.25",
            "MinSpeedPerTick=1.5625001",
            "SpeedPerTick=0.390625\nMinSpeedPerTick=0.78125",
            "SpeedPerTick=0.000000000232830644\nMinSpeedPerTick=0.000000000465661288",
        ] {
            assert!(compile(mode, fields).is_err(), "{mode}: {fields}");
        }
        assert!(compile(mode, "SpeedPerTick=1.5625\nMinSpeedPerTick=1.5625").is_ok());
    }
}

#[test]
fn ground_turn_speed_uses_turns_per_tick_and_preserves_default() {
    assert!(compile("Teleport", "TurnSpeed=0.5").is_err());
    assert!(compile("Teleport", "SpeedPerTick=0.09375").is_err());
    for (value, expected) in [
        ("0", 0),
        ("0.0000152587890625", 1),
        ("0.01953125", 1280),
        ("0.02734375", 1792),
        ("0.0390625", 2560),
        ("0.0625", 4096),
        ("0.166015625", 10880),
        ("0.5", 32768),
    ] {
        let rules = compile("Ground", &format!("TurnSpeed={value}"))
            .unwrap()
            .rules;
        assert_eq!(rules.locomotors[0].turn_step(), expected, "Ground: {value}");
    }
    assert_eq!(
        compile("Ground", "TurnSpeed=0.01953125")
            .unwrap()
            .rules
            .locomotors[0]
            .turn_speed,
        5_i64 << 24
    );
    assert_eq!(
        compile("Ground", "").unwrap().rules.locomotors[0].turn_step(),
        32768
    );
    for value in ["-0.5", "0.5000001"] {
        assert!(
            compile("Ground", &format!("TurnSpeed={value}")).is_err(),
            "Ground: {value}"
        );
    }
}

#[test]
fn vector_turn_speed_and_steering_gain_are_distinct_units() {
    for mode in ["Flight", "Ballistic"] {
        let rules = compile(mode, "SteeringGain=0.125").unwrap().rules;
        assert_eq!(
            rules.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .steering_gain,
            1_i64 << 29
        );
        assert_eq!(rules.locomotors[0].turn_speed, 0);
        assert_eq!(rules.locomotors[0].turn_step(), 0);
        assert!(compile(mode, "SteeringGain=1.01").is_err());
        let angular = compile(mode, "TurnSpeed=0.125").unwrap().rules;
        assert_eq!(angular.locomotors[0].turn_speed, 1_i64 << 29);
        assert_eq!(angular.locomotors[0].turn_step(), 8192);
        assert_eq!(
            angular.locomotors[0]
                .vector_motion
                .as_ref()
                .unwrap()
                .steering_gain,
            0
        );
        for fields in [
            "TurnSpeed=0",
            "TurnSpeed=0.00001525878",
            "TurnSpeed=0.5000001",
            "TurnSpeed=0.125\nSteeringGain=0.5",
        ] {
            assert!(compile(mode, fields).is_err(), "{mode}: {fields}");
        }
    }
    assert!(compile("Ground", "SteeringGain=0.5").is_err());
}

#[test]
fn controller_capabilities_are_checked_for_base_and_mounted_statuses() {
    assert!(compile_ini("mode", "[Locomotor:L]\nSpeedPerTick=0.09375\n").is_err());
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
