// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the public INI and SHP paths without a game installation or a GPU.
//! Frame orientation and intact variation follow include/overlay.hh:249–266
//! and src/cell.cpp:1464–1537. The selected strip cannot open or close a span.

use super::{Cached, Shape, Status, Strip, initial, select, variant};
use crate::{
    sprite::SpriteFrame,
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig},
};
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_map::{CellCoord, retail::OverlayRecord};
use engine_render_proto::{Cell, TerrainPacket};
use std::sync::Arc;

const VISUALS: &str = "[DeckVisual:Across]
Axis=X
Intact=East:0,East:1,East:2,East:3
Transitions=East:4,East:5
Cracked=East:6
Ends=East:7,East:8
[DeckVisual:Along]
Axis=Y
DefaultData=0
Intact=South:9,South:10,South:11,South:12
Transitions=South:14,South:13
Cracked=South:15
Ends=South:17,South:16
Pattern=0,1,2,3,3,2,1,0,2,3,0,1,1,0,3,2
ShadowOffset=-15,7
[MapOverlayVisual:East,South]
Image={name}.shp
Palette=span.pal
Anchor=4,1
Frames=18
DepthMode=Ground
WriteDepth=yes
Shadow=yes
";

fn config(text: &str) -> VisualConfig {
    let rules = engine_schema::compile_ini("r", "[Entity:Marker]\n").unwrap();
    VisualConfig::compile("spans.ini", text, &rules.rules, &rules.symbols).unwrap()
}

// Each body and paired mask has its own horizontal crop offset. A wrong mask
// remains detectable even though every opaque shadow pixel is black.
struct Source {
    south_frames: u16,
}

impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let count = match name {
            "span.pal" => {
                let mut palette = vec![0; 768];
                for i in 1..=18 {
                    palette[i * 3] = i as u8;
                }
                return Ok(Some(Arc::<[u8]>::from(palette).into()));
            }
            "east.shp" => 18,
            "south.shp" => self.south_frames,
            _ => return Ok(None),
        };
        let mut bytes = Vec::new();
        for word in [0u16, count, 2, count * 2] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        let start = 8 + 24 * u32::from(count) * 2;
        for frame in 0..2 * count {
            for word in [frame % count, frame / count, 1, 1] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(&(start + u32::from(frame)).to_le_bytes());
        }
        bytes.extend((0..2 * count).map(|i| (i % count + 1) as u8));
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

fn assets(config: &VisualConfig) -> VisualAssets {
    VisualAssets::load(config, &Source { south_frames: 18 }, AssetLimits::default()).unwrap()
}

// Let the overlay path establish the real body, position, flags and mask.
// The test changes its picture without binding a simulation or peeking at Decks.
fn item(config: &VisualConfig, name: &str) -> Cached {
    let cell = CellCoord { x: 5, y: 4 };
    let terrain = TerrainIndex::new(&TerrainPacket {
        cells: vec![Cell {
            x: cell.x,
            y: cell.y,
            height: 2,
            blocked: false,
        }],
    });
    let record = OverlayRecord {
        cell,
        id: u8::MAX,
        name: Some(name.into()),
        data: None,
        wall: false,
        tiberium: false,
        crate_type: false,
        entity_selected: None,
    };
    let mut state = (config.clone(), assets(config));
    super::super::build(&[record], Some(&mut state), &terrain, None)
        .unwrap()
        .items
        .pop()
        .unwrap()
}

fn offset(frame: &SpriteFrame) -> [i32; 2] {
    [frame.offset_x, frame.offset_y]
}

#[test]
fn deck_pattern_uses_signed_xy_and_resolves_default_data_before_drawing() {
    let cfg = config(VISUALS);
    let x = cfg.decks.find("East", 0).unwrap();
    let y = cfg.decks.find("south", 0).unwrap();
    assert!(x.along_x && !y.along_x);
    assert!(std::ptr::eq(y, cfg.decks.find("SOUTH", 9).unwrap()));
    assert_eq!(initial(y, "south", 0), Shape::Intact(0));
    assert_eq!(initial(y, "SOUTH", 9), Shape::Intact(0));
    assert_eq!(initial(y, "South", 12), Shape::Intact(3));
    for (cy, row) in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 3, 0, 1], [1, 0, 3, 2]]
        .into_iter()
        .enumerate()
    {
        for (cx, expected) in row.into_iter().enumerate() {
            for (dx, dy) in [(0, 0), (-4, 0), (0, -8), (-8, -4), (12, 16)] {
                let cell = CellCoord {
                    x: cx as i32 + dx,
                    y: cy as i32 + dy,
                };
                assert_eq!(variant(cell, y), expected, "{cell:?}");
                assert_eq!(variant(cell, x), 0, "absent Pattern");
            }
        }
    }
}

