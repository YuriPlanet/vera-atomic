// Copyright (c) 2026 VERA Atomic Contributors
// Copyright (c) 2026 Halvor Nikolai Rusten and VERA20K contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Flat unit lighting pages, adapted from VERA20K's native execution vectors.
//!
//! From VERA20K commit `2b49b6823e1c627791533f2c183bc63c14ee5458`, using
//! `tools/voxel_oracle/lighting.json` at https://github.com/YuriPlanet/vera20k.
//! To rebuild, sort `cases` by `(step, mode)` and concatenate the decoded
//! hexadecimal `pages` of each case. The 16,384 bytes map normal indices to
//! lighting pages across 32 flat facings and modes 2 and 4. Unwritten normal
//! indices are zero initialized, with ambient page 16 at indices 253..=255.
//! Atomic adapts the facing convention and reads its VPL and palette at runtime.
//! VERA20K's GPL section-7 origin and name terms apply.

const PAGES: &[u8; 32 * 2 * 256] = include_bytes!("flat-lighting-pages.bin");

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum LightingMode {
    #[default]
    Flat,
    Diffuse,
    BlinnPhong,
}

/// L3 approximation: transform a world light into the selected posed model,
/// then select diffuse pages 0..=16 and optional Blinn-Phong highlight pages.
pub(super) fn pages(
    mode: LightingMode,
    normals_mode: u8,
    facing: u16,
    pose: Option<&super::pose::PreparedPose>,
) -> [u8; 256] {
    if mode == LightingMode::Flat {
        return std::array::from_fn(|i| page(normals_mode, facing, i as u8));
    }
    let owned;
    let pose = match pose {
        Some(pose) => pose,
        None => {
            owned = super::pose::PreparedPose::new(super::pose::VoxelPose::flat(facing));
            &owned
        }
    };
    const ID: [f32; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    let origin = pose.model_point([0.; 3], &ID, 1.);
    let light = [-0.5, -std::f32::consts::FRAC_1_SQRT_2, 0.5];
    let mut local = [0.; 3];
    for axis in 0..3 {
        let mut unit = [0.; 3];
        unit[axis] = 1.;
        let transformed = pose.model_point(unit, &ID, 1.);
        let basis = std::array::from_fn::<_, 3, _>(|i| transformed[i] - origin[i]);
        let length = basis.iter().map(|v| v * v).sum::<f32>().sqrt();
        local[axis] = (0..3).map(|i| basis[i] * light[i]).sum::<f32>() / length;
    }
    let half = [local[0], local[1], local[2] + 1.];
    let length = half.iter().map(|v| v * v).sum::<f32>().sqrt();
    let half = if length > 0. {
        half.map(|v| v / length)
    } else {
        [0.; 3]
    };
    let table: &[[f32; 3]] = if normals_mode == 2 {
        &super::normals::TS_NORMALS
    } else {
        &super::normals::RA2_NORMALS
    };
    let mut pages = [0; 256];
    for (index, normal) in table.iter().enumerate() {
        let diffuse = (0..3)
            .map(|i| normal[i] * local[i])
            .sum::<f32>()
            .clamp(0., 1.);
        let specular = if mode == LightingMode::BlinnPhong {
            let h = (0..3)
                .map(|i| normal[i] * half[i])
                .sum::<f32>()
                .clamp(0., 1.);
            h / (3. - 2. * h)
        } else {
            0.
        };
        pages[index] = ((diffuse + specular) * 16.).floor() as u8;
    }
    pages[253..].fill(16);
    pages
}

/// Atomic zero is map +X, eight steps past the native VXL facing zero.
pub(super) fn page(normals_mode: u8, facing: u16, normal: u8) -> u8 {
    let step = (usize::from(super::facing_index(facing)) + 8) & 31;
    let mode = usize::from(normals_mode != 2);
    PAGES[(step * 2 + mode) * 256 + usize::from(normal)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_native_pages_track_facing_mode_and_ambient_tail() {
        assert_eq!(
            [
                page(4, 0, 0),
                page(4, 16384, 0),
                page(4, 32768, 0),
                page(4, 49152, 0)
            ],
            [11, 10, 0, 0]
        );
        assert_eq!(
            [
                page(2, 0, 0),
                page(2, 16384, 0),
                page(2, 32768, 0),
                page(2, 49152, 0)
            ],
            [3, 15, 4, 0]
        );
        for mode in [2, 4] {
            for normal in [253, 254, 255] {
                assert_eq!(page(mode, 8192, normal), 16);
            }
        }
        assert_eq!(page(4, 0, 245), 0);
        assert_eq!(page(2, 0, 36), 0);
    }

    #[test]
    fn diffuse_and_highlights_follow_all_pose_axes_and_keep_ambient_tail() {
        use super::super::pose::{PreparedPose, VoxelPose};
        for normal_mode in [2, 4] {
            let flat = VoxelPose::flat(0);
            let base = pages(
                LightingMode::Diffuse,
                normal_mode,
                0,
                Some(&PreparedPose::new(flat)),
            );
            assert!(base.iter().all(|&page| page <= 16));
            assert_eq!(&base[253..], &[16; 3]);
            for posed in [
                VoxelPose { yaw: 16384, ..flat },
                VoxelPose {
                    pitch: 8192,
                    ..flat
                },
                VoxelPose { roll: 8192, ..flat },
            ] {
                assert_ne!(
                    base,
                    pages(
                        LightingMode::Diffuse,
                        normal_mode,
                        0,
                        Some(&PreparedPose::new(posed))
                    )
                );
            }
            let highlight = pages(
                LightingMode::BlinnPhong,
                normal_mode,
                0,
                Some(&PreparedPose::new(flat)),
            );
            assert!(highlight.iter().zip(base).any(|(&a, b)| a > b));
            assert!(highlight.iter().all(|&page| page <= 32));
            assert_eq!(&highlight[253..], &[16; 3]);
        }
    }
}
