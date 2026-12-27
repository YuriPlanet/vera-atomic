// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "../fixtures/pack_hud.rs"]
mod pack_hud;
use engine_client::ui_canvas::{Action, CanvasConfig, ScaleMode, Widget, layout::CanvasLayout};
use engine_schema::{RuleSources, compile_layers};
use pack_hud::hud_id;
use std::path::PathBuf;

fn pack_canvas() -> CanvasConfig {
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let rules = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = engine_client::ini::read_bundle(&pack.join("ui-layout.ini"), 1024 * 1024).unwrap();
    CanvasConfig::compile("ui-layout.ini", &text, &rules.symbols).unwrap()
}

#[test]
fn skirmish_pack_themes_bind_all_four_tab_images_and_progress_to_the_current_side() {
    let config = pack_canvas();
    for (side, archive, accent, highlight) in [
        (0, "sidec01.mix", [24, 113, 222, 255], [148, 216, 255, 255]),
        (5, "sidec02.mix", [210, 30, 36, 255], [255, 155, 144, 255]),
        (
            9,
            "sidec02md.mix,sidec02.mix",
            [152, 58, 211, 255],
            [224, 177, 255, 255],
        ),
    ] {
        let theme = &config.layout_for_side(side).unwrap().dialog;
        assert_eq!(theme.accent, Some(accent));
        assert_eq!(theme.highlight, Some(highlight));
        assert_eq!(theme.button.as_ref().unwrap().accent, Some(accent));
        let layout = CanvasLayout::resolve(&config, [1160, 620], side).unwrap();
        let mut slots = Vec::new();
        let mut skins = 0;
        for placed in &layout.nodes {
            match &config.node(placed.id).unwrap().widget {
                Widget::Button(button) if button.progress_image.is_some() => {
                    let Action::CommandAction(command) = &button.action else {
                        panic!("production tab requires a command");
                    };
                    let face = button.image.as_ref().unwrap();
                    let progress = button.progress_image.as_ref().unwrap();
                    assert_eq!(face.archive.as_deref(), Some(archive));
                    assert_eq!(progress.archive.as_deref(), Some(archive));
                    assert_eq!(progress.fallback_color, Some(highlight));
                    if side == 9 {
                        assert_eq!(face.accent, Some(accent));
                        assert_eq!(face.accent_from, Some([255, 0, 0]));
                    }
                    slots.push((command.as_str(), progress.image.as_deref().unwrap()));
                }
                Widget::SlotGrid(grid) if grid.rail.is_some() => {
                    let skin = grid.rail.as_ref().unwrap().skin(side).unwrap();
                    assert_eq!(skin.clock.archive.as_deref(), Some(archive));
                    assert_eq!(skin.on.accent, (side == 9).then_some(accent));
                    assert_eq!(skin.clock.accent, None);
                    skins += 1;
                }
                _ => {}
            }
        }
        assert_eq!(skins, 1);
        slots.sort_unstable();
        assert_eq!(
            slots,
            [
                ("Defense", "tab01pp.shp"),
                ("Infantry", "tab02pp.shp"),
                ("Structure", "tab00pp.shp"),
                ("Unit", "tab03pp.shp"),
            ]
        );
    }
}

