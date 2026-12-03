// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::ui_canvas::{CanvasConfig, assets::CanvasAssets, layout::CanvasLayout};

#[test]
fn shipped_canvas_originals_compile_and_resolve_without_retail_assets() {
    let rules = engine_schema::compile_ini("demo.ini", include_str!("../src/bin/support/demo.ini"))
        .unwrap();
    let originals = [
        (
            "modern",
            include_str!("../src/bin/support/ui-modern-default.ini"),
        ),
        ("yr", include_str!("../src/bin/support/ui-yr-classic.ini")),
        (
            "counter",
            include_str!("fixtures/ui-canvas/counter-and-bar.ini"),
        ),
        (
            "timed",
            include_str!("fixtures/ui-canvas/timed-ability.ini"),
        ),
        ("side", include_str!("fixtures/ui-canvas/side-layouts.ini")),
        ("nine", include_str!("fixtures/ui-canvas/nine-slice.ini")),
        (
            "overlay",
            include_str!("fixtures/ui-canvas/settings-overlay.ini"),
        ),
        (
            "bottom",
            include_str!("fixtures/ui-canvas/bottom-command.ini"),
        ),
    ];
    for (name, text) in originals {
        let config = CanvasConfig::compile(name, text, &rules.symbols)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        if name == "modern" {
            assert!(!CanvasAssets::needs_assets(&config));
        }
        if name == "yr" {
            assert!(CanvasAssets::needs_assets(&config));
        }
        for side in 0..3 {
            let layout = CanvasLayout::resolve(&config, [800, 600], side)
                .unwrap_or_else(|| panic!("{name} side {side}"));
            if name == "bottom" {
                let side = config
                    .nodes
                    .iter()
                    .find(|node| node.name == "Side")
                    .unwrap();
                let bar = config
                    .nodes
                    .iter()
                    .find(|node| node.name == "CommandBar")
                    .unwrap();
                assert_eq!(layout.node(side.id).unwrap().rect[0], 632.0);
                assert_eq!(layout.node(bar.id).unwrap().rect[2], 632.0);
            }
        }
    }
}

#[test]
fn classic_funds_are_centered_at_native_sidebar_top_for_each_side() {
    use engine_client::ui_canvas::{TextAlign, Widget};
    let rules = engine_schema::compile_ini("demo.ini", include_str!("../src/bin/support/demo.ini"))
        .unwrap();
    let config = CanvasConfig::compile(
        "yr",
        include_str!("../src/bin/support/ui-yr-classic.ini"),
        &rules.symbols,
    )
    .unwrap();
    for (side, name) in [(0, "AlliedFunds"), (1, "SovietFunds"), (2, "YuriFunds")] {
        let node = config.nodes.iter().find(|node| node.name == name).unwrap();
        assert!(
            matches!(&node.widget, Widget::CounterText(text) if text.align == TextAlign::Center)
        );
        let layout = CanvasLayout::resolve(&config, [1160, 620], side).unwrap();
        assert_eq!(
            layout.node(node.id).unwrap().rect,
            [992.0, 2.0, 1160.0, 16.0]
        );
    }
}

#[test]
fn classic_art_declares_repeating_rails_and_translucent_clocks() {
    use engine_client::ui_canvas::{ImageMode, LabelMode, Widget};
    let rules = engine_schema::compile_ini("demo.ini", include_str!("../src/bin/support/demo.ini"))
        .unwrap();
    let config = CanvasConfig::compile(
        "yr",
        include_str!("../src/bin/support/ui-yr-classic.ini"),
        &rules.symbols,
    )
    .unwrap();
    for (side_id, side) in [(0, "Allied"), (1, "Soviet"), (2, "Yuri")] {
        assert_eq!(
            config.images[&format!("{side}Clock")].tint,
            Some([0, 0, 0, 144])
        );
        assert_eq!(
            config.images[&format!("{side}BarTile")].mode,
            ImageMode::TileX
        );
        for part in [
            "HelpBtn",
            "OptionsBtn",
            "RepairBtn",
            "SellBtn",
            "SelectBtn",
            "DeployBtn",
            "GuardBtn",
            "StopBtn",
        ] {
            let name = format!("{side}{part}");
            let node = config.nodes.iter().find(|node| node.name == name).unwrap();
            assert!(
                matches!(&node.widget, Widget::Button(button) if button.label_mode == LabelMode::Fallback),
                "{name}"
            );
        }
        let layout = CanvasLayout::resolve(&config, [1160, 620], side_id).unwrap();
        let node = |suffix: &str| {
            let name = format!("{side}{suffix}");
            let id = config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id;
            layout.node(id).unwrap()
        };
        let footer = node("FooterArt");
        let tail = node("TailArt");
        assert_eq!(tail.rect[1], footer.rect[3]);
        assert_eq!(tail.rect[3], tail.clip[3]);
    }
}
