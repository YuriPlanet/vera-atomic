// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{
    StaticMap,
    native::{MapHeader, StructureRecord},
    retail::{RetailObjects, TerrainVisuals},
    theater::Theater,
};

fn c(x: i32, y: i32) -> C {
    C { x, y }
}

fn water() -> LoadedMap {
    LoadedMap {
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 34, 12],
            local_size: [0, 0, 34, 12],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("test", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects::default(),
        lighting: None,
        map: StaticMap::from_cells(
            (0..34)
                .flat_map(|x| {
                    (0..12).map(move |y| {
                        (
                            c(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 3,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    }
}

fn overlay(cell: C, id: u8, name: &str, data: u8) -> OverlayRecord {
    OverlayRecord {
        cell,
        id,
        name: Some(name.into()),
        data: Some(data),
        wall: false,
        tiberium: false,
        crate_type: false,
        entity_selected: None,
    }
}

fn convert(loaded: &mut LoadedMap, registry: &audit::Registry) -> Receipt {
    let mut routes = Routes::default();
    let mut receipt = Receipt::default();
    routes
        .project(
            loaded,
            &map_package::mapping(None).unwrap(),
            registry,
            &mut receipt,
        )
        .unwrap();
    routes
        .install(loaded, &mut audit::Report::default(), &mut receipt)
        .unwrap();
    receipt
}

#[test]
fn high_bridge_keeps_cracks_and_live_ends_on_one_repairable_surface() {
    for (id, name, horizontal) in [
        (24, "BRIDGE1", true),
        (25, "BRIDGE2", false),
        (237, "BRIDGEB1", true),
        (238, "BRIDGEB2", false),
    ] {
        let point = |s, lane| if horizontal { c(s, lane) } else { c(lane, s) };
        let mut map = water();
        for end in [1, 10] {
            for lane in 4..=6 {
                let cell = point(end, lane);
                let terrain = map.map.cell(cell).unwrap();
                map.map
                    .replace_base(
                        cell,
                        TerrainCell {
                            height: 4,
                            land_type: 1,
                            ..terrain
                        },
                    )
                    .unwrap();
            }
            map.objects.structures.push(StructureRecord {
                key: end.to_string(),
                owner: "Neutral".into(),
                type_id: "CABHUT".into(),
                health: 256,
                cell: point(end, 3),
                facing: 0,
            });
        }
        let frames = if horizontal {
            [0, 5, 6, 8, 7, 4]
        } else {
            [9, 13, 15, 16, 17, 14]
        };
        for (s, frame) in [2, 3, 4, 5, 8, 9].into_iter().zip(frames).rev() {
            map.objects
                .overlays
                .push(overlay(point(s, 5), id, name, frame));
        }
        assert!(
            convert(&mut map, &audit::Registry::default())
                .warnings
                .is_empty()
        );
        assert_eq!(map.map.controls().len(), 2);
        assert!(map.map.controls().iter().all(|&(_, s)| s == SurfaceId(1)));
        assert_eq!(map.map.links().len(), 12);
        assert_eq!(map.map.sections().len(), 8);
        let expected = [
            frames[0], frames[1], frames[2], frames[3], frames[0], frames[0], frames[4], frames[5],
        ];
        assert_eq!(map.objects.overlays.len(), expected.len());
        for (section, frame) in map.map.sections().iter().zip(expected) {
            let center = section.center();
            let row = if horizontal { center.x } else { center.y };
            assert_eq!(section.surface, SurfaceId(1));
            assert_eq!(section.enabled, !(6..=7).contains(&row));
            assert_eq!(section.nodes().count(), 3);
            for node in section.nodes() {
                assert_eq!(map.map.surface_cell(node).unwrap().height, 4);
                assert_eq!(map.map.cell(node.cell).unwrap().land_type, 3);
            }
            let visual = map
                .objects
                .overlays
                .iter()
                .find(|o| o.cell == center)
                .unwrap();
            assert_eq!(
                (visual.id, visual.name.as_deref(), visual.data),
                (id, Some(name), Some(frame))
            );
        }
    }
}

#[test]
fn native_deck_frame_is_authored_and_orientation_is_independent_of_image() {
    let ini = "[Deck:North]\nFrom=4,3\nTo=4,5\nWidth=3\nHeight=6\nImage=BRIDGE2\nBroken=1\n";
    for (extra, frame) in [("", 0), ("Frame=15\n", 15)] {
        let sections = engine_client::ini::sections("test", &format!("{ini}{extra}"), 5).unwrap();
        let (_, routes) = native(sections).unwrap();
        let mut map = water();
        routes
            .install(
                &mut map,
                &mut audit::Report::default(),
                &mut Receipt::default(),
            )
            .unwrap();
        assert_eq!(
            map.map
                .sections()
                .iter()
                .map(|s| s.enabled)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        assert_eq!(map.map.sections()[1].first, c(3, 4));
        assert_eq!(map.objects.overlays.len(), 3);
        assert!(map.objects.overlays.iter().all(|o| o.data == Some(frame)));
        for s in map.map.sections() {
            for n in s.nodes() {
                assert_eq!(map.map.surface_cell(n).unwrap().height, 6);
            }
        }
    }
}

#[test]
fn low_bridge_gaps_store_an_intact_image_per_authored_lane() {
    for (id, name, restored, horizontal) in [
        (100, "LOBRDG27", "LOBRDG01", true),
        (101, "LOBRDG28", "LOBRDG10", false),
        (231, "LOBRDB27", "LOBRDB01", true),
        (232, "LOBRDB28", "LOBRDB10", false),
    ] {
        let mut map = water();
        let middle = c(6, 5);
        for lane in [2, 0, 1] {
            let cell = shift(middle, !horizontal, lane - 1);
            map.objects
                .overlays
                .push(overlay(cell, id, name, lane as u8));
        }
        // No matching center at the other location. Do not synthesize any deck there.
        map.objects.overlays.push(overlay(c(1, 1), id, name, 0));
        // The center at the outer edge lacks one lane's substrate.
        map.objects.overlays.push(overlay(c(0, 0), id, name, 1));
        convert(&mut map, &audit::Registry::default());
        assert_eq!(map.map.sections().len(), 1);
        let section = &map.map.sections()[0];
        assert_eq!(section.center(), middle);
        assert!(!section.enabled);
        for (lane, node) in section.nodes().enumerate() {
            let visual = map
                .objects
                .overlays
                .iter()
                .find(|o| o.cell == node.cell)
                .unwrap();
            assert_eq!(
                (visual.id, visual.name.as_deref(), visual.data),
                (id, Some(restored), Some(lane as u8))
            );
        }
        assert_eq!(map.objects.overlays[3], overlay(c(1, 1), id, name, 0));
        assert_eq!(map.objects.overlays[4], overlay(c(0, 0), id, name, 1));
    }
}

fn pair() -> LoadedMap {
    let mut map = water();
    map.objects.overlays = vec![
        overlay(c(3, 5), 24, "BRIDGE1", 8),
        overlay(c(7, 5), 24, "BRIDGE1", 7),
    ];
    map
}

fn rejected(map: &mut LoadedMap, registry: &audit::Registry) {
    let old = map.objects.overlays.clone();
    let receipt = convert(map, registry);
    assert_eq!(map.objects.overlays, old);
    assert!(map.map.sections().iter().all(|s| s.enabled));
    assert!(
        receipt
            .warnings
            .contains_key("high bridge ends without an unambiguous repair span")
    );
}

#[test]
fn one_missing_row_keeps_explicit_variants_and_only_fills_the_hole() {
    let mut map = pair();
    map.objects.overlays[1].cell = c(5, 5);
    map.objects
        .overlays
        .push(overlay(c(2, 5), 24, "BRIDGE1", 3));
    map.objects
        .overlays
        .push(overlay(c(6, 5), 24, "BRIDGE1", 2));
    let original = map.objects.overlays.clone();
    let receipt = convert(&mut map, &audit::Registry::default());
    assert!(receipt.warnings.is_empty());
    assert_eq!(&map.objects.overlays[..4], &original);
    assert_eq!(map.objects.overlays[4], overlay(c(4, 5), 24, "BRIDGE1", 0));
    assert_eq!(map.map.sections().len(), 5);
    assert!(!map.map.sections()[2].enabled);
}

#[test]
fn neither_isolated_nor_mismatched_ends_define_a_gap() {
    for second in [
        None,
        Some(overlay(c(7, 5), 24, "BRIDGE1", 8)),
        Some(overlay(c(7, 5), 24, "OTHER", 7)),
        Some(overlay(c(7, 5), 237, "BRIDGEB1", 7)),
        Some(overlay(c(7, 5), 25, "BRIDGE2", 17)),
        Some(overlay(c(7, 6), 24, "BRIDGE1", 7)),
        Some(overlay(c(2, 5), 24, "BRIDGE1", 7)),
    ] {
        let mut map = pair();
        map.objects.overlays.truncate(1);
        map.objects.overlays.extend(second);
        rejected(&mut map, &audit::Registry::default());
    }
}

#[test]
fn high_bridge_gap_requires_a_complete_level_unoccupied_strip() {
    let registry = audit::Registry::default();
    for cell in [c(3, 5), c(5, 4), c(5, 5), c(7, 6)] {
        let mut map = pair();
        let terrain = map.map.cell(cell).unwrap();
        map.map
            .replace_base(
                cell,
                TerrainCell {
                    height: 1,
                    ..terrain
                },
            )
            .unwrap();
        rejected(&mut map, &registry);
    }
    let cell = c(5, 6);
    let mut map = pair();
    let terrain = map.map.cell(cell).unwrap();
    for tile in [
        TerrainCell { ramp: 1, ..terrain },
        TerrainCell {
            land_type: 5,
            ..terrain
        },
        TerrainCell {
            land_type: 6,
            ..terrain
        },
        TerrainCell {
            blocked: true,
            ..terrain
        },
    ] {
        map.map.replace_base(cell, tile).unwrap();
        rejected(&mut map, &registry);
        map = pair();
    }
    for extra in [
        overlay(cell, 70, "UNKNOWN", 0),
        overlay(cell, 74, "LOBRDG01", 0),
        overlay(c(5, 7), 24, "BRIDGE1", 0),
        overlay(c(5, 7), 74, "LOBRDG01", 1),
    ] {
        let mut map = pair();
        map.objects.overlays.push(extra);
        rejected(&mut map, &registry);
    }
    for hole in [false, true] {
        let mut map = pair();
        map.map = StaticMap::from_cells_with_playability(
            map.map
                .cells()
                .filter(|(p, _)| !hole || *p != cell)
                .map(|(p, t)| (p, t, p != cell))
                .collect(),
        )
        .unwrap();
        rejected(&mut map, &registry);
    }
    let mut map = pair();
    map.objects.terrain.push(engine_map::retail::TerrainRecord {
        cell,
        name: "Tree".into(),
        entity_selected: true,
    });
    rejected(&mut map, &registry);
    let mut map = pair();
    map.objects.structures.push(StructureRecord {
        key: "1".into(),
        cell,
        owner: "Neutral".into(),
        type_id: "Building".into(),
        health: 256,
        facing: 0,
    });
    rejected(&mut map, &registry);
    let mut map = pair();
    let mut routes = Routes::default();
    routes.links.push(SurfaceLink {
        from: base(cell),
        to: base(c(10, 6)),
        entry_mask: 255,
        transit_ticks: 12,
    });
    routes
        .project(
            &mut map,
            &map_package::mapping(None).unwrap(),
            &registry,
            &mut Receipt::default(),
        )
        .unwrap();
    assert_eq!(routes.rows.len(), 2);
}

#[test]
fn intersecting_hypotheses_do_not_win_by_iteration_order() {
    let mut map = pair();
    map.objects.overlays.extend([
        overlay(c(5, 2), 25, "BRIDGE2", 16),
        overlay(c(5, 8), 25, "BRIDGE2", 17),
    ]);
    rejected(&mut map, &audit::Registry::default());
    assert_eq!(map.map.sections().len(), 4);
}

#[test]
fn repair_limit_counts_the_whole_run_including_existing_rows() {
    for n in [29, 30] {
        let mut map = pair();
        for x in 1..=n {
            if !(3..=7).contains(&x) {
                map.objects
                    .overlays
                    .push(overlay(c(x, 5), 24, "BRIDGE1", 0));
            }
        }
        let receipt = convert(&mut map, &audit::Registry::default());
        assert_eq!(
            map.map.sections().iter().filter(|s| !s.enabled).count(),
            if n == 29 { 3 } else { 0 }
        );
        assert_eq!(receipt.warnings.is_empty(), n == 29);
    }
}

#[test]
fn a_registered_ground_rock_remains_blocked_below_the_repaired_side_lane() {
    struct Rocks;
    impl ArchiveSource for Rocks {
        fn read(
            &self,
            name: &str,
            _: usize,
        ) -> std::result::Result<Option<SharedBytes>, AssetError> {
            assert_eq!(name, "rulesmd.ini");
            let rows = b"[OverlayTypes]\n0=Pebble\n1=Brick\n[Pebble]\nIsARock=yes\n[Brick]\nIsRubble=yes\n";
            Ok(Some(SharedBytes::from(std::sync::Arc::<[u8]>::from(
                &rows[..],
            ))))
        }
    }
    let registry = audit::Registry::load(&Rocks).unwrap();
    let side = c(5, 6);
    let pebble = overlay(side, 0, "pebble", 0);
    let mut invalid = pair();
    invalid.objects.overlays.push(pebble.clone());
    rejected(&mut invalid, &registry);
    for (o, allow) in [
        (pebble.clone(), true),
        (overlay(c(5, 5), 0, "pebble", 0), false),
        (overlay(side, 1, "Pebble", 0), false),
        (overlay(side, 1, "Brick", 0), false),
        (
            OverlayRecord {
                wall: true,
                ..pebble.clone()
            },
            false,
        ),
    ] {
        let mut map = pair();
        let tile = TerrainCell {
            blocked: true,
            land_type: 2,
            edges: 0,
            ..map.map.cell(o.cell).unwrap()
        };
        map.map.replace_base(o.cell, tile).unwrap();
        map.visuals
            .cells
            .push(engine_map::retail::TerrainVisualCell {
                coord: o.cell,
                tile_index: 0,
                subtile: 0,
                ramp: Some(0),
            });
        map.objects.overlays.push(o);
        if allow {
            convert(&mut map, &registry);
            assert_eq!(map.map.sections().iter().filter(|s| !s.enabled).count(), 3);
            let deck = map
                .map
                .surface_cell(Node {
                    cell: side,
                    surface: SurfaceId(1),
                })
                .unwrap();
            assert!(!deck.blocked);
            assert_eq!(map.objects.overlays[2], pebble);
            assert_eq!(map.map.cell(side), Some(tile));
        } else {
            rejected(&mut map, &registry);
        }
    }
}
