// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional same-frame retail canvas evidence using the window's actual draw path.
use super::alamo::Alamo;
use super::*;
use crate::ui_canvas::CanvasConfig;
use crate::window::hud::{CanvasState, FrameContext, draw_for_frame};
use crate::window::minimap::Minimap;
use crate::window::pack_hud::hud_id;

#[path = "hud_cycle.rs"]
mod hud_cycle;
#[path = "menu.rs"]
mod menu;

#[test]
#[ignore = "requires the local retail YR assets and an offscreen GPU adapter"]
fn retail_skirmish_pack_canvas_countries() {
    for (side, name) in [(0, "Allied"), (8, "Soviet"), (9, "Yuri")] {
        let Alamo {
            ref mut host,
            side: actual_side,
            mcv_start,
            anchor,
            mut sidebar,
            mut state,
            input,
            mut minimap,
            camera,
            art,
            index,
            visual_ini,
        } = Alamo::start(side, |_, _| {});
        let frame = host.snapshot_for(PLAYER, None);
        let selected = BTreeSet::new();
        let (terrain, visuals, display_sprites) =
            super::canvas_world::prepare(host, &frame, &art, &index, &visual_ini);
        let fog_view = frame.fog.as_ref().expect("pack observer fog");
        let style = visuals.config().unwrap().fog_visual();
        let fog = geometry::FogRender {
            view: fog_view.clone(),
            smooth_edges: style.smooth_edges,
            shroud_color: style.shroud_color,
            fog_opacity: style.fog_opacity,
            shroud_mask: visuals.shroud_mask().cloned(),
            fog_mask: visuals.fog_mask().cloned(),
        };
        let evidence = format!(
            "map=XMP29U2.MAP side={side} frame={} observer={} anchor=({}, {}) mcv_start=({}, {}) camera_center={:?} zoom={} viewport={:?} fog_mode={:?} fog_min={:?} fog_size={}x{}\n",
            frame.frame,
            fog_view.observer,
            anchor.x,
            anchor.y,
            mcv_start.x,
            mcv_start.y,
            camera.center,
            camera.zoom,
            SCREEN,
            fog_view.mode,
            fog_view.min,
            fog_view.width,
            fog_view.height,
        );
        print!("{evidence}");
        if let Some(output) = artifact_dir("retail-skirmish-pack-canvas") {
            std::fs::write(
                output.join(format!("{}-metadata.txt", name.to_ascii_lowercase())),
                evidence,
            )
            .unwrap();
        }
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame: &frame,
                selection: &selected,
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: Some(&mut minimap),
                visuals: Some(&visuals),
                cursor: [-1.0, -1.0],
                settings: Default::default(),
                side: actual_side,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        // Preserve the button decisions paired with these draws. The synthetic
        // radar transition below intentionally advances only the display packet.
        let initial_disabled = state.disabled.clone();
        let grid = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == hud_id(side, "slots"))
            .unwrap();
        let layout = state.layout.as_ref().unwrap();
        let placed = layout.node(grid.id).unwrap();
        assert_eq!(placed.grid.unwrap().full_rows, 16, "{name} full rows");
        assert_eq!(placed.slots.len(), 32, "{name} sixteen two-column rows");
        for slot in &placed.slots {
            assert_eq!(
                slot.clip, slot.rect,
                "{name} slot {} must be fully visible",
                slot.index
            );
            let point = [
                (slot.rect[0] + slot.rect[2]) * 0.5,
                (slot.rect[1] + slot.rect[3]) * 0.5,
            ];
            assert_eq!(layout.hit_slot(grid.id, point), Some(slot.index));
        }
        assert!(
            !state
                .config
                .nodes
                .iter()
                .any(|node| node.name == "ReadoutPlate" || node.name == "PowerSummary")
        );
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { text, color, .. } if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) && color[0] == 1.0 && color[1] > 0.8 && color[2] == 0.0)), "{name} gold funds text");
        let scale = layout.scale;
        if side != 0 {
            state.commit_presented(false);
            for suffix in ["tab_2_btn", "tab_3_btn"] {
                let node = state
                    .config
                    .nodes
                    .iter()
                    .find(|node| node.name == hud_id(side, suffix))
                    .unwrap();
                let crate::ui_canvas::Widget::Button(button) = &node.widget else {
                    panic!("missing tab")
                };
                assert_eq!(button.disabled_frame, Some(2));
                assert!(
                    state.disabled.contains(&node.id),
                    "{suffix} must be disabled"
                );
                assert!(state.presented_disabled(node.id));
                assert!(!state.eligible_now(host, &selected, node.id, Some(&sidebar)));
                let placed = state.layout.as_ref().unwrap().node(node.id).unwrap();
                let spec = button.image.as_ref().unwrap();
                assert!(
                    state.assets.frame_count(spec) > 2,
                    "{suffix} disabled texture frame missing"
                );
                let expected = state
                    .assets
                    .draw(spec, Some(2), placed.rect, placed.clip, scale);
                let Some(SidebarDraw::Texture { image, .. }) = expected.first() else {
                    panic!("{suffix} disabled texture missing")
                };
                assert!(image.rgba().as_chunks::<4>().0.iter().any(|p| p[3] > 0));
                assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))), "{suffix} disabled frame not drawn");
                let normal = state
                    .assets
                    .draw(spec, Some(0), placed.rect, placed.clip, scale);
                let Some(SidebarDraw::Texture {
                    image: normal_image,
                    ..
                }) = normal.first()
                else {
                    panic!("{suffix} normal texture missing")
                };
                assert_ne!(
                    image.rgba(),
                    normal_image.rgba(),
                    "{suffix} disabled frame must be visually distinct"
                );
            }
        }
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::Cameo { rect, clip, .. } if rect[2] > clip[0] && rect[3] > clip[1] && rect[0] < clip[2] && rect[1] < clip[3])), "{name} must show a production cameo after deploying the MCV");
        assert!(
            !frame.radar_enabled,
            "fixture must start with radar offline"
        );
        let offline_spec = state
            .config
            .images
            .get(hud_id(side, "image_radar_offline"))
            .unwrap();
        let offline = state.assets.draw(
            offline_spec,
            None,
            [0.0, 0.0, 16.0, 16.0],
            [0.0, 0.0, 16.0, 16.0],
            1.0,
        );
        let Some(SidebarDraw::Texture {
            image: offline_image,
            ..
        }) = offline.first()
        else {
            panic!("offline radar texture missing")
        };
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image, .. } if std::sync::Arc::ptr_eq(image, offline_image))));
        let radar = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == hud_id(side, "radar"))
            .unwrap();
        let crate::ui_canvas::Widget::Minimap(spec) = &radar.widget else {
            panic!("missing minimap")
        };
        let layout = state.layout.as_ref().unwrap();
        let radar_rect = layout.node(radar.id).unwrap().rect;
        let content = spec.content_rect(radar_rect, layout.scale);
        let expected = state
            .assets
            .draw(offline_spec, None, radar_rect, radar_rect, layout.scale);
        let Some(SidebarDraw::Texture {
            rect: expected_rect,
            ..
        }) = expected.first()
        else {
            panic!("offline mask geometry missing")
        };
        assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image, rect, .. } if std::sync::Arc::ptr_eq(image, offline_image) && rect == expected_rect)));
        assert!(!minimap.contains_map(
            content,
            [radar_rect[0] + 1.0, (radar_rect[1] + radar_rect[3]) * 0.5]
        ));
        assert!(minimap.contains_map(
            content,
            [
                (content[0] + content[2]) * 0.5,
                (content[1] + content[3]) * 0.5
            ]
        ));
        let mut online_frame = frame.clone();
        online_frame.radar_enabled = true;
        for age in [0, 16, 32] {
            online_frame.frame = frame.frame + age;
            let online_draws = draw_for_frame(
                &mut state,
                FrameContext {
                    host,
                    frame: &online_frame,
                    selection: &selected,
                    camera: &camera,
                    sidebar: Some(&mut sidebar),
                    minimap: Some(&mut minimap),
                    visuals: Some(&visuals),
                    cursor: [-1.0, -1.0],
                    settings: Default::default(),
                    side: actual_side,
                    target: None,
                    tactical: None,
                },
            )
            .unwrap();
            assert_eq!(online_draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image, .. } if std::sync::Arc::ptr_eq(image, offline_image))),age==0, "offline artwork at transition tick {age}");
        }
        for suffix in [
            "repair_btn",
            "sell_btn",
            "prev",
            "next",
            "tab_0_btn",
            "tab_1_btn",
        ] {
            let expected = hud_id(side, suffix);
            let placed = state
                .layout
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .find(|placed| {
                    state
                        .config
                        .node(placed.id)
                        .is_some_and(|node| node.name == expected)
                })
                .unwrap();
            let point = [
                (placed.rect[0] + placed.rect[2]) * 0.5,
                (placed.rect[1] + placed.rect[3]) * 0.5,
            ];
            let hit = state
                .hit(point)
                .and_then(|id| state.config.node(id))
                .map(|node| node.name.as_str());
            assert_eq!(
                hit,
                Some(expected),
                "{expected} was covered by another HUD element"
            );
        }
        for node_name in [
            "group_1",
            "group_2",
            "group_3",
            "attack_move",
            "stop",
            "cheer",
            "select_type",
            "deploy",
            "guard",
            "command_toggle",
        ] {
            let node_name = hud_id(side, node_name);
            let placed = state
                .layout
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .find(|placed| {
                    state
                        .config
                        .node(placed.id)
                        .is_some_and(|node| node.name == node_name)
                })
                .unwrap();
            let point = [
                (placed.rect[0] + placed.rect[2]) * 0.5,
                (placed.rect[1] + placed.rect[3]) * 0.5,
            ];
            let hit = state
                .hit(point)
                .and_then(|id| state.config.node(id))
                .map(|node| node.name.as_str());
            assert_eq!(
                hit,
                Some(node_name),
                "{node_name} was covered by another HUD element"
            );
        }
        assert!(state.layout.as_ref().unwrap().nodes.iter().all(|placed| {
            state.config.node(placed.id).is_none_or(|node| {
                node.name != "Widget_Orders" && node.name != "Widget_SettingsOverlay"
            })
        }));
        let fallback_config =
            CanvasConfig::compile("skirmish-pack/ui-layout.ini", &input, host.symbols()).unwrap();
        let mut fallback = CanvasState::new(fallback_config, Default::default()).unwrap();
        let fallback_draws = draw_for_frame(
            &mut fallback,
            FrameContext {
                host,
                frame: &frame,
                selection: &selected,
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: Some(&mut minimap),
                visuals: Some(&visuals),
                cursor: [-1.0, -1.0],
                settings: Default::default(),
                side: actual_side,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        for label in [
            "Repair", "Sell", "Prev", "Next", "Team1", "Team2", "Select", "Deploy", "Guard", "<>",
        ] {
            assert!(fallback_draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { text, .. } | SidebarDraw::Text { text, .. } if text == label)), "{name} missing fallback label {label}");
        }
        let mut regions = Vec::new();
        let themed = [
            "image_radar_art",
            "image_radar_offline",
            "image_row",
            "image_tab_1",
            "image_tab_2",
            "image_tab_3",
            "image_credits",
            "image_repair",
            "image_sell",
            "image_middle",
            "image_top",
            "image_footer",
            "image_tail",
            "image_scroll_up",
            "image_scroll_down",
        ]
        .map(|role| hud_id(side, role));
        let command = [
            "image_command_rail",
            "image_command_tiles",
            "image_command_cap_left",
            "image_command_cap_right",
            "image_command_group_1",
            "image_command_group_2",
            "image_command_group_3",
            "image_command_select",
            "image_command_deploy",
            "image_command_guard",
            "image_command_attack_move",
            "image_command_stop",
            "image_command_planning",
            "image_command_cheer",
        ]
        .map(|role| hud_id(side, role));
        for key in themed.into_iter().chain(command) {
            let spec = state.config.images.get(key).expect("configured image");
            let disabled_frame = state.config.nodes.iter().find_map(|node| {
                if initial_disabled.contains(&node.id)
                    && let crate::ui_canvas::Widget::Button(button) = &node.widget
                    && button.image.as_ref() == Some(spec)
                {
                    button.disabled_frame
                } else {
                    None
                }
            });
            let probe = if key == hud_id(side, "image_command_rail")
                || key == hud_id(side, "image_command_tiles")
            {
                let node_name = if key == hud_id(side, "image_command_rail") {
                    hud_id(side, "command_rail_art")
                } else {
                    hud_id(side, "command_tile_art")
                };
                let node = state
                    .config
                    .nodes
                    .iter()
                    .find(|node| node.name == node_name)
                    .unwrap();
                state.layout.as_ref().unwrap().node(node.id).unwrap().rect
            } else {
                [0.0, 0.0, 16.0, 16.0]
            };
            if key == hud_id(side, "image_tab_1") {
                // Stand-alone, disabled previews are selectable as a *page*.
                assert_eq!(disabled_frame, (side == 0).then_some(2));
            }
            let expected = state.assets.draw(spec, disabled_frame, probe, probe, 1.0);
            let Some(SidebarDraw::Texture { image, .. }) = expected.first() else {
                panic!("{key} did not load retail texture");
            };
            assert!(
                image.rgba().as_chunks::<4>().0.iter().any(|p| p[3] > 0),
                "{key} is transparent"
            );
            let region = draws
                .iter()
                .find_map(|draw| match draw {
                    SidebarDraw::Texture {
                        image: actual,
                        rect,
                        clip,
                    } if std::sync::Arc::ptr_eq(actual, image)
                        && rect[2] > clip[0]
                        && rect[3] > clip[1]
                        && rect[0] < clip[2]
                        && rect[1] < clip[3] =>
                    {
                        Some([
                            rect[0].max(clip[0]),
                            rect[1].max(clip[1]),
                            rect[2].min(clip[2]),
                            rect[3].min(clip[3]),
                        ])
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{key} missing from visible HUD draws"));
            regions.push((key, region));
        }
        let mut geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &display_sprites),
            &selected,
            None,
            &[],
        );
        geometry.set_fog(Some(fog.clone()));
        geometry.set_world_clip(state.layout.as_ref().unwrap().tactical);
        let without_hud =
            pollster::block_on(profile_offscreen(&camera, &terrain, &geometry, 1)).unwrap();
        crate::sidebar_render::append_sidebar_with_font(
            &mut geometry,
            &camera,
            &draws,
            sidebar.font_path(),
        );
        let capture =
            pollster::block_on(profile_offscreen(&camera, &terrain, &geometry, 1)).unwrap();
        assert!(capture.draw_calls.terrain > 0 && capture.draw_calls.textures > 0);
        super::canvas_capture_ink::assert_counter_ink(
            &camera,
            &index,
            &terrain,
            &frame,
            &display_sprites,
            &selected,
            &fog,
            &draws,
            &sidebar,
            &mut state,
            actual_side,
            &capture.rgba,
        );
        for (key, region) in regions {
            let [left, top, right, bottom] = region;
            let mut changed = 0;
            for y in (top.max(0.0) as usize)..(bottom.min(SCREEN[1] as f32) as usize) {
                for x in (left.max(0.0) as usize)..(right.min(SCREEN[0] as f32) as usize) {
                    let offset = (y * SCREEN[0] as usize + x) * 4;
                    changed += usize::from(
                        capture.rgba[offset..offset + 3] != without_hud.rgba[offset..offset + 3],
                    );
                }
            }
            assert!(
                changed > 20,
                "{key} did not visibly change its output region"
            );
            println!("{key}: {changed} changed pixels");
        }
        if let Some(output) = artifact_dir("retail-skirmish-pack-canvas") {
            write_ppm(
                &output.join(format!("{}.ppm", name.to_ascii_lowercase())),
                &capture.rgba,
            );
        }
        let mut command_checks = Vec::new();
        for (node_name, image_name) in [
            ("group_1", "image_command_group_1"),
            ("group_2", "image_command_group_2"),
            ("group_3", "image_command_group_3"),
            ("attack_move", "image_command_attack_move"),
            ("stop", "image_command_stop"),
            ("cheer", "image_command_cheer"),
            ("select_type", "image_command_select"),
            ("deploy", "image_command_deploy"),
            ("guard", "image_command_guard"),
        ] {
            let node_name = hud_id(side, node_name);
            let image_name = hud_id(side, image_name);
            let placed = state
                .layout
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .find(|placed| {
                    state
                        .config
                        .node(placed.id)
                        .is_some_and(|node| node.name == node_name)
                })
                .unwrap();
            let point = [
                (placed.rect[0] + placed.rect[2]) * 0.5,
                (placed.rect[1] + placed.rect[3]) * 0.5,
            ];
            let spec = state.config.images.get(image_name).unwrap();
            let texture = state.assets.draw(
                spec,
                None,
                [0.0, 0.0, 16.0, 16.0],
                [0.0, 0.0, 16.0, 16.0],
                1.0,
            );
            let Some(SidebarDraw::Texture { image, .. }) = texture.first() else {
                panic!("{image_name} missing")
            };
            command_checks.push((node_name, point, image.clone()));
        }
        let toggle_placed = state
            .layout
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|placed| {
                state
                    .config
                    .node(placed.id)
                    .is_some_and(|node| node.name == hud_id(side, "command_toggle"))
            })
            .unwrap();
        let toggle_point = [
            (toggle_placed.rect[0] + toggle_placed.rect[2]) * 0.5,
            (toggle_placed.rect[1] + toggle_placed.rect[3]) * 0.5,
        ];
        let toggle = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == hud_id(side, "command_toggle"))
            .unwrap();
        let crate::ui_canvas::Widget::Button(button) = &toggle.widget else {
            panic!("missing toggle button")
        };
        let crate::ui_canvas::Action::ToggleOverlay(strip) = button.action else {
            panic!("missing toggle action")
        };
        state.toggle(strip);
        state.invalidate_presented();
        let collapsed = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame: &frame,
                selection: &selected,
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: Some(&mut minimap),
                visuals: Some(&visuals),
                cursor: [-1.0, -1.0],
                settings: Default::default(),
                side: actual_side,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        assert!(state.layout.as_ref().unwrap().nodes.iter().all(|placed| {
            state.config.node(placed.id).is_none_or(|node| {
                node.name != "Widget_Orders" && node.name != "Widget_SettingsOverlay"
            })
        }));
        let open_name = hud_id(side, "command_open");
        let open = state
            .layout
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|placed| {
                state
                    .config
                    .node(placed.id)
                    .is_some_and(|node| node.name == open_name)
            })
            .unwrap();
        let open_point = [
            (open.rect[0] + open.rect[2]) * 0.5,
            (open.rect[1] + open.rect[3]) * 0.5,
        ];
        assert_eq!(
            state
                .hit(open_point)
                .and_then(|id| state.config.node(id))
                .map(|node| node.name.as_str()),
            Some(open_name)
        );
        for &(node_name, point, ref image) in &command_checks {
            assert!(!collapsed.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))), "{node_name} still drawn while collapsed");
            assert_ne!(
                state
                    .hit(point)
                    .and_then(|id| state.config.node(id))
                    .map(|node| node.name.as_str()),
                Some(node_name),
                "{node_name} still hit while collapsed"
            );
        }
        if let Some(output) = artifact_dir("retail-skirmish-pack-canvas") {
            let mut geometry = geometry::build_with_sprites(
                &camera,
                &index,
                &terrain,
                (&frame, &[], &display_sprites),
                &selected,
                None,
                &[],
            );
            geometry.set_fog(Some(fog));
            geometry.set_world_clip(state.layout.as_ref().unwrap().tactical);
            crate::sidebar_render::append_sidebar_with_font(
                &mut geometry,
                &camera,
                &collapsed,
                sidebar.font_path(),
            );
            let capture =
                pollster::block_on(profile_offscreen(&camera, &terrain, &geometry, 1)).unwrap();
            write_ppm(
                &output.join(format!("{}-collapsed.ppm", name.to_ascii_lowercase())),
                &capture.rgba,
            );
        }
        state.toggle(strip);
        state.invalidate_presented();
        let reopened = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame: &frame,
                selection: &selected,
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: Some(&mut minimap),
                visuals: Some(&visuals),
                cursor: [-1.0, -1.0],
                settings: Default::default(),
                side: actual_side,
                target: None,
                tactical: None,
            },
        )
        .unwrap();
        assert_eq!(
            state
                .hit(toggle_point)
                .and_then(|id| state.config.node(id))
                .map(|node| node.name.as_str()),
            Some(hud_id(side, "command_toggle"))
        );
        for &(node_name, point, ref image) in &command_checks {
            assert!(reopened.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))), "{node_name} missing after reopening");
            assert_eq!(
                state
                    .hit(point)
                    .and_then(|id| state.config.node(id))
                    .map(|node| node.name.as_str()),
                Some(node_name)
            );
        }
        hud_cycle::Review {
            host,
            state,
            sidebar,
            minimap,
            camera,
            visuals: &visuals,
            terrain: &terrain,
            name,
            side,
        }
        .check();
    }
}