#[test]
fn skirmish_pack_variant_overrides_do_not_leak_to_shared_or_source_art() {
    let rules = engine_schema::compile_ini("test.ini", "[Entity:Marker]\n").unwrap();
    let parse = |overrides: &str| {
        let text = format!(
            "[UiLayouts]\nDefault=Base\nSide1=Other\n\
             [UiLayout:Base]\nRoots=BaseDock,Field\nDialogAccent=9,8,7,255\n\
             [UiRegion:BaseDock]\nDock=Right\nW=80\nChildren=BaseTab,BaseHelp\n\
             [UiRegion:Field]\nType=Tactical\nDock=Fill\n\
             [UiImage:BaseIcon]\nImage=tab.shp\nPalette=face.pal\n\
             [UiImage:BaseBar]\nFallbackColor=1,2,3,255\n\
             [UiImage:Shared]\nFallbackColor=19,19,19,255\n\
             [UiWidget:BaseTab]\nType=Button\nImageRef=BaseIcon\nProgressImageRef=BaseBar\nAction=CommandAction(Unit)\n\
             [UiWidget:BaseHelp]\nType=Image\nImageRef=Shared\n\
             [UiVariant:Other]\nSource=Base\n{overrides}"
        );
        CanvasConfig::compile("theme.ini", &text, &rules.symbols)
    };
    let ui = parse(
        "AccentImages=Icon,Bar\nAccentFrom=255,0,0\n\
         Accent.Icon=2,3,4,255\nAccentFrom.Icon=0,255,0\nFallbackColor.Bar=0,1,2,255\n",
    )
    .unwrap();
    assert_eq!(ui.images["BaseIcon"].accent, None);
    assert_eq!(ui.images["Shared"].accent, None);
    assert_eq!(ui.images["OtherIcon"].accent, Some([2, 3, 4, 255]));
    assert_eq!(ui.images["OtherIcon"].accent_from, Some([0, 255, 0]));
    assert_eq!(ui.images["OtherBar"].accent, Some([9, 8, 7, 255]));
    assert_eq!(ui.images["OtherBar"].accent_from, Some([255, 0, 0]));
    let tab = ui.nodes.iter().find(|n| n.name == "OtherTab").unwrap();
    let Widget::Button(tab) = &tab.widget else {
        panic!("expected tab")
    };
    assert_eq!(tab.progress_image.as_deref(), Some(&ui.images["OtherBar"]));
    assert_eq!(
        tab.progress_image.as_ref().unwrap().fallback_color,
        Some([0, 1, 2, 255])
    );
    assert_eq!(ui.images["BaseBar"].fallback_color, Some([1, 2, 3, 255]));
    for bad in [
        "AccentImages=Shared",
        "AccentImages=Icon,Icon",
        "AccentImages=Icon,",
        "AccentFrom=255,0,0",
        "AccentImages=Icon\nAccentFrom=7,7,7\nAccentFrom.Icon=0,255,0",
        "AccentImages=Icon\nAccentFrom.Icon=255,255,256",
        "AccentFrom.Icon=255,0,0",
        "Accent.Typo=1,2,3,4",
        "FallbackColor.Icon=255,255,0",
        "DialogHighlight=1,2,3,300",
    ] {
        assert!(parse(bad).is_err(), "unexpectedly accepted {bad}");
    }
}

