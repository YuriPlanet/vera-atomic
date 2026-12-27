// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::ui_canvas::{Action, CanvasConfig, ScaleMode, Widget, layout::CanvasLayout};
use engine_schema::{RuleSources, compile_layers};
use std::path::PathBuf;

#[test]
fn skirmish_pack_layout_uses_available_height() {
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = engine_client::ini::read_bundle(&pack.join("ui-layout.ini"), 1024 * 1024).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &text, &rules.symbols).unwrap();
    assert_eq!(config.scale_mode, ScaleMode::Integer);
    assert_eq!(config.integer_min_viewport, Some([520, 360]));
    for (side, theme) in [(0, "Allied"), (8, "Soviet"), (9, "Yuri")] {
        let node = |name: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id
        };
        for (viewport, expected) in [
            ([640, 480], 4),
            ([1160, 480], 4),
            ([1160, 620], 7),
            ([1160, 800], 10),
            ([1920, 1080], 16),
        ] {
            let layout = CanvasLayout::resolve(&config, viewport, side).unwrap();
            let sidebar = layout.node(node(&format!("{theme}Side"))).unwrap();
            assert_eq!(
                sidebar.rect[2] - sidebar.rect[0],
                168.0,
                "{theme} {viewport:?}"
            );
            assert_eq!(sidebar.rect[2], viewport[0] as f32);
            let grid = layout.node(node(&format!("{theme}Slots"))).unwrap();
            assert_eq!(layout.scale, 1.0, "{theme} {viewport:?}");
            assert_eq!(
                grid.grid.unwrap().full_rows,
                expected,
                "{theme} {viewport:?}"
            );
            let footer = layout.node(node(&format!("{theme}FooterArt"))).unwrap();
            let tail = layout.node(node(&format!("{theme}TailArt"))).unwrap();
            assert_eq!(footer.rect[1], grid.grid.unwrap().last_row_bottom);
            assert_eq!(tail.rect[1], footer.rect[3]);
            assert_eq!(tail.rect[3], viewport[1] as f32);
            assert_eq!(tail.rect[3], tail.clip[3]);
            for name in ["Prev", "Next"] {
                let id = node(&format!("{theme}{name}"));
                let control = layout.node(id).unwrap();
                let Widget::Button(button) = &config.node(id).unwrap().widget else {
                    panic!("{name} must be a button")
                };
                assert!(
                    matches!(button.action, Action::ScrollSlotGrid { grid, delta } if grid == node(&format!("{theme}Slots")) && delta == if name == "Prev" { -1 } else { 1 })
                );
                assert_eq!(control.rect[2] - control.rect[0], 46.0);
                assert_eq!(
                    control.rect[3] - control.rect[1],
                    if theme == "Allied" { 25.0 } else { 27.0 }
                );
                assert_eq!(control.rect, control.clip, "{theme} {viewport:?} {name}");
                let point = [
                    (control.rect[0] + control.rect[2]) * 0.5,
                    (control.rect[1] + control.rect[3]) * 0.5,
                ];
                assert_eq!(
                    layout.hit(point, |other| matches!(
                        config.node(other).unwrap().widget,
                        Widget::Button(_) | Widget::Slider(_)
                    )),
                    Some(id),
                    "{theme} {viewport:?} {name}"
                );
            }
            let settings = layout.node(node("SettingsOverlay")).unwrap();
            assert!(settings.rect[0] >= 0.0 && settings.rect[1] >= 0.0);
            assert!(
                settings.rect[2] <= viewport[0] as f32 && settings.rect[3] <= viewport[1] as f32
            );
            for name in ["Tab0Btn", "Tab1Btn", "Tab2Btn", "Tab3Btn"] {
                let control = layout.node(node(&format!("{theme}{name}"))).unwrap();
                assert_eq!(control.rect, control.clip, "{theme} {viewport:?} {name}");
            }
            let diplomacy = node(&format!("{theme}Diplomacy"));
            assert!(matches!(
                config.node(diplomacy).unwrap().widget,
                Widget::Button(_)
            ));
            let placed = layout.node(diplomacy).unwrap();
            assert_eq!(placed.rect[2] - placed.rect[0], 72.0);
            let center = [
                (placed.rect[0] + placed.rect[2]) / 2.0,
                (placed.rect[1] + placed.rect[3]) / 2.0,
            ];
            assert_eq!(
                layout.hit(center, |other| matches!(
                    config.node(other).unwrap().widget,
                    Widget::Button(_)
                )),
                Some(diplomacy)
            );
            let id = node(&format!("{theme}Options"));
            let Widget::Button(button) = &config.node(id).unwrap().widget else {
                panic!("{theme}Options must be a button");
            };
            assert!(
                matches!(button.action, Action::ToggleOverlay(target) if target == node("SettingsOverlay"))
            );
            let placed = layout.node(id).unwrap();
            assert_eq!(placed.rect[2] - placed.rect[0], 72.0);
            let center = [
                (placed.rect[0] + placed.rect[2]) / 2.0,
                (placed.rect[1] + placed.rect[3]) / 2.0,
            ];
            assert_eq!(
                layout.hit(center, |other| matches!(
                    config.node(other).unwrap().widget,
                    Widget::Button(_)
                )),
                Some(id)
            );
            assert!(
                !config
                    .nodes
                    .iter()
                    .any(|node| node.name == "ReadoutPlate" || node.name == "PowerSummary")
            );
            let power_id = node(&format!("{theme}PowerBar"));
            let Widget::CounterBar(power) = &config.node(power_id).unwrap().widget else {
                panic!("power bar")
            };
            assert_eq!(power.end_at_grid, Some(grid.id));
            assert_eq!(power.segment_style.as_ref().unwrap().frames, [0, 1, 2, 3]);
            let power_rect = layout.node(power_id).unwrap().rect;
            assert_eq!(power_rect[1], grid.rect[1]);
            assert!(power_rect[3] >= grid.grid.unwrap().last_row_bottom);
            let hints = layout.node(node("Readout")).unwrap();
            assert!(hints.rect[0] >= layout.tactical[0] && hints.rect[1] >= layout.tactical[1]);
            assert!(hints.rect[2] <= layout.tactical[2] && hints.rect[3] <= layout.tactical[3]);
            let radar_id = node(&format!("{theme}Radar"));
            let radar = layout.node(radar_id).unwrap();
            let Widget::Minimap(spec) = &config.node(radar_id).unwrap().widget else {
                panic!("{theme} radar")
            };
            let content = spec.content_rect(radar.rect, layout.scale);
            assert!(
                (content[2] - content[0] - 140.0 * layout.scale).abs() < 1.1,
                "{theme} {viewport:?} content={content:?} scale={}",
                layout.scale
            );
            assert!(
                (content[3] - content[1] - 108.0 * layout.scale).abs() < 1.1,
                "{theme} {viewport:?} content={content:?} scale={}",
                layout.scale
            );
        }
        let small = CanvasLayout::resolve(&config, [320, 200], side).unwrap();
        assert!((small.scale - 200.0 / 360.0).abs() < 0.0001);
        for name in [
            "Continue",
            "PlayPage",
            "AudioPage",
            "DeveloperPage",
            "AudioBack",
            "PlayBack",
            "DeveloperBack",
            "Pause",
            "Slower",
            "Faster",
            "ToggleFx",
            "ToggleEva",
            "FxVolume",
            "EvaVolume",
            "ScoreVolume",
            "Inspector",
            "Reload",
            "Help",
            "Exit",
            "Orders",
        ] {
            let id = node(name);
            let pane = match name {
                "Pause" | "Slower" | "Faster" | "Orders" | "PlayBack" => Some("PlayPane"),
                "ToggleFx" | "ToggleEva" | "FxVolume" | "EvaVolume" | "ScoreVolume"
                | "AudioBack" => Some("AudioPane"),
                "Inspector" | "Reload" | "DeveloperBack" => Some("DeveloperPane"),
                _ => None,
            };
            let small = CanvasLayout::resolve_filtered(&config, [320, 200], side, |id| {
                !["PlayPane", "AudioPane", "DeveloperPane"]
                    .iter()
                    .any(|&key| node(key) == id && Some(key) != pane)
            })
            .unwrap();
            let placed = small.node(id).unwrap();
            assert_eq!(placed.rect, placed.clip, "{theme} {name}");
            assert!(
                placed.rect[0] >= 0.0 && placed.rect[1] >= 0.0,
                "{theme} {name}"
            );
            assert!(
                placed.rect[2] <= 320.0 && placed.rect[3] <= 200.0,
                "{theme} {name}"
            );
            let center = [
                (placed.rect[0] + placed.rect[2]) / 2.0,
                (placed.rect[1] + placed.rect[3]) / 2.0,
            ];
            assert_eq!(
                small.hit(center, |other| {
                    matches!(
                        &config.node(other).unwrap().widget,
                        Widget::Button(_) | Widget::Slider(_)
                    )
                }),
                Some(id),
                "{theme} {name}"
            );
        }
        let settings_id = node("SettingsOverlay");
        let compact =
            CanvasLayout::resolve_filtered(&config, [420, 360], side, |id| id != settings_id)
                .unwrap();
        assert!((compact.scale - 420.0 / 520.0).abs() < 0.0001);
        let prefix = if side == 0 { "" } else { theme };
        let rail_id = node(&format!("{prefix}CommandRailArt"));
        let rail = compact.node(rail_id).unwrap();
        let Widget::Image(image) = &config.node(rail_id).unwrap().widget else {
            panic!("{theme} command rail must be an image");
        };
        assert!(matches!(
            image.mode,
            engine_client::ui_canvas::ImageMode::SplitStretchX
        ));
        assert!(rail.rect[2] > rail.rect[0]);
        let strip = node(&format!("{prefix}CommandStrip"));
        let open = node(&format!("{prefix}CommandOpen"));
        let cap = node(&format!("{prefix}CommandRightCap"));
        let closed = CanvasLayout::resolve_filtered(&config, [420, 360], side, |id| {
            id != settings_id && id != strip
        })
        .unwrap();
        let open_rect = closed.node(open).unwrap().rect;
        let cap_rect = closed.node(cap).unwrap().rect;
        assert_eq!(open_rect[2], cap_rect[0], "{theme} closed end cap");
        assert_eq!(
            closed.node(cap).unwrap().clip,
            cap_rect,
            "{theme} end cap clipping"
        );
        let point = [
            (open_rect[0] + open_rect[2]) * 0.5,
            (open_rect[1] + open_rect[3]) * 0.5,
        ];
        let accepts = |id| {
            matches!(
                config.node(id).unwrap().widget,
                Widget::Button(_) | Widget::Slider(_) | Widget::Overlay(_)
            )
        };
        assert_eq!(
            closed.hit(point, accepts),
            Some(open),
            "{theme} closed reopen"
        );
        assert_ne!(
            compact.hit(point, accepts),
            Some(open),
            "{theme} expanded reopen is covered"
        );
        // Three groups and the first authored gap precede Guard. At the
        // minimum virtual width the later commands no longer fit the row.
        let wide =
            CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| id != settings_id)
                .unwrap();
        for (layout, full) in [(&compact, false), (&wide, true)] {
            for name in [
                "CommandToggle",
                "Group1",
                "Group2",
                "Group3",
                "Guard",
                "Deploy",
                "AttackMove",
                "Stop",
                "PlanningArt",
                "SelectType",
                "Cheer",
            ] {
                let id = node(&format!("{prefix}{name}"));
                let control = layout.node(id).unwrap();
                let shown = full
                    || matches!(
                        name,
                        "CommandToggle" | "Group1" | "Group2" | "Group3" | "Guard"
                    );
                if shown {
                    assert_eq!(control.rect, control.clip, "{theme} {name}");
                } else {
                    let [x, y, right, bottom] = control.clip;
                    assert!(x >= right || y >= bottom, "{theme} {name}");
                }
                let [x, y, right, bottom] = control.rect;
                let center = [(x + right) * 0.5, (y + bottom) * 0.5];
                assert_eq!(
                    layout.hit(center, accepts) == Some(id),
                    shown,
                    "{theme} {name}"
                );
            }
        }
    }
}
