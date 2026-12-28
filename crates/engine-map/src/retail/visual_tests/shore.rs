// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! TMP categories from src/isotype.cpp::Land_Type, Beach costs from
//! rulesmd.ini:30541–30548. A Shore tile must retain its physical edges.
use super::*;

fn cell(x: i32) -> CellCoord {
    CellCoord { x, y: 14 }
}

fn set_material(bytes: &mut [u8], slot: usize, raw: u8) {
    let pointer = 16 + 4 * slot;
    let offset = u32::from_le_bytes(bytes[pointer..pointer + 4].try_into().unwrap()) as usize;
    bytes[offset + 41] = raw;
}

fn coast(raw: u8, ramp: u8) -> Source {
    let mut source = Source::new();
    source.files.insert(
        "rulesmd.ini".into(),
        Arc::from(
            &b"[Clear]\nTrack=100%\n[Beach]\nTrack=0%\n[Water]\nTrack=0%\n[Rock]\nTrack=100%\n"[..],
        ),
    );
    let mut middle = tmp(&[Some(0), Some(ramp), Some(0)]);
    set_material(&mut middle, 1, raw);
    source.files.insert("second01.tem".into(), middle.into());
    let mut east = tmp(&[Some(0)]);
    set_material(&mut east, 0, 9);
    source.files.insert("tile02.tem".into(), east.into());
    source
}

#[test]
fn shore_keeps_bidirectional_edges_and_requires_each_contact_permission() {
    let source = coast(10, 0);
    let map = project_map("coast.map", MAP.as_bytes(), &source)
        .unwrap()
        .map;
    let [dry, beach, wet] = [12, 13, 14].map(cell);
    assert_eq!(
        [dry, beach, wet].map(|c| {
            let t = map.cell(c).unwrap();
            assert!(!t.blocked);
            (t.land_type, t.edges)
        }),
        [(0, 1), (4, 5), (3, 4)]
    );
    for (a, b, required) in [(dry, beach, 1 | 8), (beach, wet, 8 | 2)] {
        for mask in 0..16 {
            let allowed = mask & required == required;
            assert_eq!(map.can_cross_surfaces(a, b, mask), allowed);
            assert_eq!(map.can_cross_surfaces(b, a, mask), allowed);
        }
    }
    assert!(!map.can_cross(dry, beach));
    let dry_middle = project_map("dry.map", MAP.as_bytes(), &coast(0, 0))
        .unwrap()
        .map;
    assert_eq!(dry_middle.cell(beach).unwrap().edges, 5);
    assert_ne!(map.fingerprint(), dry_middle.fingerprint());
}

#[test]
fn shore_does_not_open_rocks_steep_edges_or_structural_obstacles() {
    for (raw, ramp, blocked) in [(7, 0, true), (15, 0, true), (10, 19, false), (10, 21, true)] {
        let map = project_map("edge.map", MAP.as_bytes(), &coast(raw, ramp))
            .unwrap()
            .map;
        let middle = map.cell(cell(13)).unwrap();
        assert_eq!((middle.blocked, middle.edges), (blocked, 0));
        assert!(!map.can_cross_surfaces(cell(12), cell(13), 11));
        assert!(!map.can_cross_surfaces(cell(14), cell(13), 11));
    }
    let map = format!("{MAP}[Basic]\nNewINIFormat=4\n[Terrain]\n14013=TREE01\n");
    let projected = project_map("tree.map", map.as_bytes(), &coast(10, 0)).unwrap();
    let beach = projected.map.cell(cell(13)).unwrap();
    assert_eq!((beach.land_type, beach.blocked, beach.edges), (4, true, 0));
    assert!(!beach.allows_surface(11));
}

#[test]
fn shore_overlay_uses_the_selected_material_without_erasing_blockers() {
    for (fields, material, blocked) in [
        ("", 4, false),
        ("NoUseTileLandType=no", 0, false),
        ("Wall=yes", 0, true),
        ("IsARock=yes", 0, true),
    ] {
        let mut source = coast(10, 0);
        let rules = format!(
            "[Clear]\nTrack=1\n[Beach]\nTrack=0%\n[OverlayTypes]\n0=layer\n1=ore\n[layer]\nLand=Beach\n{fields}\n[ore]\nTiberium=yes\n"
        );
        source
            .files
            .insert("rulesmd.ini".into(), Arc::from(rules.into_bytes()));
        let map = project_map("overlay.map", map_with_two_overlays().as_bytes(), &source)
            .unwrap()
            .map;
        let west = map.cell(cell(12)).unwrap();
        assert_eq!(
            (west.land_type, west.blocked),
            (material, blocked),
            "{fields}"
        );
        assert_eq!(
            map.can_cross_surfaces(cell(12), cell(13), 8),
            fields.is_empty()
        );
    }
}
