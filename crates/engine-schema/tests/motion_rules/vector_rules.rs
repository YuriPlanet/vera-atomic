// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{ActorSelector, EffectOp, EventOp, LandType, SurfaceMask, compile_ini};

#[test]
fn terrain_configuration_is_typed_and_canonical() {
    let ini = "[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\nSpeedByLand=Road(1.5),Rough(0.5)\nTurnSpeed=0.000640869140625\n[TileResource:R]\nCapacity=10\nInterval=1\nLandTypes=Clear,Rough\n";
    let rules = compile_ini("terrain.ini", ini).unwrap().rules;
    let loco = &rules.locomotors[0];
    assert!(loco.surfaces.contains(SurfaceMask::GROUND));
    assert!(loco.surfaces.contains(SurfaceMask::WATER));
    assert!(!loco.surfaces.contains(SurfaceMask::AIR));
    assert_eq!(loco.speed_by_land[LandType::Road as usize], 3_i64 << 31);
    assert_eq!(loco.speed_by_land[LandType::Clear as usize], 1_i64 << 32);
    assert_eq!(loco.turn_step(), 42);
    assert!(rules.tile_resources[0].land_types.contains(LandType::Rough));
    assert!(!rules.tile_resources[0].land_types.contains_code(255));
    assert!(!rules.tile_resources[0].land_types.contains(LandType::Road));
    let reordered = ini.replace("Road(1.5),Rough(0.5)", "Rough(0.5),Road(1.5)");
    assert_eq!(
        rules.to_bytes(),
        compile_ini("terrain.ini", &reordered)
            .unwrap()
            .rules
            .to_bytes()
    );
    for value in ["Road(1),Road(2)", "Bog(1)", "Road(-1)"] {
        assert!(
            compile_ini(
                "invalid.ini",
                &format!("[Locomotor:L]\nMode=Ground\nSpeedByLand={value}\n")
            )
            .is_err()
        );
    }
    let too_fast = "[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.75\nSpeedByLand=Road(1.5)\n";
    assert!(compile_ini("terrain-cap.ini", too_fast).is_ok());
    assert!(
        compile_ini(
            "invalid.ini",
            "[Locomotor:L]\nMode=Ballistic\nInitialAim=Ballistic\n"
        )
        .is_err()
    );
}

#[test]
fn arc_preset_expands_to_same_canonical_controller() {
    let legacy = "[Locomotor:L]\nMode=Ballistic\nArc.Height=2\nArc.Frames=4\n";
    let canonical =
        "[Locomotor:L]\nMode=Ballistic\nInitialAim=Ballistic\nGravity=1\nFlightTime=4\n";
    assert_eq!(
        compile_ini("legacy.ini", legacy).unwrap().rules.to_bytes(),
        compile_ini("canonical.ini", canonical)
            .unwrap()
            .rules
            .to_bytes()
    );
}

