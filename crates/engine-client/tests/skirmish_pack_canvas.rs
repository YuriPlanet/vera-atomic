// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::ui_canvas::{CanvasConfig, ScaleMode, Widget, layout::CanvasLayout};
use engine_schema::{RuleSources, compile_layers};
use std::path::PathBuf;

#[test]
fn skirmish_pack_layout_uses_available_height() {
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = std::fs::read_to_string(pack.join("ui-layout.ini")).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &text, &rules.symbols).unwrap();
    assert_eq!(config.scale_mode, ScaleMode::Integer);
    assert_eq!(config.integer_min_viewport, Some([520, 360]));
    for (side, theme) in [(0, "Allied"), (8, "Soviet")] {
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
            let settings = layout.node(node("SettingsOverlay")).unwrap();
            assert!(settings.rect[0] >= 0.0 && settings.rect[1] >= 0.0);
            assert!(
                settings.rect[2] <= viewport[0] as f32 && settings.rect[3] <= viewport[1] as f32
            );
            for name in ["Tab0Btn", "Tab1Btn", "Tab2Btn", "Tab3Btn"] {
                let control = layout.node(node(&format!("{theme}{name}"))).unwrap();
                assert_eq!(control.rect, control.clip, "{theme} {viewport:?} {name}");
            }
            let plate = layout.node(node("ReadoutPlate")).unwrap();
            let readout = layout.node(node("Readout")).unwrap();
            assert!(readout.rect[0] >= plate.rect[0] && readout.rect[1] >= plate.rect[1]);
            assert!(readout.rect[2] <= plate.rect[2] && readout.rect[3] <= plate.rect[3]);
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
            "Pause",
            "Slower",
            "Faster",
            "ToggleFx",
            "ToggleEva",
            "FxVolume",
            "EvaVolume",
            "Inspector",
            "Reload",
            "Help",
            "Exit",
            "Orders",
        ] {
            let id = node(name);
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
        let prefix = if side == 0 { "" } else { "Soviet" };
        for name in ["Deploy", "Guard"] {
            let id = node(&format!("{prefix}{name}"));
            let control = compact.node(id).unwrap();
            assert_eq!(control.rect, control.clip, "{theme} {name}");
            let center = [
                (control.rect[0] + control.rect[2]) / 2.0,
                (control.rect[1] + control.rect[3]) / 2.0,
            ];
            assert_eq!(
                compact.hit(center, |other| {
                    matches!(
                        &config.node(other).unwrap().widget,
                        Widget::Button(_) | Widget::Slider(_)
                    )
                }),
                Some(id),
                "{theme} {name}"
            );
        }
    }
}
