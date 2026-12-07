// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::config::infantry::ACTION_NAMES;

fn config(text: &str, compiled: &engine_schema::Compilation) -> VisualConfig {
    VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap()
}

#[test]
fn all_actions_are_authored_and_eight_and_thirty_two_facing_phases_agree() {
    let compiled = rules();
    let mut text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Rig\n[Sequence:Rig]\nFacingCount=8\n".to_string();
    for name in ACTION_NAMES {
        text.push_str(&format!("Action.{name}.Start=0\nAction.{name}.Stride=1\n"));
    }
    let eight = config(&text, &compiled);
    let template = compiled.symbols.template("Tank").unwrap().0;
    let sequence = eight
        .definition(template)
        .unwrap()
        .infantry
        .as_ref()
        .unwrap();
    assert_eq!(sequence.actions.iter().flatten().count(), 42);
    let ready = sequence.layout(0).unwrap();
    assert_eq!(sequence.frame(ready, 0, 0), Some(5));
    assert_eq!(sequence.frame(ready, 8192, 0), Some(4));
    let thirty_two = config(&text.replace("FacingCount=8", "FacingCount=32"), &compiled);
    let sequence32 = thirty_two
        .definition(template)
        .unwrap()
        .infantry
        .as_ref()
        .unwrap();
    let ready32 = sequence32.layout(0).unwrap();
    for step in 0..32_u16 {
        assert_eq!(
            sequence.frame(ready, step * 2048, 0).unwrap(),
            sequence32.frame(ready32, step * 2048, 0).unwrap() / 4
        );
    }
    let invalid = text.replace("FacingCount=8", "FacingCount=8\nFacingMap=0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0");
    assert!(VisualConfig::compile("v", &invalid, &compiled.rules, &compiled.symbols).is_err());
}

#[test]
fn overlapping_and_directionless_actions_validate_and_resolve_reachable_frames() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Rig\n[Sequence:Rig]\nAction.Ready.Frames=3\nAction.Ready.Stride=1\nAction.Walk.Start=10\nAction.Walk.Frames=3\nAction.Walk.Stride=0\n";
    let config = config(text, &compiled);
    let mut palette = vec![0; 768];
    for i in 0..64 {
        palette[i * 3] = i as u8;
    }
    let source = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 13])),
        ("unit.pal".into(), palette),
    ]));
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let mut unit = entity(compiled.symbols.template("Tank").unwrap().0, false);
    let first = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::Action {
                action: 0,
                elapsed_frames: 2,
            },
        )
        .unwrap()
        .frame;
    unit.facing = 8192;
    let second = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::Action {
                action: 0,
                elapsed_frames: 2,
            },
        )
        .unwrap()
        .frame;
    assert_ne!(first.rgba(), second.rgba());
    let walk = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::Action {
                action: 3,
                elapsed_frames: 2,
            },
        )
        .unwrap()
        .frame;
    unit.facing = 0;
    let same = assets
        .resolve_frame(
            &config,
            &unit,
            VisualPose::Action {
                action: 3,
                elapsed_frames: 2,
            },
        )
        .unwrap()
        .frame;
    assert!(Arc::ptr_eq(&walk, &same));
    let short = Source(BTreeMap::from([
        ("unit.shp".into(), shp_frames(&[[1, 1]; 12])),
        ("unit.pal".into(), vec![0; 768]),
    ]));
    assert!(VisualAssets::load(&config, &short, AssetLimits::default()).is_err());
}

#[test]
fn explicit_facing_table_preserves_legacy_eight_direction_frames_at_every_boundary() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nSequence=Rig\n[Sequence:Rig]\nFacingCount=8\nFacingMap=6,6,6,6,7,7,7,7,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5\nAction.Ready.Stride=1\nAction.Ready.FacingOffset=64512\n";
    let config = config(text, &compiled);
    let sequence = config
        .definition(compiled.symbols.template("Tank").unwrap().0)
        .unwrap()
        .infantry
        .as_ref()
        .unwrap();
    let action = sequence.layout(0).unwrap();
    let legacy = crate::visuals::FrameLayout {
        facing_offset: 0,
        ..action
    };
    for facing in 0..=u16::MAX {
        assert_eq!(
            sequence.frame(action, facing, 0),
            legacy.frame(facing, 0),
            "facing {facing}"
        );
    }
}
