// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::facing_direction;

/// World-pixel offsets of the client marker from the projected entity anchor.
pub fn marker_offsets(facing: u16) -> [[f32; 2]; 3] {
    let [x, y] = facing_direction(facing);
    let [sx, sy] = [-y, x];
    [
        [x * 10.0, y * 10.0 - 4.0],
        [-x * 7.0 + sx * 6.0, -y * 7.0 + sy * 6.0 - 4.0],
        [-x * 7.0 - sx * 6.0, -y * 7.0 - sy * 6.0 - 4.0],
    ]
}

/// Untinted display fallback for things with no published faction.
pub const UNOWNED_RGB: [f32; 3] = [0.75; 3];

/// Spread the 32 player slots evenly around the hue wheel.
pub fn marker_rgb(house: Option<u32>) -> [f32; 3] {
    let Some(house) = house else {
        return UNOWNED_RGB;
    };
    let hue = (house % 32) as f32 / 32.0 * 6.0;
    let mid = 0.25 + 0.65 * (1.0 - (hue % 2.0 - 1.0).abs());
    match hue as u32 {
        0 => [0.9, mid, 0.25],
        1 => [mid, 0.9, 0.25],
        2 => [0.25, 0.9, mid],
        3 => [0.25, mid, 0.9],
        4 => [mid, 0.25, 0.9],
        _ => [0.9, 0.25, mid],
    }
}

pub fn marker_opacity(entity: &engine_render_proto::Entity, visual_alpha: &[Option<i64>]) -> f32 {
    let alpha = visual_alpha
        .get(entity.template_id as usize)
        .copied()
        .flatten()
        .unwrap_or(if entity.blueprint_pending {
            1_i64 << 31
        } else {
            1_i64 << 32
        });
    (alpha.clamp(0, 1_i64 << 32) as f64 / (1_u64 << 32) as f64) as f32
}
