// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::ui_canvas::{CanvasConfig, assets::CanvasAssets, layout::CanvasLayout};

#[test]
fn shipped_canvas_originals_compile_and_resolve_without_retail_assets() {
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../../src/app/session/demo.ini"))
            .unwrap();
    let originals = [
        (
            "modern",
            include_str!("../../src/window/hud/ui-modern-default.ini"),
        ),
        ("yr", include_str!("../../src/window/hud/ui-yr-classic.ini")),
        (
            "counter",
            include_str!("../fixtures/ui-canvas/counter-and-bar.ini"),
        ),
        (
            "timed",
            include_str!("../fixtures/ui-canvas/timed-ability.ini"),
        ),
        (
            "side",
            include_str!("../fixtures/ui-canvas/side-layouts.ini"),
        ),
        ("nine", include_str!("../fixtures/ui-canvas/nine-slice.ini")),
        (
            "overlay",
            include_str!("../fixtures/ui-canvas/settings-overlay.ini"),
        ),
        (
            "bottom",
            include_str!("../fixtures/ui-canvas/bottom-command.ini"),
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
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../../src/app/session/demo.ini"))
            .unwrap();
    let config = CanvasConfig::compile(
        "yr",
        include_str!("../../src/window/hud/ui-yr-classic.ini"),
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
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../../src/app/session/demo.ini"))
            .unwrap();
    let config = CanvasConfig::compile(
        "yr",
        include_str!("../../src/window/hud/ui-yr-classic.ini"),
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

#[test]
fn classic_arrows_and_small_viewport_controls_keep_draw_and_hit_geometry() {
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../../src/app/session/demo.ini"))
            .unwrap();
    let config = CanvasConfig::compile(
        "yr",
        include_str!("../../src/window/hud/ui-yr-classic.ini"),
        &rules.symbols,
    )
    .unwrap();
    for (side, name, threshold, arrow_h) in [
        (0, "Allied", 610, 25.0),
        (1, "Soviet", 602, 27.0),
        (2, "Yuri", 602, 27.0),
    ] {
        let id = |name: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id
        };
        let grid = id(&format!("{name}Slots"));
        let arrow = id(&format!("{name}ScrollDownBtn"));
        for (height, expected) in [(threshold - 1, 6), (threshold, 7)] {
            let layout = CanvasLayout::resolve(&config, [800, height], side).unwrap();
            assert_eq!(
                layout.node(grid).unwrap().grid.unwrap().full_rows,
                expected,
                "{name} {height}"
            );
        }
        let layout = CanvasLayout::resolve(&config, [800, 650], side).unwrap();
        let rect = layout.node(arrow).unwrap().rect;
        assert_eq!(rect, [671.0, 584.0, 717.0, 584.0 + arrow_h]);
        assert_eq!(layout.node(arrow).unwrap().clip, rect);
        assert_eq!(
            layout.hit([rect[0] + 1.0, rect[1] + 1.0], |node| node == arrow),
            Some(arrow)
        );
        let layout = CanvasLayout::resolve(&config, [800, threshold], side).unwrap();
        let rect = layout.node(arrow).unwrap().rect;
        let clip = layout.node(arrow).unwrap().clip;
        assert_eq!(clip[3], rect[3].min(threshold as f32));
        assert_eq!(
            layout.hit([rect[0] + 1.0, threshold as f32], |node| node == arrow),
            None
        );

        let layout = CanvasLayout::resolve(&config, [640, 480], side).unwrap();
        let guard = id(&format!("{name}GuardBtn"));
        let stop = id(&format!("{name}StopBtn"));
        let tabs = id("AllPanels");
        let prev = id("PreviousPanel");
        let next = id("NextPanel");
        for button in [guard, stop, tabs, prev, next] {
            let placed = layout.node(button).unwrap();
            assert_eq!(placed.clip, placed.rect, "{name} {button:?}");
            let center = [
                (placed.rect[0] + placed.rect[2]) / 2.0,
                (placed.rect[1] + placed.rect[3]) / 2.0,
            ];
            assert_eq!(
                layout.hit(center, |node| [guard, stop, tabs, prev, next]
                    .contains(&node)),
                Some(button)
            );
        }
        let narrow = CanvasLayout::resolve(&config, [560, 480], side).unwrap();
        for button in [guard, stop] {
            let placed = narrow.node(button).unwrap();
            let center = [
                (placed.rect[0] + placed.rect[2]) / 2.0,
                (placed.rect[1] + placed.rect[3]) / 2.0,
            ];
            assert_eq!(
                narrow.hit(center, |node| [guard, stop, tabs, prev, next]
                    .contains(&node)),
                Some(button)
            );
        }
        assert!(narrow.node(tabs).unwrap().clip[0] >= 236.0);
    }
}
