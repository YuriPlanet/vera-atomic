// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::VisualConfig;
use crate::ini::IniError;

const RULES: &str = "[Counter:Wear]
Scope=Entity
Min=0
Initial=2
Max=12
[Counter:Weather]
Scope=Global
Min=0
Initial=0
Max=15
";
const IMAGES: &str = "[MapOverlayVisual:SpanEast,SpanSouth]
Image={name}.shp
Palette=iso.pal
Start=7
Frames=18
[MapOverlayVisual:BreakLeft,BreakRight]
Image={name}.shp
Palette=iso.pal
";
const X: &str = "[DeckVisual:Road]
Axis=X
Intact=spaneast:0
Transitions=SpanEast:4,SpanEast:5
Cracked=SpanEast:6
Ends=BreakLeft:0,BreakRight:0
";
const Y: &str = "[DeckVisual:Rail]
Axis=Y
Intact=SpanSouth:9,SpanSouth:10,SpanSouth:11,SpanSouth:12
Transitions=SpanSouth:14,SpanSouth:13
Cracked=SpanSouth:15
Ends=SpanSouth:17,SpanSouth:16
Pattern=0,1,2,3,3,2,1,0,2,3,0,1,1,0,3,2
DamageCounter=Wear
DamageAt=3
ShadowOffset=-15,7
DefaultData=0
";
const LOW: &str = "[DeckVisual:Low]
Axis=Y
Intact=Plain:1,Alt:1
Transitions=Tn:1,Tp:1
Cracked=Split:1
Ends=En:1,Ep:1
Heads=Hn:1,Bn:1,Hp:1,bp:1
LaneData=0,2
Pattern=0,1,0,1,1,0,1,0,0,0,1,1,1,1,0,0
DamageCounter=Wear
DamageAt=3
ShadowOffset=-11,7
[MapOverlayVisual:Plain,Alt,Tn,Tp,Split,En,Ep,Hn,Bn,Hp]
Image={name}.shp
Palette=iso.pal
Frames=3
[MapOverlayVisual:Bp]
Image=bp.shp
Palette=iso.pal
Frames=3
";

fn parse(text: &str) -> Result<VisualConfig, IniError> {
    let rules = engine_schema::compile_ini("rules", RULES).unwrap();
    VisualConfig::compile(
        "deck.ini",
        &format!("{text}{IMAGES}"),
        &rules.rules,
        &rules.symbols,
    )
}

#[test]
fn deck_frames_resolve_forward_aliases_and_share_one_style() {
    let cfg = parse(&format!("{X}{Y}")).unwrap();
    let east = cfg.decks.find("SPANEAST", 0).unwrap();
    assert!(east.along_x);
    assert!(east.heads.is_none());
    assert_eq!(east.intact.len(), 1);
    assert_eq!(east.intact[0].name, "SpanEast");
    assert_eq!(east.transitions.each_ref().map(|a| a.data), [4, 5]);
    assert_eq!(east.cracked.data, 6);
    assert_eq!(
        east.ends.each_ref().map(|a| a.name.as_str()),
        ["BreakLeft", "BreakRight"]
    );
    assert_eq!(
        (east.pattern, east.damage, east.shadow_offset),
        (None, None, [0, 0])
    );
    for (image, frame) in [
        ("SpanEast", 4),
        ("SpanEast", 5),
        ("SpanEast", 6),
        ("BREAKLEFT", 0),
        ("breakright", 0),
    ] {
        assert!(std::ptr::eq(east, cfg.decks.find(image, frame).unwrap()));
    }

    let south = cfg.decks.find("spansouth", 0).unwrap();
    assert!(!south.along_x);
    assert_eq!(
        south.intact.iter().map(|a| a.data).collect::<Vec<_>>(),
        [9, 10, 11, 12]
    );
    assert_eq!(south.transitions.each_ref().map(|a| a.data), [14, 13]);
    assert_eq!(south.ends.each_ref().map(|a| a.data), [17, 16]);
    assert_eq!(
        south.pattern.unwrap(),
        [0, 1, 2, 3, 3, 2, 1, 0, 2, 3, 0, 1, 1, 0, 3, 2]
    );
    assert_eq!(south.shadow_offset, [-15, 7]);
    let rules = engine_schema::compile_ini("rules", RULES).unwrap();
    assert_eq!(
        south.damage,
        Some((rules.symbols.counter("Wear").unwrap(), 3))
    );
    for byte in 9..=17 {
        assert!(std::ptr::eq(
            south,
            cfg.decks.find("SpanSouth", byte).unwrap()
        ));
    }
    for (image, frame) in [
        ("spaneast", 1),
        ("SpanEast", 17),
        ("SpanSouth", 1),
        ("Missing", 0),
    ] {
        assert!(cfg.decks.find(image, frame).is_none());
    }
    assert!(parse("").unwrap().decks.find("SpanSouth", 0).is_none());
}

