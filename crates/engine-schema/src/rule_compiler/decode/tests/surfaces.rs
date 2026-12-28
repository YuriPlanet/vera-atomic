// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::decode_tables;
use crate::rule_compiler::{SurfaceMask, encode::encode};

#[test]
fn beach_masks_preserve_motion_and_stationary_constraints_on_load() {
    let text = "[Locomotor:Drive]\nMode=Ground\nSurfaces=Ground|Beach\n\
                [Locomotor:Jump]\nMode=Teleport\nSurfaces=Water|Beach\n\
                [Entity:Yard]\nBlueprint=yes\nFootprint=Offset(0,0)\n\
                Footprint.Surfaces=Water\nFootprint.Adjacent=Beach\nExitSurfaces=Water|Beach\n";
    let source = crate::compile_ini("beach.ini", text).unwrap();
    let base = decode_tables(&source.rules.to_bytes()).unwrap();
    for index in 0..base.locomotors.len() {
        for mask in [0, 4, 16, 24, 255] {
            let mut forged = base.clone();
            forged.locomotors[index].surfaces = SurfaceMask(mask);
            assert!(
                decode_tables(&encode(&forged)).is_err(),
                "motion {index}, mask {mask}"
            );
        }
    }
    for mask in [0, 4, 12, 16, 24, 255] {
        for field in 0..3 {
            let mut forged = base.clone();
            let yard = &mut forged.entities[0];
            let channel = [
                &mut yard.footprint_surfaces,
                &mut yard.footprint_adjacent,
                &mut yard.exit_surfaces,
            ];
            *channel[field] = Some(SurfaceMask(mask));
            assert!(
                decode_tables(&encode(&forged)).is_err(),
                "field {field}, mask {mask}"
            );
        }
    }
}

#[test]
fn beach_access_cannot_reintroduce_slope_underflow_in_a_rule_pack() {
    for key in ["UphillSpeedFactor", "DownhillSpeedFactor"] {
        let text = format!(
            "[Locomotor:L]\nMode=Ground\nSurfaces=Ground|Water\n\
             SpeedByLand=Beach(0.5)\n{key}=0.0000000003\n"
        );
        let compiled = crate::compile_ini("dry.ini", &text).unwrap();
        let mut changed = decode_tables(&compiled.rules.to_bytes()).unwrap();
        changed.locomotors[0].surfaces = SurfaceMask::CONTACT;
        assert!(decode_tables(&encode(&changed)).is_err(), "{key}");
        changed.locomotors[0].speed_by_land[crate::LandType::Beach as usize] = 0;
        assert!(decode_tables(&encode(&changed)).is_ok(), "{key}");
    }
}
