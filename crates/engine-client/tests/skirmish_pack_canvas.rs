// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::ui_canvas::{CanvasConfig, Widget, layout::CanvasLayout};
use engine_schema::{RuleSources, compile_layers};
use std::path::PathBuf;

#[test]
fn skirmish_pack_footer_and_tail_meet_at_multiple_viewport_heights() {
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = std::fs::read_to_string(pack.join("ui-layout.ini")).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &text, &rules.symbols).unwrap();
    for (side, theme) in [(0, "Allied"), (8, "Soviet")] {
        let node = |suffix: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == format!("{theme}{suffix}"))
                .unwrap()
                .id
        };
        for height in [480, 620, 800] {
            let layout = CanvasLayout::resolve(&config, [1160, height], side).unwrap();
            let footer = layout.node(node("FooterArt")).unwrap();
            let tail = layout.node(node("TailArt")).unwrap();
            assert_eq!(tail.rect[1], footer.rect[3], "{theme} {height}");
            assert_eq!(tail.rect[3], tail.clip[3], "{theme} {height}");
            let radar_id = node("Radar");
            let radar = layout.node(radar_id).unwrap();
            let Widget::Minimap(spec) = &config.node(radar_id).unwrap().widget else {
                panic!("{theme} radar")
            };
            let content = spec.content_rect(radar.rect, layout.scale);
            assert!(
                (content[2] - content[0] - 140.0 * layout.scale).abs() < 1.1,
                "{theme} {height} content={content:?} scale={}",
                layout.scale
            );
            assert!(
                (content[3] - content[1] - 108.0 * layout.scale).abs() < 1.1,
                "{theme} {height} content={content:?} scale={}",
                layout.scale
            );
        }
    }
}