#[test]
fn deck_strip_distinguishes_intact_draw_variation_from_an_explicit_frame() {
    let cfg = config(VISUALS);
    let mut bank = assets(&cfg);
    let style = cfg.decks.find("South", 0).unwrap();
    let original = bank.resolve_map_overlay(&cfg, "South", 9).unwrap().unwrap();
    let mask = original.shadow.as_ref().unwrap();
    let previous = offset(mask);
    let strip = Strip::load(style, &cfg, &mut bank).unwrap();
    let mut cached = item(&cfg, "South");
    let position = cached.body.position;
    assert_eq!(position, [5.5, 4.5, 26.0 / 32.0]);
    let tile = variant(CellCoord { x: 5, y: 4 }, style);
    assert_eq!(tile, 1);
    let varied = select(
        Status::Open,
        [Status::Open; 2],
        initial(style, "South", 0),
        tile,
    );
    assert_eq!(varied, Shape::Intact(1));
    strip.apply(varied, true, &mut cached);
    let body = cached.body.frame.clone();
    let shadow = cached.shadow.as_ref().unwrap();
    assert_eq!(body.rgba(), &[44, 0, 0, 255]);
    assert_eq!(offset(&body), [6, -1]);
    assert_eq!(offset(&shadow.frame), [previous[0] - 15, previous[1] + 7]);
    assert_eq!(shadow.position, position);
    assert_eq!(cached.body.position, position);
    assert!(!shadow.ignore_fog && !shadow.pickable);
    assert!(!Arc::ptr_eq(&shadow.frame, mask));

    let explicit = initial(style, "South", 10);
    assert_eq!(explicit, varied);
    strip.apply(explicit, false, &mut cached);
    assert!(Arc::ptr_eq(&body, &cached.body.frame));
    assert_eq!(offset(&cached.shadow.as_ref().unwrap().frame), [6 - 15, 7]);
    assert_eq!(cached.shadow.as_ref().unwrap().position, position);
    // Neither the overlay's cached mask nor any subsequent strip shifts twice.
    let again = bank.resolve_map_overlay(&cfg, "South", 9).unwrap().unwrap();
    assert!(Arc::ptr_eq(again.shadow.as_ref().unwrap(), mask));
    assert_eq!(offset(mask), previous);
    assert_eq!(previous, [5, 0]);
    Strip::load(style, &cfg, &mut bank)
        .unwrap()
        .apply(Shape::Intact(0), true, &mut cached);
    assert_eq!(offset(&cached.shadow.as_ref().unwrap().frame), [5 - 15, 7]);
}

#[test]
fn deck_neighbour_changes_face_the_break_and_never_substitute_a_gap_for_damage() {
    use Status::{Cracked, Missing, Open, Unknown};
    let cfg = config(VISUALS);
    let mut bank = assets(&cfg);
    for (name, expected, delta) in [
        ("East", [4, 5, 6, 7, 8], [0, 0]),
        ("South", [14, 13, 15, 17, 16], [-15, 7]),
    ] {
        let style = cfg.decks.find(name, 0).unwrap();
        let strip = Strip::load(style, &cfg, &mut bank).unwrap();
        let mut cached = item(&cfg, name);
        for (j, (own, sides, shape)) in [
            (Open, [Cracked, Open], Shape::Transition(0)),
            (Open, [Open, Cracked], Shape::Transition(1)),
            (Cracked, [Open, Open], Shape::Cracked),
            (Open, [Missing, Cracked], Shape::End(0)),
            (Open, [Cracked, Missing], Shape::End(1)),
        ]
        .into_iter()
        .enumerate()
        {
            let data = expected[j];
            assert_eq!(initial(style, name, data), shape);
            let selected = select(own, sides, Shape::Intact(0), 2);
            assert_eq!(selected, shape);
            strip.apply(selected, true, &mut cached);
            assert_eq!(cached.body.frame.rgba(), &[4 * (data + 1), 0, 0, 255]);
            let shadow = cached.shadow.as_ref().unwrap();
            assert_eq!(
                offset(&shadow.frame),
                [i32::from(data) - 4 + delta[0], delta[1]]
            );
            assert_eq!(shadow.position, cached.body.position);
        }
    }

    let base = Shape::Intact(0);
    assert_eq!(select(Open, [Unknown, Unknown], base, 3), Shape::Intact(3));
    assert_eq!(select(Open, [Cracked, Cracked], base, 3), Shape::Cracked);
    assert_eq!(select(Open, [Missing, Missing], base, 3), Shape::Cracked);
    assert_eq!(
        select(Open, [Unknown, Cracked], Shape::Transition(0), 0),
        Shape::Cracked
    );
    assert_eq!(
        select(Open, [Open, Open], Shape::Transition(1), 0),
        Shape::Transition(1)
    );
    assert_eq!(select(Open, [Open, Open], Shape::End(0), 0), Shape::End(0));
    let run = [Open, Open, Missing, Missing, Open, Open];
    let shapes: [Shape; 4] =
        std::array::from_fn(|i| select(run[i + 1], [run[i], run[i + 2]], base, 0));
    assert_eq!(
        shapes,
        [Shape::End(1), Shape::Missing, Shape::Missing, Shape::End(0)]
    );
}

