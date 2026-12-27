// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{LandType, SurfacePoint, compile_ini};

#[test]
fn surface_spans_links_and_clearance_compile_from_ini() {
    let ini = "[SurfaceSpan:Bridge]\nSurfaceId=7\nFrom=1,2\nTo=3,4\nHeight=6\nLandType=Road\n[SurfaceLink:Entry]\nFrom=0,2,0\nTo=1,2,7\nEntryDirections=E,SE\n[SurfaceLink:Exit]\nFrom=3,2,7\nTo=4,2,0\n[Locomotor:Wide]\nMode=Ground\nNavClearance=2\n";
    let c = compile_ini("navigation.ini", ini).unwrap();
    let span = &c.rules.surface_spans[0];
    assert_eq!(
        (
            span.surface_id,
            span.from,
            span.to,
            span.height,
            span.land_type
        ),
        (7, (1, 2), (3, 4), 6, LandType::Road)
    );
    assert_eq!(
        c.rules.surface_links[0].from,
        SurfacePoint {
            x: 0,
            y: 2,
            surface_id: 0
        }
    );
    assert_eq!(c.rules.surface_links[0].entry_mask, 0b0001_0001);
    assert_eq!(c.rules.surface_links[1].entry_mask, 255);
    assert_eq!(c.rules.locomotors[0].nav_clearance, 2);
    assert_ne!(
        c.rules.fingerprint(),
        compile_ini("other", &ini.replace("NavClearance=2", "NavClearance=3"))
            .unwrap()
            .rules
            .fingerprint()
    );
    assert_ne!(
        c.rules.fingerprint(),
        compile_ini("other", &ini.replace("Height=6", "Height=7"))
            .unwrap()
            .rules
            .fingerprint()
    );
    assert_ne!(
        c.rules.fingerprint(),
        compile_ini("other", &ini.replace("E,SE", "E,NE"))
            .unwrap()
            .rules
            .fingerprint()
    );
}

#[test]
fn nav_clearance_defaults_and_limits_are_checked() {
    let rules = compile_ini("default", "[Locomotor:L]\nMode=Ground\n")
        .unwrap()
        .rules;
    assert_eq!(rules.locomotors[0].nav_clearance, 1);
    assert_eq!(
        compile_ini("max", "[Locomotor:L]\nMode=Ground\nNavClearance=255\n")
            .unwrap()
            .rules
            .locomotors[0]
            .nav_clearance,
        255
    );
    for field in [
        "NavClearance=0",
        "NavClearance=256",
        "NavClearance=-1",
        "NavClearance=bad",
    ] {
        let errors = compile_ini(
            "invalid.ini",
            &format!("[Locomotor:L]\nMode=Ground\n{field}\n"),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.source == "invalid.ini" && error.line == 3),
            "{field}: {errors:?}"
        );
    }
    assert!(compile_ini("invalid", "[Locomotor:L]\nMode=Flight\nNavClearance=1\n").is_err());
}

#[test]
fn invalid_surfaces_and_link_syntax_fail_at_compile_time() {
    let span = "[SurfaceSpan:Bridge]\nSurfaceId=7\nFrom=1,2\nTo=3,4\nHeight=6\nLandType=Road\n";
    for (field, bad) in [
        ("SurfaceId=7", "SurfaceId=0"),
        ("SurfaceId=7", "SurfaceId=65536"),
        ("From=1,2", "From=1"),
        ("To=3,4", "To=0,4"),
        ("To=3,4", "To=513,4"),
        ("Height=6", "Height=32768"),
        ("LandType=Road", "LandType=Unknown"),
    ] {
        assert!(
            compile_ini("bad", &span.replace(field, bad)).is_err(),
            "{bad}"
        );
    }
    let link = "[SurfaceLink:Portal]\nFrom=0,0,0\nTo=1,1,7\nEntryDirections=E,SE\n";
    for (field, bad) in [
        ("From=0,0,0", "From=0,0,65536"),
        ("To=1,1,7", "To=0,0,0"),
        ("EntryDirections=E,SE", "EntryDirections=E,E"),
        ("EntryDirections=E,SE", "EntryDirections=255"),
        ("EntryDirections=E,SE", "EntryDirections="),
    ] {
        assert!(
            compile_ini("bad", &link.replace(field, bad)).is_err(),
            "{bad}"
        );
    }
}
