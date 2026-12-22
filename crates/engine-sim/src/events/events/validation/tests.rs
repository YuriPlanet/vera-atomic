// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{valid_ground_motion, valid_ground_surfaces, valid_speed};

#[test]
fn ground_and_teleport_surfaces_require_ground_or_water() {
    use engine_schema::SurfaceMask;
    for mask in [0, 4, 8, 12] {
        assert!(!valid_ground_surfaces(SurfaceMask(mask)));
    }
    for mask in [1, 2, 3, 5, 6, 7] {
        assert!(valid_ground_surfaces(SurfaceMask(mask)));
    }
}

#[test]
fn validates_stored_speed_boundaries() {
    for value in [
        None,
        Some(0),
        Some(-1),
        Some(i64::MIN),
        Some((25_i64 << 28) + 1),
    ] {
        assert!(!valid_speed(value));
    }
    assert!(valid_speed(Some(1)));
    assert!(valid_speed(Some(25_i64 << 28)));
    assert!(!valid_speed(Some((25_i64 << 28) + 1)));
}

#[test]
fn typed_ground_slope_rejects_unrepresentable_speed_and_keeps_unit_default() {
    let mut locomotor = engine_schema::LocomotorDef {
        mode: Some(engine_schema::LocomotorMode::Ground),
        speed_per_tick: Some(1_i64 << 31),
        uphill_speed_factor: 1,
        ..Default::default()
    };
    assert!(!valid_ground_motion(&locomotor));
    locomotor.uphill_speed_factor = 1_i64 << 32;
    locomotor.downhill_speed_factor = 1;
    assert!(!valid_ground_motion(&locomotor));
    locomotor.downhill_speed_factor = 1_i64 << 32;
    locomotor.speed_per_tick = Some(1);
    locomotor.speed_by_land.fill(1);
    assert!(valid_ground_motion(&locomotor));
    locomotor.speed_per_tick = None;
    assert!(valid_ground_motion(&locomotor));
    assert!(!valid_speed(locomotor.speed_per_tick));
}

#[test]
fn nav_clearance_is_checked_for_ground_and_vector_profiles() {
    let ground_rules = engine_schema::compile_ini(
        "ground.ini",
        "[Locomotor:G]\nMode=Ground\nSpeedPerTick=1.5625\nNavClearance=2\n",
    )
    .unwrap()
    .rules;
    let mut ground = ground_rules.locomotors[0].clone();
    assert!(valid_ground_motion(&ground));
    ground.nav_clearance = 0;
    assert!(!valid_ground_motion(&ground));
    ground.nav_clearance = u8::MAX;
    assert!(valid_ground_motion(&ground));

    for mode in ["Flight", "Ballistic"] {
        let compiled = engine_schema::compile_ini(
            "vector.ini",
            &format!("[Locomotor:V]\nMode={mode}\nSpeedPerTick=1.5625\n"),
        )
        .unwrap();
        let mut vector = compiled.rules.locomotors[0].clone();
        assert!(crate::vector_motion::valid_locomotor(&vector));
        for invalid in [0, 2, u8::MAX] {
            vector.nav_clearance = invalid;
            assert!(!crate::vector_motion::valid_locomotor(&vector));
        }
    }
}

#[test]
fn typed_radius_is_checked_in_ground_and_non_ground_profiles() {
    let ini = "[Locomotor:G]\nMode=Ground\nSpeedPerTick=1.5625\nCornerArc=CellArc\n[Entity:Unit]\nLocomotor=G\n";
    let compiled = engine_schema::compile_ini("ground-radius.ini", ini).unwrap();
    let mut straight = compiled.rules.locomotors[0].clone();
    straight.corner_arc = engine_schema::CornerArc::None;
    assert!(valid_ground_motion(&straight));
    straight.corner_arc_radius = 1;
    assert!(!valid_ground_motion(&straight));
    for radius in [0, -1, (1_i64 << 31) + 1] {
        let mut ground = compiled.rules.locomotors[0].clone();
        ground.corner_arc_radius = radius;
        assert!(!valid_ground_motion(&ground));
    }
    for radius in [1, 1_i64 << 31] {
        let mut ground = compiled.rules.locomotors[0].clone();
        ground.corner_arc_radius = radius;
        assert!(valid_ground_motion(&ground));
    }
    let teleport =
        engine_schema::compile_ini("teleport.ini", "[Locomotor:T]\nMode=Teleport\n").unwrap();
    let mut teleport = teleport.rules.locomotors[0].clone();
    assert!(valid_ground_motion(&teleport));
    teleport.corner_arc_radius = 1;
    assert!(!valid_ground_motion(&teleport));
    let flight = engine_schema::compile_ini("flight.ini", "[Locomotor:F]\nMode=Flight\n").unwrap();
    let mut flight = flight.rules.locomotors[0].clone();
    assert!(crate::vector_motion::valid_locomotor(&flight));
    flight.corner_arc_radius = 1;
    assert!(!crate::vector_motion::valid_locomotor(&flight));
}