#[test]
fn distance_aim_and_launch_offset_round_trip() {
    use engine_schema::vrules;

    let ini = "[Locomotor:L]\nMode=Ballistic\nInitialAim=Ballistic\nGravity=0.0234375\nLaunchOffset=Vector3(0.5,-0.25,0.375)\n[Entity:Shot]\nLocomotor=L\n";
    let compiled = compile_ini("cannon.ini", ini).unwrap();
    let motion = compiled.rules.locomotors[0].vector_motion.as_ref().unwrap();
    assert_eq!(motion.launch_offset, (1 << 31, -(1 << 30), 3 << 29));
    assert_eq!(motion.flight_time, 0);
    assert!(motion.initial_aim == engine_schema::InitialAim::Ballistic);
    let bytes = vrules::export_runtime_rules(&compiled, vrules::StripMode::All).unwrap();
    let decoded = vrules::read_runtime_rules(&bytes).unwrap();
    assert_eq!(decoded.rules.to_bytes(), compiled.rules.to_bytes());
    for invalid in [
        ini.replace("0.5,-0.25", "64.1,-0.25"),
        ini.replace("Gravity=0.0234375", "Gravity=0"),
        ini.replace("Gravity=0.0234375", "Gravity=0.0234375\nLifetime=1"),
        ini.replace("Mode=Ballistic", "Mode=Flight"),
        "[Locomotor:L]\nMode=Flight\nLaunchOffset=Vector3(0,0,0)\n".to_owned(),
    ] {
        assert!(
            compile_ini("invalid-launch.ini", &invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn initial_aim_rejects_boolean_aliases() {
    let compile = |value| {
        compile_ini(
            "aim.ini",
            &format!("[Locomotor:L]\nMode=Ballistic\nInitialAim={value}\n"),
        )
        .unwrap()
        .rules
    };
    let none = compile("None");
    let full = compile("Full");
    let horizontal = compile("Horizontal");
    for removed in ["no", "yes"] {
        assert!(
            compile_ini(
                "bad",
                &format!("[Locomotor:L]\nMode=Ballistic\nInitialAim={removed}")
            )
            .is_err()
        );
    }
    assert_ne!(horizontal.to_bytes(), full.to_bytes());
    assert_ne!(horizontal.to_bytes(), none.to_bytes());
    assert!(
        compile_ini(
            "aim.ini",
            "[Locomotor:L]\nMode=Ballistic\nInitialAim=Diagonal\n"
        )
        .is_err()
    );
}

#[test]
fn vertical_height_controls_homing_gate_and_unsupported_surface_fields_are_rejected() {
    let compile = |height| {
        compile_ini(
            "vertical.ini",
            &format!("[Locomotor:L]\nMode=Ballistic\nVertical.Height={height}\n"),
        )
        .unwrap()
        .rules
    };
    let low = compile(1);
    let high = compile(3);
    let low_profile = low.locomotors[0].vector_motion.as_ref().unwrap();
    let high_profile = high.locomotors[0].vector_motion.as_ref().unwrap();
    assert_eq!(
        low_profile.initial_aim,
        engine_schema::InitialAim::Horizontal
    );
    assert_eq!(
        high_profile.initial_aim,
        engine_schema::InitialAim::Horizontal
    );
    assert_eq!(low_profile.homing_altitude, 1_i64 << 32);
    assert_eq!(high_profile.homing_altitude, 3_i64 << 32);
    assert_ne!(low.to_bytes(), high.to_bytes());
    assert!(compile_ini("invalid.ini", "[Locomotor:L]\nMode=Ground\nSurfaces=Air\n").is_err());
    for mode in ["Ballistic", "Flight"] {
        assert!(
            compile_ini(
                "invalid.ini",
                &format!("[Locomotor:L]\nMode={mode}\nSpeedByLand=Road(1)\n")
            )
            .is_err()
        );
    }
}

#[test]
fn impulse_and_motion_events_keep_selectors_and_profile() {
    let ini = "[Locomotor:F]\nMode=Ballistic\n[Status:S]\nOverrideLocomotor=F\nOverridePriority=7\n[Event:L]\nEvent=OnLanded()\nEffect=Eff_ApplyImpulse(Target,Self,1,-2,3,-4,F)\n[Event:B]\nEvent=OnLandingBlocked()\n[Event:T]\nEvent=OnMotionTimeout()\n";
    let rules = compile_ini("motion.ini", ini).unwrap().rules;
    assert_eq!(rules.statuses[0].override_priority, 7);
    assert!(rules.statuses[0].override_locomotor.is_some());
    assert!(
        rules
            .events
            .iter()
            .any(|event| event.event == EventOp::LandingBlocked)
    );
    assert!(
        rules
            .events
            .iter()
            .any(|event| event.event == EventOp::MotionTimeout)
    );
    let landed = rules
        .events
        .iter()
        .find(|event| event.event == EventOp::Landed)
        .unwrap();
    assert!(
        matches!(landed.effects.as_slice(), [EffectOp::ApplyImpulse { actor: ActorSelector::Target, origin: ActorSelector::Self_, vector, radial, locomotor: Some(_) }] if *vector == (1_i64 << 32, -(2_i64 << 32), 3_i64 << 32) && *radial == -(4_i64 << 32))
    );
}