#[test]
fn skirmish_pack_layout_uses_available_height() {
    let config = pack_canvas();
    assert_eq!(config.scale_mode, ScaleMode::Fit);
    assert_eq!(config.world_height, 720);
    assert_eq!(config.display, Default::default());
    for (side, theme) in [(0, "Allied"), (8, "Soviet"), (9, "Yuri")] {
        let node = |name: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id
        };
        for viewport in [
            [640, 480],
            [1160, 480],
            [1160, 620],
            [1160, 800],
            [1920, 1080],
            [2560, 1440],
            [3440, 1440],
            [5120, 1440],
            [3840, 2160],
        ] {
            let scale = viewport[1] as f32 / 1080.;
            let width_matches = |r: [f32; 4], n: f32| ((r[2] - r[0]) - n * scale).abs() <= 1.;
            let layout = CanvasLayout::resolve(&config, viewport, side).unwrap();
            let sidebar = layout.node(node(hud_id(side, "side"))).unwrap();
            assert!(width_matches(sidebar.rect, 168.), "{theme} {viewport:?}");
            assert_eq!(sidebar.rect[2], viewport[0] as f32);
            let grid = layout.node(node(hud_id(side, "slots"))).unwrap();
            assert_eq!(layout.scale, scale, "{theme} {viewport:?}");
            assert_eq!(grid.grid.unwrap().full_rows, 16, "{theme} {viewport:?}");
            let footer = layout.node(node(hud_id(side, "footer_art"))).unwrap();
            let tail = layout.node(node(hud_id(side, "tail_art"))).unwrap();
            assert_eq!(footer.rect[1], grid.grid.unwrap().last_row_bottom.round());
            assert_eq!(tail.rect[1], footer.rect[3]);
            assert_eq!(tail.rect[3], viewport[1] as f32);
            assert_eq!(tail.rect[3], tail.clip[3]);
            for name in ["prev", "next"] {
                let id = node(hud_id(side, name));
                let control = layout.node(id).unwrap();
                let Widget::Button(button) = &config.node(id).unwrap().widget else {
                    panic!("{name} must be a button")
                };
                assert!(
                    matches!(button.action, Action::ScrollSlotGrid { grid, delta } if grid == node(hud_id(side, "slots")) && delta == if name == "prev" { -1 } else { 1 })
                );
                assert!(width_matches(control.rect, 46.));
                let h = if theme == "Allied" { 25.0 } else { 27.0 };
                assert!((control.rect[3] - control.rect[1] - h * scale).abs() <= 1.);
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
            let settings = layout.node(node("Widget_SettingsOverlay")).unwrap();
            assert!(settings.rect[0] >= 0.0 && settings.rect[1] >= 0.0);
            assert!(
                settings.rect[2] <= viewport[0] as f32 && settings.rect[3] <= viewport[1] as f32
            );
            for name in ["tab_0_btn", "tab_1_btn", "tab_2_btn", "tab_3_btn"] {
                let control = layout.node(node(hud_id(side, name))).unwrap();
                assert_eq!(control.rect, control.clip, "{theme} {viewport:?} {name}");
            }
            let diplomacy = node(hud_id(side, "diplomacy"));
            assert!(matches!(
                config.node(diplomacy).unwrap().widget,
                Widget::Button(_)
            ));
            let placed = layout.node(diplomacy).unwrap();
            assert!(width_matches(placed.rect, 72.));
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
            let id = node(hud_id(side, "options"));
            let Widget::Button(button) = &config.node(id).unwrap().widget else {
                panic!("{theme}Options must be a button");
            };
            assert!(
                matches!(button.action, Action::ToggleOverlay(target) if target == node("Widget_SettingsOverlay"))
            );
            let placed = layout.node(id).unwrap();
            assert!(width_matches(placed.rect, 72.));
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
            let power_id = node(hud_id(side, "power_bar"));
            let Widget::CounterBar(power) = &config.node(power_id).unwrap().widget else {
                panic!("power bar")
            };
            assert_eq!(power.end_at_grid, Some(grid.id));
            assert_eq!(power.segment_style.as_ref().unwrap().frames, [0, 1, 2, 3]);
            let power_rect = layout.node(power_id).unwrap().rect;
            assert_eq!(power_rect[1], grid.rect[1]);
            assert!(power_rect[3] >= grid.grid.unwrap().last_row_bottom.round());
            let hints = layout.node(node("Widget_Readout")).unwrap();
            assert!(hints.rect[0] >= layout.tactical[0] && hints.rect[1] >= layout.tactical[1]);
            assert!(hints.rect[2] <= layout.tactical[2] && hints.rect[3] <= layout.tactical[3]);
            let radar_id = node(hud_id(side, "radar"));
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
        assert!((small.scale - 200.0 / 1080.0).abs() < 0.0001);
        let settings_id = node("Widget_SettingsOverlay");
        let play = node("Widget_PlayPane");
        let audio = node("Widget_AudioPane");
        let display = node("Widget_DisplayPane");
        for (panel, buttons) in [
            (
                "Widget_SettingsOverlay",
                &[
                    "Widget_PlayPage",
                    "Widget_LoadGame",
                    "Widget_SaveGame",
                    "Widget_DeleteGame",
                    "Widget_Exit",
                    "Widget_Continue",
                ][..],
            ),
            (
                "Widget_PlayPane",
                &[
                    "Widget_GameSpeed",
                    "Widget_ScrollSpeed",
                    "Widget_SmoothZoom",
                    "Widget_ZoomSpeed",
                    "Widget_ActionLines",
                    "Widget_Tooltips",
                    "Widget_Orders",
                    "Widget_AudioPage",
                    "Widget_EditKeys",
                    "Widget_DisplayPage",
                    "Widget_PlayBack",
                ][..],
            ),
            (
                "Widget_AudioPane",
                &[
                    "Widget_FxVolume",
                    "Widget_EvaVolume",
                    "Widget_ScoreVolume",
                    "Widget_ToggleFx",
                    "Widget_ToggleEva",
                    "Widget_AudioBack",
                ][..],
            ),
            (
                "Widget_DisplayPane",
                &[
                    "Widget_WindowMode",
                    "Widget_WindowSize",
                    "Widget_UiScale",
                    "Widget_FontScale",
                    "Widget_PointerScale",
                    "Widget_VxlFXAA",
                    "Widget_ResetScale",
                    "Widget_DisplayBack",
                ][..],
            ),
        ] {
            let layout = CanvasLayout::resolve_filtered(&config, [320, 200], side, |id| {
                if id == play {
                    return panel != "Widget_SettingsOverlay";
                }
                if id == audio {
                    return panel == "Widget_AudioPane";
                }
                if id == display {
                    return panel == "Widget_DisplayPane";
                }
                true
            })
            .unwrap();
            let pane = layout.node(node(panel)).unwrap();
            assert_eq!(pane.rect, pane.clip, "{theme} {panel}");
            for &name in buttons {
                let id = node(name);
                let placed = layout.node(id).unwrap();
                assert_eq!(placed.rect, placed.clip, "{theme} {name}");
                let [l, t, r, b] = placed.rect;
                assert!(l >= 0. && t >= 0. && r <= 320. && b <= 200. && l < r && t < b);
                let hit = layout.hit([(l + r) / 2., (t + b) / 2.], |other| {
                    matches!(
                        config.node(other).unwrap().widget,
                        Widget::Button(_) | Widget::Slider(_)
                    )
                });
                assert_eq!(hit, Some(id), "{theme} {name}");
            }
        }
        let order = [
            "Widget_PlayPage",
            "Widget_LoadGame",
            "Widget_SaveGame",
            "Widget_DeleteGame",
            "Widget_Exit",
            "Widget_Continue",
        ];
        let mut last = 0.;
        for key in order {
            let id = node(key);
            let [x, y, _, b] = small.node(id).unwrap().rect;
            assert!(x > 160. && y > last);
            last = b;
            let Widget::Button(button) = &config.node(id).unwrap().widget else {
                panic!("button missing")
            };
            assert_eq!(
                button.action == Action::Unavailable,
                matches!(
                    key,
                    "Widget_LoadGame" | "Widget_SaveGame" | "Widget_DeleteGame"
                )
            );
        }
        assert!(small.node(settings_id).is_some());
        // Also exercise the narrowest supported logical width independent of the pack's defaults.
        let mut config = config.clone();
        config.scale_mode = ScaleMode::Integer;
        config.integer_min_viewport = Some([520, 360]);
        let settings_id = node("Widget_SettingsOverlay");
        let compact =
            CanvasLayout::resolve_filtered(&config, [420, 360], side, |id| id != settings_id)
                .unwrap();
        assert!((compact.scale - 420.0 / 520.0).abs() < 0.0001);
        let rail_id = node(hud_id(side, "command_rail_art"));
        let rail = compact.node(rail_id).unwrap();
        let Widget::Image(image) = &config.node(rail_id).unwrap().widget else {
            panic!("{theme} command rail must be an image");
        };
        assert!(matches!(
            image.mode,
            engine_client::ui_canvas::ImageMode::SplitStretchX
        ));
        assert!(rail.rect[2] > rail.rect[0]);
        let strip = node(hud_id(side, "command_strip"));
        let open = node(hud_id(side, "command_open"));
        let cap = node(hud_id(side, "command_right_cap"));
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
                "command_toggle",
                "group_1",
                "group_2",
                "group_3",
                "guard",
                "deploy",
                "attack_move",
                "stop",
                "planning_art",
                "select_type",
                "cheer",
            ] {
                let id = node(hud_id(side, name));
                let control = layout.node(id).unwrap();
                let shown = full
                    || matches!(
                        name,
                        "command_toggle" | "group_1" | "group_2" | "group_3" | "guard"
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
