// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only voxel transforms and quaternion interpolation.
use std::f32::consts::TAU;
#[cfg(test)]
mod tests;

/// Sample the map's analytic gradient in model axes, scaled by 8192.
pub fn ground_gradient(ramp: u8, x: i64, y: i64) -> Option<[i16; 2]> {
    const ONE: i64 = 1_i64 << 32;
    let sample = engine_map::sample_ramp(
        0,
        ramp,
        x.rem_euclid(ONE),
        y.rem_euclid(ONE),
        engine_math::TERRAIN_LEVEL_Q32,
    )?;
    let convert = |v: i64| ((i128::from(v) * 8192) >> 32) as i16;
    Some([convert(sample.gradient_x), -convert(sample.gradient_y)])
}

/// Fixed-resolution cache identity. Spatial values use model units; angles use
/// 1/65536 turns, rounded to 1/256 turn before entering a frame cache.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct VoxelPose {
    pub yaw: u16,
    pub pitch: i16,
    pub roll: i16,
    pub body_yaw: u16,
    pub turret_offset: [i16; 3],
    pub barrel_pivot: [i16; 3],
    pub scale_pivot: [i16; 3],
    /// World-plane gradients in model axes, scaled by 8192.
    pub ground_gradient: [i16; 2],
    pub body_rock: [i16; 2],
    /// Scale in percent, positive and bounded by the visual compiler.
    pub scale_percent: u16,
}

impl VoxelPose {
    pub fn flat(yaw: u16) -> Self {
        Self {
            yaw,
            pitch: 0,
            roll: 0,
            body_yaw: yaw,
            turret_offset: [0; 3],
            barrel_pivot: [0; 3],
            scale_pivot: [0; 3],
            ground_gradient: [0; 2],
            body_rock: [0; 2],
            scale_percent: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quaternion(pub [f32; 4]);

impl Quaternion {
    pub fn yaw_pitch(yaw: f32, pitch: f32) -> Self {
        let (sy, cy) = (yaw * 0.5).sin_cos();
        let (sp, cp) = (pitch * 0.5).sin_cos();
        Self([-sy * sp, cy * sp, sy * cp, cy * cp])
    }

    #[cfg(feature = "window")]
    pub(crate) fn with_roll(self, radians: f32) -> Self {
        let [x, y, z, w] = self.0;
        let (s, c) = (radians * 0.5).sin_cos();
        Self([x * c + w * s, y * c + z * s, z * c - y * s, w * c - x * s])
    }

    /// Shortest-path spherical interpolation, including rotations across zero.
    pub fn slerp(self, other: Self, alpha: f32) -> Self {
        let t = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let a = self.0;
        let mut b = other.0;
        let mut dot = (0..4).map(|i| a[i] * b[i]).sum::<f32>();
        if dot < 0.0 {
            b = b.map(|v| -v);
            dot = -dot;
        }
        let (wa, wb) = if dot > 0.9995 {
            (1.0 - t, t)
        } else {
            let angle = dot.clamp(-1.0, 1.0).acos();
            let denom = angle.sin();
            (((1.0 - t) * angle).sin() / denom, (t * angle).sin() / denom)
        };
        let mut result = std::array::from_fn::<_, 4, _>(|i| a[i] * wa + b[i] * wb);
        let norm = result.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 0.0 {
            for value in &mut result {
                *value /= norm;
            }
        }
        Self(result)
    }

    /// Recover all three rotation axes in turns for bounded cache keys.
    pub fn angles(self) -> (f32, f32, f32) {
        let [x, y, z, w] = self.0;
        let sine_pitch = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0);
        if sine_pitch.abs() >= 0.999999 {
            return (2.0 * z.atan2(w) / TAU, sine_pitch.signum() * 0.25, 0.0);
        }
        let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
        let pitch = sine_pitch.asin();
        let roll = (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y));
        (yaw / TAU, pitch / TAU, roll / TAU)
    }

    pub fn quantized(self) -> (u16, i16, i16) {
        let (yaw, pitch, roll) = self.angles();
        let yaw = (yaw * 256.0).round() as i32;
        let pitch = (pitch * 256.0).round() as i32;
        (
            (yaw * 256) as u16,
            (pitch.clamp(-64, 64) * 256) as i16,
            ((roll * 256.0).round() as i32 * 256) as i16,
        )
    }
}

/// Direction from consecutive Q32.32 positions. Zero displacement is absent.
pub fn velocity_orientation(from: [i64; 3], to: [i64; 3]) -> Option<Quaternion> {
    let delta =
        std::array::from_fn::<_, 3, _>(|i| (i128::from(to[i]) - i128::from(from[i])) as f64);
    let horizontal = delta[0].hypot(delta[1]);
    if horizontal == 0.0 && delta[2] == 0.0 {
        return None;
    }
    let yaw = if horizontal == 0.0 {
        0.0
    } else {
        delta[1].atan2(delta[0])
    };
    let pitch = delta[2].atan2(horizontal);
    Some(Quaternion::yaw_pitch(yaw as f32, pitch as f32))
}

/// HVA first, scale around the local model pivot, barrel pitch, turret rotation,
/// then the body-relative turret attachment offset.
pub(super) struct PreparedPose {
    pose: VoxelPose,
    pitch: (f32, f32),
    roll: (f32, f32),
    yaw: (f32, f32),
    body: (f32, f32),
    rock_pitch: (f32, f32),
    rock_roll: (f32, f32),
}

impl PreparedPose {
    pub(super) fn new(pose: VoxelPose) -> Self {
        let rotation = |value: i32| (value as f32 * TAU / 65536.0).sin_cos();
        Self {
            pose,
            pitch: rotation(i32::from(pose.pitch)),
            roll: rotation(i32::from(pose.roll)),
            yaw: rotation(i32::from(pose.yaw)),
            body: rotation(i32::from(pose.body_yaw)),
            rock_pitch: rotation(i32::from(pose.body_rock[0])),
            rock_roll: rotation(i32::from(pose.body_rock[1])),
        }
    }

