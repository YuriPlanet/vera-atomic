// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional same-frame retail canvas evidence using the window's actual draw path.
use super::*;
use crate::ui_canvas::CanvasConfig;
use crate::window::hud::{CanvasState, FrameContext, draw_for_frame};
use crate::window::minimap::Minimap;
use engine_assets::ArchiveSource;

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
    for (side, name) in [(0, "Allied"), (5, "Soviet")] {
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
        let prefix = if side == 5 { "Soviet" } else { "" };
        let (mcv_name, ability_name, yard_name) = if side == 0 {
            ("AMCV", "Deploy", "GACNST")
        } else {
            ("SMCV", "DeploySoviet", "NACNST")
        };
        let mcv = one(host, PLAYER, mcv_name);
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: mcv,
            ability: host.symbols().ability(ability_name).unwrap(),
        }])
        .unwrap();
        until(host, 20, "MCV deploy", |host| {
            !collect(host, PLAYER, yard_name).is_empty()
        });
        let yard = one(host, PLAYER, yard_name);
        let mut sidebar = WindowSidebar::load(&pack.join("sidebar.ini"), host).unwrap();
        sidebar.load_cameos(&art.cameo_source().unwrap());
        let config =
            CanvasConfig::compile("skirmish-pack/ui-layout.ini", &input, host.symbols()).unwrap();
        config
            .validate_context(host.rules(), Some(&sidebar.panel_info()))
            .unwrap();
        let assets = crate::window::hud::preload(
            &config,
            Some(&layout_path),
            Some(&art.cameo_source().unwrap()),
        );
        let mut state = CanvasState::new(config, assets).unwrap();
        let frame = host.snapshot_for(PLAYER, None);
        let selected = BTreeSet::new();
        let anchor = host.sim().position(yard).unwrap().cell_floor();
        let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
        let terrain =
            StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
        let camera = Camera {
            center: project_cell(anchor.x, anchor.y, index.height(anchor.x, anchor.y)),
            size: SCREEN.map(|x| x as f32),
            zoom: 1.0,
        };
        let mut minimap = Minimap::new(host.terrain());
        minimap.set_rules(host.rules());
        minimap.set_terrain_art(host.terrain(), &art.terrain, &art.radar);
        let visual_ini = std::fs::read_to_string(pack.join("visuals.ini")).unwrap();
        let visual_config = VisualConfig::compile(
            "skirmish-pack/visuals.ini",
            &visual_ini,
            host.rules(),
            host.symbols(),
        )
        .unwrap();
        let mut visuals =
            SceneVisuals::load(visual_config, art.source(), host.map().bounds()).unwrap();
        visuals
            .update(&frame, &frame.transient_fx.cues, &Vec::<Option<i64>>::new())
            .unwrap();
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
                fx: 100,
                eva: 100,
                side: actual_side,
                target: None,
            },
        )
        .unwrap();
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
        let mut online_frame = frame.clone();
        online_frame.radar_enabled = true;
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
                fx: 100,
                eva: 100,
                side: actual_side,
                target: None,
            },
        )
        .unwrap();
        assert!(!online_draws.iter().any(|draw| matches!(draw, SidebarDraw::Texture { image, .. } if std::sync::Arc::ptr_eq(image, offline_image))), "offline artwork must disappear when radar is online");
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
                fx: 100,
                eva: 100,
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
            let expected = state.assets.draw(
                spec,
                None,
                [0.0, 0.0, 16.0, 16.0],
                [0.0, 0.0, 16.0, 16.0],
                1.0,
            );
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
            (&frame, &[], &visuals.sprites),
            &selected,
            None,
            &[],
        );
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
                fx: 100,
                eva: 100,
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
                (&frame, &[], &visuals.sprites),
                &selected,
                None,
                &[],
            );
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
                fx: 100,
                eva: 100,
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
        let menu = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == "SettingsOverlay")
            .unwrap()
            .id;
        state.toggle(menu);
        state.invalidate_presented();
        let menu_draws = draw_for_frame(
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
                fx: 100,
                eva: 100,
                side: actual_side,
                target: None,
            },
        )
        .unwrap();
        let orders = state
            .layout
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|placed| {
                state
                    .config
                    .node(placed.id)
                    .is_some_and(|node| node.name == "Orders")
            })
            .unwrap();
        let point = [
            (orders.rect[0] + orders.rect[2]) * 0.5,
            (orders.rect[1] + orders.rect[3]) * 0.5,
        ];
        assert_eq!(state.hit(point), Some(orders.id));
        assert!(state.eligible_now(host, &selected, orders.id, Some(&sidebar)));
        assert!(menu_draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { text, .. } | SidebarDraw::Text { text, .. } if text == "Unit Orders")));
    }
}