#[test]
fn deck_visual_rejects_malformed_duplicate_and_conflicting_mappings() {
    for (from, to) in [
        ("DeckVisual:Road", "DeckVisual:"),
        ("DeckVisual:Road", "DeckVisual:Road:More"),
        ("Axis=X", "Axis=Z"),
        ("Intact=spaneast:0", "Intact="),
        ("Intact=spaneast:0", "Intact=SpanEast"),
        ("Intact=spaneast:0", "Intact=spaneast:0,SpanEast:0"),
        (
            "Intact=spaneast:0",
            "Intact=spaneast:0,spaneast:1,spaneast:2,spaneast:3,spaneast:8",
        ),
        ("SpanEast:4,SpanEast:5", "SpanEast:4"),
        ("Cracked=SpanEast:6", "Cracked=SpanEast:6,SpanEast:7"),
        ("Cracked=SpanEast:6", "Cracked=SpanEast:4"),
        ("Cracked=SpanEast:6", "Cracked=SpanEast:256"),
        ("Cracked=SpanEast:6", "Cracked=SpanEast:18"),
        ("Cracked=SpanEast:6", "Cracked=Absent:1"),
        ("Cracked=SpanEast:6\n", ""),
        ("BreakRight:0", "BREAKLEFT:0"),
        ("BreakRight:0", "BreakRight:1"),
        ("BreakRight:0", "BreakRight:0,SpanEast:1"),
    ] {
        let text = X.replace(from, to);
        let error = parse(&text).unwrap_err();
        assert_eq!(error.source, "deck.ini");
        assert!(
            error.line > 0 && error.section.starts_with("DeckVisual:"),
            "{error}"
        );
    }
    for extra in [
        "Axis=X",
        "Unknown=yes",
        "DefaultData=0",
        "DefaultData=18",
        "DefaultData=256",
    ] {
        assert!(parse(&format!("{X}{extra}\n")).is_err(), "{extra}");
    }
    for second in [
        Y.replace("Rail", "road"),
        Y.replace("SpanSouth:17", "BreakRight:0"),
        Y.replace("SpanSouth:9", "SpanEast:7"),
        Y.replace("DefaultData=0", "DefaultData=10"),
    ] {
        assert!(parse(&format!("{X}{second}")).is_err(), "{second}");
    }
}

#[test]
fn deck_visual_validates_counter_range_pattern_and_shadow_offsets() {
    for extra in [
        "DamageCounter=Wear",
        "DamageAt=3",
        "DamageCounter=Weather\nDamageAt=3",
        "DamageCounter=Missing\nDamageAt=3",
        "DamageCounter=Wear\nDamageAt=2",
        "DamageCounter=Wear\nDamageAt=13",
        "DamageCounter=Wear\nDamageAt=1.5",
        "Pattern=0,0,0",
        "Pattern=0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1",
        "Pattern=0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0",
        "ShadowOffset=0",
        "ShadowOffset=-257,0",
        "ShadowOffset=0,2147483648",
    ] {
        let err = parse(&format!("{X}{extra}\n")).unwrap_err();
        assert_eq!(err.section, "DeckVisual:Road");
        assert!(err.line > X.lines().count(), "{extra}: {err}");
    }
    assert!(parse(&Y.replace("DamageAt=3", "DamageAt=12")).is_ok());
    let err = parse(&Y.replace("SpanSouth:11", "SpanSouth:18")).unwrap_err();
    assert_eq!(err.line, 3);
    assert!(err.message.contains("SpanSouth:18"));
}

#[test]
fn deck_variants_require_visible_depth_writers_without_restricting_other_overlays() {
    let extra = "[MapOverlayVisual:Tip]\nImage=tip.shp\nPalette=iso.pal\n";
    let deck = X.replace("BreakRight:0", "Tip:0");
    for flags in ["DepthOnly=yes", "WriteDepth=no", "DepthMode=Ground"] {
        let overlay = format!("{extra}{flags}\n");
        assert!(parse(&format!("{X}{overlay}")).is_ok(), "{flags}");
        let err = parse(&format!("{deck}{overlay}")).unwrap_err();
        assert_eq!(err.section, "DeckVisual:Road");
        assert_eq!(err.line, 6);
        assert!(err.message.contains("Tip:0"), "{err}");
        assert!(
            err.message.contains("DepthOnly=no and WriteDepth=yes"),
            "{err}"
        );
    }
    for flags in [
        "DepthMode=Ground\nWriteDepth=yes",
        "DepthMode=Vertical\nDepthOnly=no",
        "DepthMode=Flat",
    ] {
        parse(&format!("{deck}{extra}{flags}\n")).unwrap();
    }
}

