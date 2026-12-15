// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional same-frame retail canvas evidence using the window's actual draw path.
use super::*;
use crate::ui_canvas::CanvasConfig;
use crate::window::hud::{CanvasState, FrameContext, draw_for_frame};
use crate::window::minimap::Minimap;
use engine_assets::ArchiveSource;

#[path = "menu.rs"]
mod menu;

#[test]
#[ignore = "requires the local retail YR assets and an offscreen GPU adapter"]
fn retail_skirmish_pack_canvas_countries() {
    use crate::app::cncnet;

    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let source = retail::open_visual_sources(&root).unwrap();
    let mix = source
        .read("multimd.mix", 1024 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
        .unwrap()
        .read("xmp29u2.map", 16 * 1024 * 1024)
        .unwrap()
        .expect("The Alamo map in multimd.mix");
    let layout_path = pack.join("ui-layout.ini");
    let input = std::fs::read_to_string(&layout_path).unwrap();
    for (side, name) in [(0, "Allied"), (8, "Soviet"), (9, "Yuri")] {
        let config = cncnet::parse(
            &format!("[Settings]\nSide={side}\nBases=Yes\nUnitCount=0\n"),
            "",
        )
        .unwrap();
        let (_, mut session, art) =
            cncnet::load_session_with_art_from_inputs(&root, config, &map, Some(&pack)).unwrap();
        let host = &mut session.host;
        let actual_side = host.houses()[PLAYER.0 as usize].side;
        assert_eq!(actual_side, side);
        let prefix = if side == 0 { "" } else { name };
        let (mcv_name, ability_name, yard_name) = match side {
            9 => ("PCV", "DeployYard", "YACNST"),
            8 => ("SMCV", "DeploySoviet", "NACNST"),
            _ => ("AMCV", "Deploy", "GACNST"),
        };
        let mcv = one(host, PLAYER, mcv_name);
        let mcv_start = host.sim().position(mcv).unwrap().cell_floor();
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: mcv,
            ability: host.symbols().ability(ability_name).unwrap(),
        }])
        .unwrap();
        until(host, 20, "MCV deploy", |host| {
            !collect(host, PLAYER, yard_name).is_empty()
        });
        while host.sim().frame() < 90 {
            host.step(&[]).unwrap();
        }
        assert_eq!(host.sim().frame(), 90);
        let yard = one(host, PLAYER, yard_name);
        let mut sidebar = WindowSidebar::load(&pack.join("sidebar.ini"), host).unwrap();
        sidebar.load_cameos(&art.cameo_source().unwrap());
        let config =
            CanvasConfig::compile("skirmish-pack/ui-layout.ini", &input, host.symbols()).unwrap();
        config
            .validate_context(host.rules(), Some(&sidebar.panel_info()))
            .unwrap();
        let mut assets = crate::window::hud::preload(
            &config,
            Some(&layout_path),
            Some(&art.cameo_source().unwrap()),
        );
        for node in &config.nodes {
            if let crate::ui_canvas::Widget::SlotGrid(grid) = &node.widget {
                let mask = grid.disabled_overlay.as_ref().unwrap();
                let [SidebarDraw::Texture { rect, clip, .. }] =
                    &assets.draw(mask, None, [0., 0., 60., 48.], [0., 0., 60., 48.], 1.)[..]
                else {
                    panic!("retail disabled mask missing")
                };
                assert_eq!(*clip, [0., 0., 60., 48.]);
                assert!(rect[2] >= 60. && rect[3] >= 48.);
            }
        }
        let mut state = CanvasState::new(config, assets).unwrap();
        let frame = host.snapshot_for(PLAYER, None);
        let selected = BTreeSet::new();
        let anchor = host.sim().position(yard).unwrap().cell_floor();
        assert_eq!((anchor.x, anchor.y), (mcv_start.x - 1, mcv_start.y - 1));
        let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
        let camera = Camera {
            center: project_cell(
                mcv_start.x,
                mcv_start.y,
                index.height(mcv_start.x, mcv_start.y),
            ),
            size: SCREEN.map(|x| x as f32),
            zoom: 1.0,
        };
        let mut minimap = Minimap::new(host.terrain());
        minimap.set_rules(host.rules());
        minimap.set_terrain_art(host.terrain(), &art.terrain, &art.radar);
        let visual_ini = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
        let (terrain, visuals, display_sprites) =
            super::canvas_world::prepare(host, &frame, &art, &index, &visual_ini);
        let fog_view = frame.fog.as_ref().expect("pack observer fog");
        let style = visuals.config().unwrap().fog_visual();
        let fog = geometry::FogRender {
            view: fog_view.clone(),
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
                volumes: [100; 3],
                side: actual_side,
                target: None,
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
            .find(|node| node.name == format!("{name}Slots"))
            .unwrap();
        let layout = state.layout.as_ref().unwrap();
        let placed = layout.node(grid.id).unwrap();
        assert_eq!(placed.grid.unwrap().full_rows, 7, "{name} full rows");
        assert_eq!(placed.slots.len(), 14, "{name} seven two-column rows");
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
            for suffix in ["Tab2Btn", "Tab3Btn"] {
                let node = state
                    .config
                    .nodes
                    .iter()
                    .find(|node| node.name == format!("{prefix}{suffix}"))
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
            .get(&format!("{name}RadarOffline"))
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
            .find(|node| node.name == format!("{name}Radar"))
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
                    volumes: [100; 3],
                    side: actual_side,
                    target: None,
                },
            )
            .unwrap();
            assert_eq!(online_draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image, .. } if std::sync::Arc::ptr_eq(image, offline_image))),age==0, "offline artwork at transition tick {age}");
        }
        for suffix in ["RepairBtn", "SellBtn", "Prev", "Next", "Tab0Btn", "Tab1Btn"] {
            let expected = format!("{name}{suffix}");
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
                Some(expected.as_str()),
                "{expected} was covered by another HUD element"
            );
        }
        for node_name in [
            "Group1",
            "Group2",
            "SelectType",
            "Deploy",
            "Guard",
            "CommandToggle",
        ] {
            let node_name = format!("{prefix}{node_name}");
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
                Some(node_name.as_str()),
                "{node_name} was covered by another HUD element"
            );
        }
        assert!(state.layout.as_ref().unwrap().nodes.iter().all(|placed| {
            state
                .config
                .node(placed.id)
                .is_none_or(|node| node.name != "Orders" && node.name != "Settings")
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
                volumes: [100; 3],
                side: actual_side,
                target: None,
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
            "RadarArt",
            "RadarOffline",
            "Row",
            "Tab1",
            "Tab2",
            "Tab3",
            "Credits",
            "Repair",
            "Sell",
            "Middle",
            "Top",
            "Footer",
            "Tail",
            "ScrollUp",
            "ScrollDown",
        ]
        .map(|role| format!("{name}{role}"));
        let command = [
            "Rail", "Tiles", "CapLeft", "CapRight", "Group1", "Group2", "Select", "Deploy", "Guard",
        ]
        .map(|role| format!("{prefix}Command{role}"));
        for key in themed.into_iter().chain(command) {
            let spec = state.config.images.get(&key).expect("configured image");
            let button_name = match key.strip_prefix(name) {
                Some("ScrollUp") => format!("{name}Prev"),
                Some("ScrollDown") => format!("{name}Next"),
                _ => format!("{key}Btn"),
            };
            let disabled_frame = state.config.nodes.iter().find_map(|node| {
                if node.name == button_name
                    && initial_disabled.contains(&node.id)
                    && let crate::ui_canvas::Widget::Button(button) = &node.widget
                {
                    button.disabled_frame
                } else {
                    None
                }
            });
            let probe = if key == format!("{prefix}CommandRail")
                || key == format!("{prefix}CommandTiles")
            {
                let node_name = if key.ends_with("Rail") {
                    format!("{prefix}CommandRailArt")
                } else {
                    format!("{prefix}CommandTileArt")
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
            if key == format!("{name}Tab1") {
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
            name,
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
            ("Group1", "CommandGroup1"),
            ("Group2", "CommandGroup2"),
            ("SelectType", "CommandSelect"),
            ("Deploy", "CommandDeploy"),
            ("Guard", "CommandGuard"),
        ] {
            let node_name = format!("{prefix}{node_name}");
            let image_name = format!("{prefix}{image_name}");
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
            let spec = state.config.images.get(&image_name).unwrap();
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
                    .is_some_and(|node| node.name == format!("{prefix}CommandToggle"))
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
            .find(|node| node.name == format!("{prefix}CommandToggle"))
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
                volumes: [100; 3],
                side: actual_side,
                target: None,
            },
        )
        .unwrap();
        assert!(state.layout.as_ref().unwrap().nodes.iter().all(|placed| {
            state
                .config
                .node(placed.id)
                .is_none_or(|node| node.name != "Orders" && node.name != "Settings")
        }));
        let open_name = format!("{prefix}CommandOpen");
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
            Some(open_name.as_str())
        );
        for (node_name, point, image) in &command_checks {
            assert!(!collapsed.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))), "{node_name} still drawn while collapsed");
            assert_ne!(
                state
                    .hit(*point)
                    .and_then(|id| state.config.node(id))
                    .map(|node| node.name.as_str()),
                Some(node_name.as_str()),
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
                volumes: [100; 3],
                side: actual_side,
                target: None,
            },
        )
        .unwrap();
        assert_eq!(
            state
                .hit(toggle_point)
                .and_then(|id| state.config.node(id))
                .map(|node| node.name.as_str()),
            Some(format!("{prefix}CommandToggle").as_str())
        );
        for (node_name, point, image) in &command_checks {
            assert!(reopened.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image: actual, .. } if std::sync::Arc::ptr_eq(actual, image))), "{node_name} missing after reopening");
            assert_eq!(
                state
                    .hit(*point)
                    .and_then(|id| state.config.node(id))
                    .map(|node| node.name.as_str()),
                Some(node_name.as_str())
            );
        }
        menu::check(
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
                volumes: [100; 3],
                side: actual_side,
                target: None,
            },
        );
    }
}