fn archive_has(source: &dyn ArchiveSource, archive: &str, name: &str) -> bool {
    source
        .read(archive, 1024 * 1024 * 1024)
        .ok()
        .flatten()
        .and_then(|bytes| engine_assets::mix_archive::MixArchive::from_shared(bytes).ok())
        .is_some_and(|mix| mix.read(name, 4 * 1024 * 1024).ok().flatten().is_some())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn capture(
    output: &Path,
    host: &SessionHost,
    frame: &RenderFramePacket,
    camera: &Camera,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    visuals: &SceneVisuals,
    selected: &BTreeSet<Handle>,
    sidebar: &mut WindowSidebar,
    minimap: &mut Minimap,
    source: &dyn ArchiveSource,
) {
    std::fs::create_dir_all(output).unwrap();
    let input = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/window/hud/ui-yr-classic.ini"
    ));
    let config = CanvasConfig::compile("ui-yr-classic.ini", input, host.symbols()).unwrap();
    let assets = crate::window::hud::preload(&config, None, Some(source));
    let mut state = CanvasState::new(config, assets).unwrap();
    let mut evidence = String::new();
    for (side, name) in [(0, "Allied"), (1, "Soviet"), (2, "Yuri")] {
        let mut roles = Vec::new();
        for role in ["Header", "Radar", "Row", "Tab0"] {
            let key = format!("{name}{role}");
            let spec = state.config.images.get(&key).expect("configured role");
            let frames = state.assets.frame_count(spec);
            let rendered = matches!(state.assets.draw(spec, None, [0.0, 0.0, 16.0, 16.0],
                [0.0, 0.0, 16.0, 16.0], 1.0).first(), Some(SidebarDraw::Texture { image, .. })
                if image.rgba().as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
            roles.push(format!("{role}: frames={frames} real_texture={rendered}"));
        }
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame,
                selection: selected,
                camera,
                sidebar: Some(&mut *sidebar),
                minimap: Some(&mut *minimap),
                visuals: Some(visuals),
                cursor: [-1.0, -1.0],
                fx: 100,
                eva: 100,
                side,
                target: None,
            },
        )
        .unwrap();
        let texture_count = draws
            .iter()
            .filter(|draw| matches!(draw, SidebarDraw::Texture { .. }))
            .count();
        let cameo_count = draws
            .iter()
            .filter(|draw| matches!(draw, SidebarDraw::Cameo { .. }))
            .count();
        let mut geometry = geometry::build_with_sprites(
            camera,
            index,
            terrain,
            (frame, &[], &visuals.sprites),
            selected,
            None,
            &[],
        );
        append_effects(&mut geometry, camera, index, visuals, frame.frame);
        append_meters(
            &mut geometry,
            camera,
            frame,
            &visuals.sprites,
            &meter_colors(visuals.config()),
            (selected, None),
        );
        geometry.set_world_clip(state.layout.as_ref().unwrap().tactical);
        crate::sidebar_render::append_sidebar_with_font(
            &mut geometry,
            camera,
            &draws,
            sidebar.font_path(),
        );
        let capture = pollster::block_on(profile_offscreen(camera, terrain, &geometry, 1)).unwrap();
        assert!(capture.draw_calls.terrain > 0 && capture.draw_calls.opaque_sprites > 0);
        let file = format!("{}.ppm", name.to_ascii_lowercase());
        write_ppm(&output.join(&file), &capture.rgba);
        let line = format!(
            "{name}: frame={} image={file} textures={texture_count} cameos={cameo_count}; {}",
            frame.frame,
            roles.join(", ")
        );
        println!("{line}");
        evidence.push_str(&line);
        evidence.push('\n');
        if side == 2 {
            let yuri_shell = archive_has(source, "sidec02md.mix", "side1.shp");
            let common_shell = archive_has(source, "sidec02.mix", "side1.shp");
            let origin = format!(
                "Yuri source: sidec02md.mix/radary.shp={}, sidec02md.mix/radaryuri.pal={}, sidec02md.mix/side1.shp={yuri_shell}, sidec02.mix/side1.shp={common_shell}; shared Soviet shell fallback={}",
                archive_has(source, "sidec02md.mix", "radary.shp"),
                archive_has(source, "sidec02md.mix", "radaryuri.pal"),
                !yuri_shell && common_shell
            );
            println!("{origin}");
            evidence.push_str(&origin);
            evidence.push('\n');
        }
    }
    std::fs::write(output.join("assets.txt"), evidence).unwrap();
}
