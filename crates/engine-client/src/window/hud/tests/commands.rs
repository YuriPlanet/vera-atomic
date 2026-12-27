// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::pack_hud::hud_id;

#[test]
fn group_commands_are_validated_from_ini() {
    let rules = compile_ini("canvas-state-rules.ini", RULES).unwrap();
    for (name, valid) in [
        ("Group1", true),
        ("Group2", true),
        ("Group0", true),
        ("Group10", false),
    ] {
        let text = format!(
            "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Group\n[UiWidget:Group]\nType=Button\nAction=CommandAction({name})\nW=30\nH=30\n"
        );
        let config = CanvasConfig::compile("group.ini", &text, &rules.symbols).unwrap();
        assert_eq!(
            CanvasState::new(config, CanvasAssets::default()).is_ok(),
            valid,
            "{name}"
        );
    }
}

#[test]
fn skirmish_pack_group_buttons_compile_and_are_hittable() {
    use crate::ui_canvas::{Action, Widget, layout::CanvasLayout};
    use engine_schema::{RuleSources, compile_layers};
    use std::path::PathBuf;

    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let source = crate::ini::read_bundle(&pack.join("ui-layout.ini"), 1024 * 1024).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &source, &rules.symbols).unwrap();
    CanvasState::new(config.clone(), CanvasAssets::default()).unwrap();
    for side in [0, 5, 9] {
        for width in [520u32, 640, 800, 1160] {
            for network in [false, true] {
                let layout=CanvasLayout::resolve_session(&config,[width,620], side,network,|id| {
                    !matches!(&config.node(id).unwrap().widget,Widget::Overlay(overlay) if !overlay.initially_open)
                }).unwrap();
                let bar = layout
                    .nodes
                    .iter()
                    .find(|p| config.node(p.id).unwrap().name == hud_id(side, "command_row"))
                    .unwrap();
                let order = [
                    "Group1",
                    "Group2",
                    "Group3",
                    "",
                    "Guard",
                    "Deploy",
                    "AttackMove",
                    "Stop",
                    "",
                    "-",
                    "",
                    "SelectType",
                    "Cheer",
                    "Beacon",
                ];
                for (i, expected) in order.into_iter().enumerate() {
                    let x = bar.rect[0] + (28. + 52. * i as f32) * layout.scale;
                    let p = [x + 26. * layout.scale, bar.rect[1] + 12. * layout.scale];
                    let complete = x + (52. + 28.) * layout.scale <= bar.rect[2] + 0.001;
                    let placement=layout.hit(p,|id|matches!(&config.node(id).unwrap().widget,Widget::Button(b) if matches!(b.action,Action::Unavailable|Action::CommandAction(_))));
                    let actual = placement.and_then(|id| match &config.node(id)?.widget {
                        Widget::Button(b) => match &b.action {
                            Action::CommandAction(name) => Some(name.as_str()),
                            Action::Unavailable => Some("-"),
                            _ => None,
                        },
                        _ => None,
                    });
                    let want =
                        (!expected.is_empty() && complete && (network || expected != "Beacon"))
                            .then_some(expected);
                    assert_eq!(
                        actual, want,
                        "side={side} network={network} width={width} slot={i}"
                    );
                }
            }
        }
        let layout = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            !matches!(&config.node(id).unwrap().widget, Widget::Overlay(overlay) if !overlay.initially_open)
        }).unwrap();
        for name in ["Group1", "Group2", "Group3"] {
            let matches: Vec<_> = layout.nodes.iter().filter(|placed| {
                let [left, top, right, bottom] = placed.rect;
                let [clip_left, clip_top, clip_right, clip_bottom] = placed.clip;
                right.min(clip_right) > left.max(clip_left)
                    && bottom.min(clip_bottom) > top.max(clip_top)
                    && matches!(&config.node(placed.id).unwrap().widget,
                        Widget::Button(button) if button.action == Action::CommandAction(name.into()))
            }).collect();
            assert_eq!(matches.len(), 1, "side {side} must have one visible {name}");
            let placed = matches[0];
            let rect = placed.rect;
            let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            assert_eq!(
                layout.hit(center, |id| matches!(
                    config.node(id).unwrap().widget,
                    Widget::Button(_)
                )),
                Some(placed.id)
            );
        }
    }
}

#[test]
fn local_beacon_options_are_checked_and_default_off() {
    let rules = compile_ini("canvas-rules", RULES).unwrap();
    let parse = |fields: &str| {
        CanvasConfig::compile(
            "comms",
            &format!(
                "[UiLayouts]\nDefault=Main\n{fields}\n[UiLayout:Main]\nRoots=R\n[UiContainer:R]\nW=Fill\nH=Fill\n"
            ),
            &rules.symbols,
        )
    };
    assert_eq!(
        parse("").unwrap().comms,
        crate::ui_canvas::LocalComms::default()
    );
    for bad in [
        "LocalChat=perhaps",
        "BeaconLimit=17",
        "ReplaceOldestBeacon=yes",
        "BeaconLimit=3\nBeaconImage=Missing",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    assert!(
        parse("LocalChat=yes\nBeaconLimit=3\nReplaceOldestBeacon=yes")
            .unwrap()
            .comms
            .chat
    );
}
