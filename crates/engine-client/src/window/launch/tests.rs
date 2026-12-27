// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn cncnet_speed_and_audio_levels_are_client_only() {
    assert_eq!(
        (0..=6).map(spawn_rate).collect::<Vec<_>>(),
        [60, 60, 30, 20, 15, 12, 10]
    );
    assert_eq!([0.0, 0.5, 1.0].map(percent), [0, 50, 100]);
}

#[test]
fn cncnet_skirmish_pack_discovers_and_resolves_its_canvas() {
    use crate::sidebar::SidebarDraw;
    use crate::ui_canvas::{Action, PanelRef, Widget, assets::CanvasAssets, layout::CanvasLayout};
    use engine_schema::{RuleSources, compile_layers};

    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let discovered = support::cncnet::discover_pack(Some(&pack))
        .unwrap()
        .unwrap();
    let mut paths = ConfigPaths::default();
    apply_pack_defaults(&mut paths, &discovered);
    assert_eq!(
        paths.ui_layout.as_deref(),
        Some(pack.join("ui-layout.ini").as_path())
    );
    assert_eq!(
        paths.sidebar.as_deref(),
        Some(pack.join("sidebar.ini").as_path())
    );
    assert_eq!(
        paths.hotkeys.as_deref(),
        Some(pack.join("hotkeys.ini").as_path())
    );
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let files = paths.read().unwrap();
    assert!(files.hotkeys().unwrap().camera.smooth_zoom);
    let mut sidebar = files
        .sidebar(&compiled.rules, &compiled.symbols, None)
        .unwrap()
        .unwrap();
    let panels = sidebar.panel_info();
    assert!(panels.iter().any(|panel| panel.name == "Orders"));
    let orders_panel = sidebar.panel_id("Orders").unwrap();
    assert!(sidebar.set_active_panel(orders_panel));
    let config = files.canvas(&compiled.symbols).unwrap();
    config
        .validate_context(&compiled.rules, Some(&panels))
        .unwrap();
    let hotkeys = files.hotkeys().unwrap();
    files
        .validate_tools(&hotkeys, &config, Some(&sidebar))
        .unwrap();
    for bad in ["Tool.", "Tool.Invalid.Label", "Tool.Missing"] {
        let mut changed = config.clone();
        let action = changed.nodes.iter_mut().find_map(|node| match &mut node.widget {
            Widget::Button(b) if matches!(&b.action,Action::CommandAction(k) if k.starts_with("Tool.")) =>Some(&mut b.action),
            _=>None,
        }).unwrap();
        *action = Action::CommandAction(bad.into());
        let err = files
            .validate_tools(&hotkeys, &changed, Some(&sidebar))
            .unwrap_err();
        assert!(err.to_string().contains(bad), "{err}");
    }
    assert!(files.validate_tools(&hotkeys, &config, None).is_err());

    for side in (0..=9).chain([u32::MAX]) {
        let theme = match side {
            5..=8 => "Soviet",
            9 => "Yuri",
            _ => "Allied",
        };
        let node = |name: &str| config.nodes.iter().find(|node| node.name == name).unwrap();
        let layout = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            !matches!(config.node(id).unwrap().widget, Widget::Overlay(_))
        })
        .unwrap();
        assert!(
            layout.node(node(&format!("{theme}Side")).id).is_some(),
            "side {side}"
        );
        for other in ["Allied", "Soviet", "Yuri"]
            .into_iter()
            .filter(|&n| n != theme)
        {
            assert!(
                layout.node(node(&format!("{other}Side")).id).is_none(),
                "side {side}"
            );
        }
        for (index, action) in ["Structure", "Defense", "Infantry", "Unit"]
            .iter()
            .enumerate()
        {
            let tab = node(&format!("{theme}Tab{index}Btn"));
            assert!(
                matches!(&tab.widget, Widget::Button(button) if button.action == Action::CommandAction((*action).into()))
            );
            let rect = layout.node(tab.id).unwrap().rect;
            let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            assert_eq!(
                layout.hit(center, |id| matches!(
                    config.node(id).unwrap().widget,
                    Widget::Button(_) | Widget::SlotGrid(_) | Widget::PanelTabs(_)
                )),
                Some(tab.id),
                "side {side} {action}"
            );
        }
        let grid = node(&format!("{theme}Slots"));
        assert!(matches!(&grid.widget, Widget::SlotGrid(grid) if grid.panel == PanelRef::Active));
        let first = &layout.node(grid.id).unwrap().slots[0];
        let center = [
            (first.rect[0] + first.rect[2]) / 2.0,
            (first.rect[1] + first.rect[3]) / 2.0,
        ];
        assert_eq!(layout.hit_slot(grid.id, center), Some(0), "side {side}");
        assert_eq!(
            layout.hit(center, |id| matches!(
                config.node(id).unwrap().widget,
                Widget::Button(_) | Widget::SlotGrid(_) | Widget::PanelTabs(_)
            )),
            Some(grid.id)
        );
        let orders = node("Orders");
        assert!(
            matches!(&orders.widget, Widget::Button(button) if button.action == Action::SwitchPanel("Orders".into()))
        );
        assert!(layout.node(orders.id).is_none());
        let menu = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            let node = config.node(id).unwrap();
            !matches!(&node.widget, Widget::Overlay(overlay) if !matches!(node.name.as_str(),"SettingsOverlay" | "PlayPane") && !overlay.initially_open)
        }).unwrap();
        let rect = menu.node(orders.id).unwrap().rect;
        let center = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
        assert_eq!(
            menu.hit(center, |id| matches!(
                config.node(id).unwrap().widget,
                Widget::Button(_) | Widget::SlotGrid(_) | Widget::PanelTabs(_)
            )),
            Some(orders.id)
        );
        let radar = &config.images[&format!("{theme}RadarArt")];
        assert!(matches!(
            CanvasAssets::default()
                .draw(
                    radar,
                    None,
                    [0.0, 0.0, 10.0, 10.0],
                    [0.0, 0.0, 10.0, 10.0],
                    1.0
                )
                .first(),
            Some(SidebarDraw::Rect { .. })
        ));
    }

    let explicit = PathBuf::from("custom-ui.ini");
    paths.ui_layout = Some(explicit.clone());
    apply_pack_defaults(&mut paths, &discovered);
    assert_eq!(paths.ui_layout, Some(explicit), "explicit --ui-layout wins");

    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/skirmish-regression");
    let custom_sidebar = fixture.join("sidebar.ini");
    let mut custom = ConfigPaths {
        sidebar: Some(custom_sidebar.clone()),
        ..Default::default()
    };
    apply_pack_defaults(&mut custom, &discovered);
    assert_eq!(custom.sidebar.as_ref(), Some(&custom_sidebar));
    assert_eq!(custom.ui_layout, None);
    let fixture_rules = RuleSources::read(&fixture.join("rules.ini")).unwrap();
    let fixture_rules = compile_layers(&fixture_rules.layers().collect::<Vec<_>>()).unwrap();
    let files = custom.read().unwrap();
    let sidebar = files
        .sidebar(&fixture_rules.rules, &fixture_rules.symbols, None)
        .unwrap()
        .unwrap();
    let panels = sidebar.panel_info();
    assert!(panels.iter().any(|panel| panel.name == "Placement"));
    let canvas = files.canvas(&fixture_rules.symbols).unwrap();
    canvas
        .validate_context(&fixture_rules.rules, Some(&panels))
        .unwrap();
    assert!(
        canvas
            .nodes
            .iter()
            .any(|node| matches!(node.widget, Widget::PanelTabs(_)))
    );

    let explicit = PathBuf::from("custom-ui.ini");
    custom.ui_layout = Some(explicit.clone());
    apply_pack_defaults(&mut custom, &discovered);
    assert_eq!(custom.sidebar, Some(custom_sidebar));
    assert_eq!(custom.ui_layout, Some(explicit));
    let mut layout_only = ConfigPaths {
        ui_layout: Some(PathBuf::from("custom-ui.ini")),
        ..Default::default()
    };
    apply_pack_defaults(&mut layout_only, &discovered);
    assert_eq!(layout_only.sidebar, Some(pack.join("sidebar.ini")));
    assert_eq!(layout_only.ui_layout, Some(PathBuf::from("custom-ui.ini")));
}
