// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{InitialAim, compile_ini};

#[test]
fn ini_profiles_compile_into_typed_and_fingerprinted_rules() {
    let input = "[Locomotor:A]\nMode=Ballistic\nTrajectory=Arc\nHeight=2\nFlightTime=4\nScatter=0.25\n\
[Locomotor:B]\nMode=Ballistic\nTrajectory=Guided\nSpeed=0.5\nTurnRate=0.125\nLifetime=30\n\
[Locomotor:C]\nMode=Ballistic\nTrajectory=Vertical\nHeight=5\n\
[Locomotor:D]\nMode=Ballistic\nTrajectory=Raise\nHeight=3\n";
    let compiled = compile_ini("profiles.ini", input).unwrap();
    let profiles: Vec<_> = compiled
        .rules
        .locomotors
        .iter()
        .map(|x| x.vector_motion.as_ref().unwrap())
        .collect();
    assert!(profiles[0].ballistic_aim);
    assert_eq!(profiles[0].gravity, 1_i64 << 32);
    assert_eq!(profiles[0].flight_time, 4);
    assert_eq!(profiles[0].scatter, 1_i64 << 30);
    assert!(profiles[1].homing);
    assert_eq!(profiles[1].turn_rate, 1_i64 << 29);
    assert_eq!(profiles[1].lifetime, 30);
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
        "Mode=GroundTrack\nTrajectory=Arc\nHeight=1\nFlightTime=4",
        "Mode=Ballistic\nTrajectory=Unknown",
        "Mode=Ballistic\nTrajectory=Arc\nHeight=1",
        "Mode=Ballistic\nTrajectory=Arc\nHeight=1\nFlightTime=4\nSpeed=1",
        "Mode=Ballistic\nTrajectory=Arc\nHeight=1\nFlightTime=4\nLifetime=3",
        "Mode=Ballistic\nTrajectory=Guided\nTurnRate=0",
        "Mode=Ballistic\nTrajectory=Guided\nTurnRate=1.1",
        "Mode=Ballistic\nTrajectory=Vertical\nHeight=0",
        "Mode=Ballistic\nTrajectory=Raise\nHeight=1025",
        "Mode=Ballistic\nScatter=-1",
        "Mode=Ballistic\nScatter=65",
        "Mode=Ballistic\nLifetime=0",
        "Mode=Ballistic\nTrajectory=Linear\nHeight=1",
    ] {
        let input = format!("[Locomotor:L]\n{fields}\n");
        assert!(
            compile_ini("invalid.ini", &input).is_err(),
            "accepted {fields}"
        );
    }
}

#[test]
fn warhead_splash_bounds_and_defaults_are_typed() {
    let direct = compile_ini("warhead.ini", "[Warhead:Direct]\n").unwrap();
    assert_eq!(direct.rules.warheads[0].cell_spread, 0);
    assert_eq!(direct.rules.warheads[0].percent_at_max, 1_i64 << 32);
    let blast = compile_ini(
        "warhead.ini",
        "[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\n",
    )
    .unwrap();
    assert_eq!(blast.rules.warheads[0].cell_spread, 2_i64 << 32);
    assert_eq!(blast.rules.warheads[0].percent_at_max, 1_i64 << 31);
    assert_ne!(direct.rules.fingerprint(), blast.rules.fingerprint());
    for fields in [
        "CellSpread=-1",
        "CellSpread=17",
        "PercentAtMax=0.5",
        "CellSpread=1\nPercentAtMax=-0.1",
        "CellSpread=1\nPercentAtMax=1.1",
    ] {
        assert!(compile_ini("warhead.ini", &format!("[Warhead:X]\n{fields}\n")).is_err());
    }
}