    pub(super) fn model_point(&self, p: [f32; 3], hva: &[f32; 12], hva_scale: f32) -> [f32; 3] {
        let pose = self.pose;
        let mut p = std::array::from_fn::<_, 3, _>(|i| {
            hva[i * 4] * p[0]
                + hva[i * 4 + 1] * p[1]
                + hva[i * 4 + 2] * p[2]
                + hva[i * 4 + 3] * hva_scale
        });
        let factor = f32::from(pose.scale_percent) / 100.0;
        for (i, value) in p.iter_mut().enumerate() {
            let pivot = f32::from(pose.scale_pivot[i]);
            *value = (*value - pivot) * factor + pivot;
        }
        let pivot = pose.barrel_pivot.map(f32::from);
        let (sin_roll, cos_roll) = self.roll;
        let (y, z) = (p[1] - pivot[1], p[2] - pivot[2]);
        p[1] = cos_roll * y - sin_roll * z + pivot[1];
        p[2] = sin_roll * y + cos_roll * z + pivot[2];
        let (sin_pitch, cos_pitch) = self.pitch;
        let (x, z) = (p[0] - pivot[0], p[2] - pivot[2]);
        p[0] = cos_pitch * x - sin_pitch * z + pivot[0];
        p[2] = sin_pitch * x + cos_pitch * z + pivot[2];
        let (sin, cos) = self.yaw;
        let (body_sin, body_cos) = self.body;
        let [mut x, mut y, mut z] = [
            cos * p[0]
                + sin * p[1]
                + body_cos * f32::from(pose.turret_offset[0])
                + body_sin * f32::from(pose.turret_offset[1]),
            -sin * p[0] + cos * p[1] - body_sin * f32::from(pose.turret_offset[0])
                + body_cos * f32::from(pose.turret_offset[1]),
            p[2] + f32::from(pose.turret_offset[2]),
        ];
        if pose.body_rock != [0, 0] {
            let local_x = body_cos * x - body_sin * y;
            let local_y = body_sin * x + body_cos * y;
            let (sr, cr) = self.rock_roll;
            let (sp, cp) = self.rock_pitch;
            let rolled_y = cr * local_y - sr * z;
            let rolled_z = sr * local_y + cr * z;
            let pitched_x = cp * local_x - sp * rolled_z;
            z = sp * local_x + cp * rolled_z;
            x = body_cos * pitched_x + body_sin * rolled_y;
            y = -body_sin * pitched_x + body_cos * rolled_y;
        }
        let gx = f32::from(pose.ground_gradient[0]) / 8192.0;
        let gy = f32::from(pose.ground_gradient[1]) / 8192.0;
        let length = (1.0 + gx * gx + gy * gy).sqrt();
        let (nx, ny, nz) = (-gx / length, -gy / length, 1.0 / length);
        let tangent = (nx * x + ny * y) / (1.0 + nz);
        [
            x - nx * tangent + nx * z,
            y - ny * tangent + ny * z,
            z * nz - nx * x - ny * y,
        ]
    }
}
