// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{LandType, SurfaceMask, compile_ini};

#[test]
fn footprint_surface_policy_is_typed_and_rejects_non_ground_planes() {
    let rules = compile_ini(
        "footprint.ini",
        "[Entity:Default]\n[Entity:Mixed]\nFootprint.Surfaces=Ground|Water\n",
    )
    .unwrap();
    let default = rules.symbols.template("Default").unwrap();
    let mixed = rules.symbols.template("Mixed").unwrap();
    assert_eq!(
        rules.rules.templates()[default.0 as usize].footprint_surfaces,
        None
    );
    assert_eq!(
        rules.rules.templates()[mixed.0 as usize].footprint_surfaces,
        Some(SurfaceMask(3))
    );
    for input in ["Air", "Ground|Air", "Water|Water", "Bogus"] {
        assert!(
            compile_ini(
                "invalid.ini",
                &format!("[Entity:E]\nFootprint.Surfaces={input}\n")
            )
            .is_err()
        );
    }
}

#[test]
fn beach_is_a_distinct_contact_surface_for_movement_and_placement() {
    let dry = LandType::Clear as u8;
    let sea = LandType::Water as u8;
    let beach = LandType::Beach as u8;
    for (name, bits) in [
        ("Ground", 1),
        ("Water", 2),
        ("Ground|Water", 3),
        ("Beach", 8),
        ("Beach,Ground", 9),
        ("Water|Beach", 10),
        ("Ground|Water|Beach", 11),
    ] {
        let text = format!(
            "[Locomotor:Drive]\nMode=Ground\nSurfaces={name}\n\
             [Locomotor:Jump]\nMode=Teleport\nSurfaces={name}\n\
             [Entity:Yard]\nBlueprint=yes\nFootprint=Offset(0,0)\n\
             Footprint.Surfaces={name}\nFootprint.Adjacent={name}\nExitSurfaces={name}\n"
        );
        let rules = compile_ini("shore.ini", &text).unwrap().rules;
        let mask = SurfaceMask(bits);
        assert!(rules.locomotors.iter().all(|l| l.surfaces == mask));
        let yard = &rules.entities[0];
        assert_eq!(yard.footprint_surfaces, Some(mask));
        assert_eq!(yard.footprint_adjacent, Some(mask));
        assert_eq!(yard.exit_surfaces, Some(mask));
        assert_eq!(mask.allows_land(dry), bits & 1 != 0);
        assert_eq!(mask.allows_land(sea), bits & 2 != 0);
        assert_eq!(mask.allows_land(beach), bits & 8 != 0);
        assert!(!mask.allows_land(9) && !mask.allows_land(u8::MAX));
    }
    for mode in ["Ground", "Teleport"] {
        let input = format!("[Locomotor:L]\nMode={mode}\n");
        let defaults = compile_ini("defaults.ini", &input).unwrap().rules;
        assert_eq!(defaults.locomotors[0].surfaces, SurfaceMask::GROUND);
        let mixed = compile_ini("mixed.ini", &format!("{input}Surfaces=Beach|Air\n")).unwrap();
        assert_eq!(mixed.rules.locomotors[0].surfaces, SurfaceMask(12));
        for bad in ["Air", "Beach|Beach", "Beach|Foam"] {
            assert!(compile_ini("bad.ini", &format!("{input}Surfaces={bad}\n")).is_err());
        }
    }
    for key in ["Footprint.Surfaces", "Footprint.Adjacent", "ExitSurfaces"] {
        for bad in ["Beach|Air", "Beach,Beach", "Ground|Beach|Foam"] {
            let text = format!("[Entity:Yard]\n{key}={bad}\n");
            let errors = compile_ini("invalid.ini", &text).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|e| e.line == 2 && e.source == "invalid.ini"),
                "{text}"
            );
        }
    }
}