#[test]
fn deck_heads_follow_only_the_inner_span_and_restore_the_authored_frame() {
    use Status::{Cracked, Missing, Open, Unknown};
    let cfg = config(
        &VISUALS
            .replace("Axis=X", "Axis=X\nHeads=East:9,East:10,East:11,East:12")
            .replace("Axis=Y", "Axis=Y\nHeads=South:1,South:2,South:3,South:4"),
    );
    let mut bank = assets(&cfg);
    for (name, pairs) in [("East", [[9, 10], [11, 12]]), ("South", [[1, 2], [3, 4]])] {
        let style = cfg.decks.find(name, 0).unwrap();
        let strip = Strip::load(style, &cfg, &mut bank).unwrap();
        let mut cached = item(&cfg, name);
        for (side, pair) in pairs.into_iter().enumerate() {
            let base = initial(style, name, pair[0]);
            let damaged = initial(style, name, pair[1]);
            assert_eq!(base, Shape::Head(side, false));
            assert_eq!(damaged, Shape::Head(side, true));
            for (own, outer, inner, broken) in [
                (Open, Missing, Open, false),
                (Open, Cracked, Unknown, false),
                (Open, Unknown, Missing, true),
                (Open, Open, Cracked, true),
                (Open, Open, Open, false),
                (Cracked, Open, Open, true),
                (Open, Open, Open, false),
            ] {
                let mut neighbours = [inner; 2];
                neighbours[side] = outer;
                let shape = select(own, neighbours, base, 3);
                assert_eq!(shape, Shape::Head(side, broken));
                strip.apply(shape, true, &mut cached);
                let data = pair[usize::from(broken)];
                assert_eq!(cached.body.frame.rgba(), &[4 * (data + 1), 0, 0, 255]);
                let [x, y] = style.shadow_offset;
                assert_eq!(
                    offset(&cached.shadow.as_ref().unwrap().frame),
                    [i32::from(data) - 4 + x, y]
                );
            }
            // An explicitly broken map frame is preserved even on a healthy span.
            assert_eq!(select(Open, [Open; 2], damaged, 0), damaged);
            assert_eq!(select(Missing, [Open; 2], base, 0), Shape::Missing);
        }
    }
}

#[test]
fn deck_missing_optional_sheet_fails_on_use_and_short_sheet_fails_on_load() {
    let text = VISUALS.replace("Ends=South:17,South:16", "Ends=South:17,MissingTip:0")
        + "[MapOverlayVisual:MissingTip]\nImage=missing.shp\nPalette=span.pal\n";
    let cfg = config(&text);
    let mut bank = assets(&cfg);
    assert!(Strip::load(cfg.decks.find("East", 0).unwrap(), &cfg, &mut bank).is_ok());
    let Err(error) = Strip::load(cfg.decks.find("South", 0).unwrap(), &cfg, &mut bank) else {
        panic!("unavailable positive end accepted");
    };
    assert_eq!(error.section, "MapOverlayVisual:MissingTip");
    assert!(error.message.contains("frame 0"));

    let Err(error) = VisualAssets::load(&cfg, &Source { south_frames: 17 }, AssetLimits::default())
    else {
        panic!("the last body frame would read a shadow");
    };
    assert_eq!(error.source, "south.shp");
    assert!(error.message.contains("shadow half"), "{error}");
}
