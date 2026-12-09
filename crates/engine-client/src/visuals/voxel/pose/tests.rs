// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn velocity_orientation_handles_cardinal_vertical_and_zero_vectors() {
    let east = velocity_orientation([0; 3], [1, 0, 0]).unwrap().quantized();
    let south = velocity_orientation([0; 3], [0, 1, 0]).unwrap().quantized();
    let up = velocity_orientation([0; 3], [0, 0, 1]).unwrap().quantized();
    let down = velocity_orientation([0; 3], [0, 0, -1])
        .unwrap()
        .quantized();
    assert_eq!(east, (0, 0, 0));
    assert_eq!(south, (16384, 0, 0));
    assert_eq!(up.1, 16384);
    assert_eq!(down.1, -16384);
    assert!(velocity_orientation([1, 2, 3], [1, 2, 3]).is_none());
}

#[test]
fn slerp_uses_short_arc_across_wrap_and_preserves_endpoints() {
    let a = Quaternion::yaw_pitch(TAU * 0.98, 0.2);
    let b = Quaternion::yaw_pitch(TAU * 0.02, -0.2);
    let mid = a.slerp(b, 0.5).quantized();
    assert!(mid.0 < 512 || mid.0 > 65024, "{mid:?}");
    assert!(mid.1.abs() <= 256, "{mid:?}");
    assert_eq!(a.slerp(b, 0.0).quantized(), a.quantized());
    assert_eq!(a.slerp(b, 1.0).quantized(), b.quantized());
}

#[test]
fn coupled_yaw_pitch_slerp_preserves_intermediate_roll() {
    let start = Quaternion::yaw_pitch(0.0, 0.0);
    let end = Quaternion::yaw_pitch(TAU / 4.0, TAU / 4.0);
    let middle = start.slerp(end, 0.5).quantized();
    assert_ne!(middle.2, 0, "3D slerp requires the intermediate roll");
}

#[test]
fn chain_rotates_barrel_around_its_pivot_and_offsets_with_body() {
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    let mut pose = VoxelPose::flat(0);
    pose.barrel_pivot = [1, 0, 0];
    pose.pitch = 16384;
    pose.turret_offset = [2, 0, 0];
    let point = PreparedPose::new(pose).model_point([2., 0., 0.], &identity, 1.0);
    assert!((point[0] - 3.0).abs() < 0.0001);
    assert!((point[2] - 1.0).abs() < 0.0001);
    pose.body_yaw = 16384;
    let turned = PreparedPose::new(pose).model_point([2., 0., 0.], &identity, 1.0);
    assert!((turned[0] - 1.0).abs() < 0.0001);
    assert!((turned[1] + 2.0).abs() < 0.0001);
}

#[test]
fn ground_plane_tilts_body_and_offset_turret_in_world_axes() {
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    for (yaw, offset) in [(0, [0, 0, 0]), (16384, [4, 2, 0])] {
        let mut pose = VoxelPose::flat(yaw);
        pose.body_yaw = 8192;
        pose.turret_offset = offset;
        pose.ground_gradient = [4096, -2048];
        let prepared = PreparedPose::new(pose);
        for p in [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
            let [x, y, z] = prepared.model_point(p, &identity, 1.0);
            assert!(
                (z - (0.5 * x - 0.25 * y)).abs() < 0.0001,
                "{yaw}: {x} {y} {z}"
            );
        }
    }
}
