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
        Some((1i64 << 32) + 1),
    ] {
        assert!(!valid_speed(value));
    }
    assert!(valid_speed(Some(1)));
    assert!(valid_speed(Some(1i64 << 32)));
}

#[test]
fn typed_ground_slope_rejects_unrepresentable_speed_and_keeps_unit_default() {
    let mut locomotor = engine_schema::LocomotorDef {
        speed: Some(1_i64 << 31),
        uphill_speed_factor: 1,
        ..Default::default()
    };
    assert!(!valid_ground_motion(&locomotor));
    locomotor.uphill_speed_factor = 1_i64 << 32;
    locomotor.downhill_speed_factor = 1;
    assert!(!valid_ground_motion(&locomotor));
    locomotor.downhill_speed_factor = 1_i64 << 32;
    locomotor.speed = Some(1);
    locomotor.speed_by_land.fill(1);
    assert!(valid_ground_motion(&locomotor));
    locomotor.speed = None;
    assert!(valid_ground_motion(&locomotor));
    assert!(!valid_speed(locomotor.speed));
}