#[test]
fn ini_ground_and_vector_override_profiles_use_runtime_validation() {
    use std::sync::Arc;
    let ini = "[Locomotor:G]\nMode=Ground\nSpeedPerTick=1.5625\nNavClearance=2\n\
[Locomotor:F]\nMode=Flight\nSpeedPerTick=1.5625\n\
[Status:Wide]\nOverrideLocomotor=G\n\
[Status:Air]\nOverrideLocomotor=F\n\
[Entity:Unit]\nLocomotor=G\nStatuses=Wide,Air\n";
    let rules = engine_schema::compile_ini("overrides.ini", ini)
        .unwrap()
        .rules;
    let map = Arc::new(engine_map::StaticMap::from_cells(Vec::new()).unwrap());
    assert!(
        crate::Sim::try_new_on_map(
            rules.clone(),
            vec![crate::HouseSetup {
                side: 0,
                alliance: 0
            }],
            map
        )
        .is_ok()
    );
    assert!(crate::Sim::try_new(rules, 1).is_err());
    assert!(
        engine_schema::compile_ini(
            "bad-ground.ini",
            &ini.replace("NavClearance=2", "NavClearance=0")
        )
        .is_err()
    );
    assert!(
        engine_schema::compile_ini(
            "bad-flight.ini",
            &ini.replace(
                "Mode=Flight\nSpeedPerTick=1.5625",
                "Mode=Flight\nSpeedPerTick=1.5625\nNavClearance=2"
            )
        )
        .is_err()
    );
}

#[test]
fn flight_override_requires_map_but_ballistic_override_does_not() {
    use std::sync::Arc;

    let ini = "[Locomotor:Air]\nMode=Flight\n\
[Status:AirStatus]\nOverrideLocomotor=Air\n\
[Entity:Unit]\nStatuses=AirStatus\n";
    let compiled = engine_schema::compile_ini("flight-override.ini", ini).unwrap();
    let status = engine_schema::StatusId(
        compiled
            .symbols
            .iter()
            .find(|s| s.kind == engine_schema::RuleKind::Status && s.name == "AirStatus")
            .unwrap()
            .id,
    );
    let error = crate::Sim::try_new(compiled.rules.clone(), 1)
        .err()
        .expect("flight override requires a map");
    assert_eq!(
        error.unsupported_operations,
        [crate::RuntimeUnsupported::Status(status)]
    );
    assert!(error.details.iter().any(|detail| {
        detail.subject == crate::RuntimeUnsupported::Status(status)
            && detail.reason
                == crate::RuntimeUnsupportedReason::Field(
                    "OverrideLocomotor (unsupported or invalid movement parameters)",
                )
    }));
    let map = Arc::new(engine_map::StaticMap::from_cells(Vec::new()).unwrap());
    assert!(
        crate::Sim::try_new_on_map(
            compiled.rules,
            vec![crate::HouseSetup {
                side: 0,
                alliance: 0
            }],
            map,
        )
        .is_ok()
    );

    let ballistic = engine_schema::compile_ini(
        "ballistic-override.ini",
        &ini.replace("Mode=Flight", "Mode=Ballistic"),
    )
    .unwrap();
    assert!(crate::Sim::try_new(ballistic.rules, 1).is_ok());
}