#[test]
fn deck_lane_data_compiles_complete_and_independent_strips_including_heads() {
    for (extra, expected) in [
        ("", false),
        ("\nLaneAnchor=Cell", false),
        ("\nLaneAnchor=Center", true),
    ] {
        let cfg = parse(&LOW.replace("LaneData=0,2", &format!("LaneData=0,2{extra}"))).unwrap();
        for lane in 0..=2 {
            assert_eq!(cfg.decks.find("Bn", lane).unwrap().center_lanes, expected);
        }
    }
    let cfg = parse(LOW).unwrap();
    let center = cfg.decks.find("plain", 1).unwrap();
    assert_eq!(cfg.decks.styles.len(), 3);
    for byte in [0, 1, 2] {
        let lane = cfg.decks.find("Bp", byte).unwrap();
        assert_eq!(std::ptr::eq(lane, center), byte == 1);
        assert!(!lane.along_x);
        assert_eq!(lane.pattern, center.pattern);
        assert_eq!(lane.damage, center.damage);
        assert_eq!(lane.shadow_offset, [-11, 7]);
        let [[hn, bn], [hp, bp]] = lane.heads.as_ref().unwrap();
        let images = [
            &lane.intact[0],
            &lane.intact[1],
            &lane.transitions[0],
            &lane.transitions[1],
            &lane.cracked,
            &lane.ends[0],
            &lane.ends[1],
            hn,
            bn,
            hp,
            bp,
        ];
        assert_eq!(
            images.map(|a| a.name.as_str()),
            [
                "Plain", "Alt", "Tn", "Tp", "Split", "En", "Ep", "Hn", "Bn", "Hp", "Bp"
            ]
        );
        for image in images {
            assert_eq!(image.data, byte);
            assert!(std::ptr::eq(
                lane,
                cfg.decks.find(&image.name, byte).unwrap()
            ));
            assert!(cfg.decks.find(&image.name, 3).is_none());
        }
    }
    let cfg = parse(&format!(
        "{X}Heads=SpanEast:8,SpanEast:9,SpanEast:10,SpanEast:11\n"
    ))
    .unwrap();
    let heads = cfg
        .decks
        .find("SpanEast", 11)
        .unwrap()
        .heads
        .as_ref()
        .unwrap();
    assert_eq!(
        heads.each_ref().map(|pair| pair.each_ref().map(|a| a.data)),
        [[8, 9], [10, 11]]
    );
}

#[test]
fn deck_lane_data_checks_every_head_frame_and_conflicts_across_groups() {
    for (from, to) in [
        ("LaneData=0,2", "LaneData="),
        ("LaneData=0,2", "LaneAnchor=Center"),
        ("LaneData=0,2", "LaneData=0,2\nLaneAnchor=Corner"),
        ("LaneData=0,2", "LaneData=256"),
        ("LaneData=0,2", "LaneData=0,2,"),
        ("LaneData=0,2", "LaneData=1"),
        ("LaneData=0,2", "LaneData=0,0"),
        ("LaneData=0,2", "LaneData=2\nDefaultData=0"),
        ("Hp:1,bp:1", "Hp:1"),
        ("Hp:1,bp:1", "Hp:1,bp:1,SpanEast:1"),
        ("bp:1", "Missing:1"),
        ("bp:1", "BP:2"),
        ("bp:1", "PLAIN:1"),
        ("bp:1", "PLAIN:2"),
        ("Alt:1", "Alt:0"),
    ] {
        let err = parse(&LOW.replace(from, to)).unwrap_err();
        assert_eq!(err.section, "DeckVisual:Low", "{to}: {err}");
    }
    let short = LOW.replace(
        "Image=bp.shp\nPalette=iso.pal\nFrames=3",
        "Image=bp.shp\nPalette=iso.pal\nFrames=2",
    );
    let err = parse(&short).unwrap_err();
    assert_eq!(err.line, 8);
    assert!(err.message.contains("Bp:2"), "{err}");
    assert!(parse(&short.replace("LaneData=0,2", "LaneData=0")).is_ok());

    let other = X.replace("BreakRight:0", "Bp:2");
    for text in [format!("{LOW}{other}"), format!("{other}{LOW}")] {
        let err = parse(&text).unwrap_err();
        assert!(err.message.contains("duplicate deck frame Bp:2"), "{err}");
    }
}
