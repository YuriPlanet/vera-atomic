// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::pack_hud::hud_id;

#[test]
fn cncnet_speed_and_audio_levels_are_client_only() {
    assert_eq!(
        (0..=6).map(spawn_rate).collect::<Vec<_>>(),
        [timing::UNLIMITED, 60, 30, 20, 15, 12, 10]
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
    assert!(panels.iter().any(|panel| panel.name == "Panel_Orders"));
    let orders_panel = sidebar.panel_id("Panel_Orders").unwrap();
    assert!(sidebar.set_active_panel(orders_panel));
    let config = files.canvas(&compiled.symbols).unwrap();
    assert!(config.display.background_recording);
    assert!(config.nodes.iter().any(|node| matches!(
        &node.widget,
        Widget::Button(button) if matches!(&button.action,
            Action::CommandAction(action) if action == "BackgroundRecording")
    )));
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
        let node = |name: &str| config.nodes.iter().find(|node| node.name == name).unwrap();
        let layout = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            !matches!(config.node(id).unwrap().widget, Widget::Overlay(_))
        })
        .unwrap();
        assert!(
            layout.node(node(hud_id(side, "side")).id).is_some(),
            "side {side}"
        );
        for other in [0, 5, 9]
            .into_iter()
            .filter(|&id| hud_id(id, "side") != hud_id(side, "side"))
        {
            assert!(
                layout.node(node(hud_id(other, "side")).id).is_none(),
                "side {side}"
            );
        }
        for (index, action) in ["Structure", "Defense", "Infantry", "Unit"]
            .iter()
            .enumerate()
        {
            let tab = node(hud_id(
                side,
                ["tab_0_btn", "tab_1_btn", "tab_2_btn", "tab_3_btn"][index],
            ));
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
        let grid = node(hud_id(side, "slots"));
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
        let orders = node("Widget_Orders");
        assert!(
            matches!(&orders.widget, Widget::Button(button) if button.action == Action::SwitchPanel("Panel_Orders".into()))
        );
        assert!(layout.node(orders.id).is_none());
        let menu = CanvasLayout::resolve_filtered(&config, [1160, 620], side, |id| {
            let node = config.node(id).unwrap();
            !matches!(&node.widget, Widget::Overlay(overlay) if !matches!(node.name.as_str(),"Widget_SettingsOverlay" | "Widget_PlayPane") && !overlay.initially_open)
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
        let radar = &config.images[hud_id(side, "image_radar_art")];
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

#[test]
fn explicit_hud_presets_resolve_the_loaded_sidebar_tools_and_optional_counters() {
    use crate::ui_canvas::{Action, BarValue, TextValue, Widget};
    use engine_schema::{RuleSources, compile_layers};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pack = root.join("scenarios/skirmish-pack");
    let discovered = support::cncnet::discover_pack(Some(&pack))
        .unwrap()
        .unwrap();
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let mut reference = None;
    for (preset, themes) in [("ui-modern-default.ini", 1), ("ui-yr-classic.ini", 3)] {
        let mut paths = ConfigPaths {
            ui_layout: Some(root.join("src/window/hud").join(preset)),
            ..Default::default()
        };
        apply_pack_defaults(&mut paths, &discovered);
        let files = paths.read().unwrap();
        let sidebar = files
            .sidebar(&compiled.rules, &compiled.symbols, None)
            .unwrap()
            .unwrap();
        let canvas = files.canvas(&compiled.symbols).unwrap();
        canvas
            .validate_context(&compiled.rules, Some(&sidebar.panel_info()))
            .unwrap();
        files
            .validate_tools(&files.hotkeys().unwrap(), &canvas, Some(&sidebar))
            .unwrap();

        // Optional references can compile successfully while displaying no values.
        let mut tools = 0;
        let mut funds = Vec::new();
        let mut power = Vec::new();
        for node in &canvas.nodes {
            match &node.widget {
                Widget::Button(button) if matches!(&button.action, Action::CommandAction(id) if id.starts_with("Tool.")) =>
                {
                    tools += 1;
                }
                Widget::SidebarReadout(r) => {
                    funds.push(r.money.as_ref().unwrap().id.unwrap());
                    power.push((
                        r.supply.as_ref().unwrap().id.unwrap(),
                        r.demand.as_ref().unwrap().id.unwrap(),
                    ));
                }
                Widget::CounterText(text) => {
                    if let TextValue::Counter(counter) = &text.value {
                        funds.push(counter.id.unwrap());
                    }
                }
                Widget::CounterBar(bar) => {
                    if let BarValue::SupplyDemand { supply, demand, .. } = &bar.value {
                        power.push((supply.id.unwrap(), demand.id.unwrap()));
                    }
                }
                _ => {}
            }
        }
        assert_eq!(
            (tools, funds.len(), power.len()),
            (2 * themes, themes, themes),
            "{preset}"
        );
        for values in funds.into_iter().zip(power) {
            assert_eq!(*reference.get_or_insert(values), values, "{preset}");
        }
    }
}
