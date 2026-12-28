// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{production_visibility::place, secret_lab_visibility::spawn_new, *};
use crate::window::pack_hud::hud_id;
use crate::{
    Camera,
    sidebar::GridVisual,
    ui_canvas::{CanvasConfig, assets::CanvasAssets},
    window::{
        controls::Hotkeys,
        hud::{CanvasState, FrameContext, draw_for_frame},
    },
};
use engine_schema::{RuleKind, RuleSources};
use engine_sim::ScopeTarget;
use std::{collections::BTreeSet, path::PathBuf};

fn pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
}

pub(super) fn session(side: u32) -> (SessionHost, WindowSidebar, CanvasState) {
    world(side, &[])
}

pub(super) fn world(
    side: u32,
    deposits: &[(i32, i32)],
) -> (SessionHost, WindowSidebar, CanvasState) {
    let paths = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let compiled = compile_layers(&paths.layers().collect::<Vec<_>>()).unwrap();
    let map = StaticMap::from_cells(
        (0..40)
            .flat_map(|y| {
                (0..40).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let resource = engine_schema::TileResourceId(
        compiled
            .symbols
            .iter()
            .find(|s| s.kind == RuleKind::TileResource && s.name == "TileResource_OreField")
            .unwrap()
            .id,
    );
    let scene = engine_sim::InitialScene {
        resources: deposits
            .iter()
            .map(|&(x, y)| engine_sim::InitialTileResource {
                cell: CellCoord { x, y },
                resource,
                amount: 12,
            })
            .collect(),
        ..Default::default()
    };
    let host = SessionHost::new_shared_with_scene(
        map.into(),
        compiled,
        vec![
            HouseSetup { side, alliance: 0 },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        scene,
        vec![],
    )
    .unwrap();
    let sidebar = WindowSidebar::load(&pack().join("sidebar.ini"), &host).unwrap();
    let source = crate::ini::read_bundle(&pack().join("ui-layout.ini"), 1024 * 1024).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &source, host.symbols()).unwrap();
    let state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    (host, sidebar, state)
}

pub(super) fn draw(
    host: &SessionHost,
    sidebar: &mut WindowSidebar,
    state: &mut CanvasState,
    width: f32,
    height: f32,
) -> (Vec<GridVisual>, Vec<SidebarDraw>) {
    let camera = Camera {
        center: [0., 0.],
        size: [width, height],
        zoom: 1.,
    };
    let selection = BTreeSet::new();
    let frame = host.snapshot();
    let draws = draw_for_frame(
        state,
        FrameContext {
            host,
            frame: &frame,
            selection: &selection,
            camera: &camera,
            sidebar: Some(sidebar),
            minimap: None,
            visuals: None,
            cursor: [-1., -1.],
            settings: Default::default(),
            side: host.houses()[0].side,
            target: None,
            tactical: None,
        },
    )
    .unwrap();
    state.commit_presented(false);
    sidebar.commit_canvas_presented(&selection);
    let node = state
        .config
        .nodes
        .iter()
        .find(|node| node.name == "Widget_SupportRail")
        .unwrap();
    let visuals = sidebar
        .canvas_grid_visuals(node.id, frame.frame, &selection)
        .unwrap_or_default()
        .to_vec();
    assert!(!state.presented_budget_exceeded());
    for (index, item) in visuals.iter().enumerate() {
        let (id, slot, point) = state.rail_position(Some(index as u8)).unwrap();
        assert_eq!((id, slot), (node.id, index as u16));
        assert!(crate::ui_canvas::layout::contains(item.clip, point));
        let tip = sidebar.canvas_grid_tooltip(id, point, frame.frame, &selection, None);
        assert!(!tip.is_empty());
        assert!(tip.iter().all(|draw| !matches!(draw,SidebarDraw::ClippedText{text,..} if text.contains('$')||text.contains("Charge:"))), "a one-charge token is not a cash price: {tip:?}");
    }
    (visuals, draws)
}

fn names<'a>(host: &'a SessionHost, visuals: &[GridVisual]) -> Vec<&'a str> {
    visuals
        .iter()
        .map(|v| {
            host.symbols()
                .iter()
                .find(|s| s.kind == RuleKind::UiButton && s.id == v.button.0)
                .unwrap()
                .name
                .as_str()
        })
        .collect()
}

fn install(host: &mut SessionHost) -> EntityId {
    let (yard, lab, major, minor, support) = match host.houses()[0].side {
        0 => ("GACNST", "GATECH", "GAWEAT", "GACSPH", "AMRADR"),
        5 => ("NACNST", "NATECH", "NAMISL", "NAIRON", "NARADR"),
        9 => ("YACNST", "YATECH", "YAPPET", "YAGNTC", "NAPSIS"),
        _ => unreachable!(),
    };
    spawn_new(host, yard, 0, 11, 11);
    spawn_new(host, "AMCV", 1, 34, 34);
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter: host.symbols().counter("Power_Supply").unwrap(),
        delta: 1800,
    }])
    .unwrap();
    place(host, lab, 15, 10);
    place(host, major, 10, 15);
    place(host, minor, 6, 10);
    place(host, support, 10, 7);
    spawn_new(host, "CAAIRP", 0, 25, 25)
}

#[test]
fn rail_three_profiles_share_defense_art_and_timers_without_selecting_a_building() {
    for (side, expected) in [
        (
            0,
            [
                "LightningStorm_Button",
                "ChronoSphere_Button",
                "AmericanParaDropSpecial_Button",
                "ForceShield_Button",
                "ParaDropSpecial_Button",
            ],
        ),
        (
            5,
            [
                "Nuke_Button",
                "IronCurtain_Button",
                "SpyPlaneSpecial_Button",
                "ForceShield_Button",
                "ParaDropSoviet_Button",
            ],
        ),
        (
            9,
            [
                "PsychicDominator_Button",
                "GeneticConverter_Button",
                "PsychicReveal_Button",
                "ForceShield_Button",
                "ParaDropYuri_Button",
            ],
        ),
    ] {
        let (mut host, mut sidebar, mut state) = session(side);
        assert!(
            draw(&host, &mut sidebar, &mut state, 800., 600.)
                .0
                .is_empty()
        );
        assert_eq!(state.presented_hit([10., 240.]), None);
        install(&mut host);
        let panel = sidebar.active_panel();
        for (w, h) in [(640., 400.), (800., 600.), (1440., 900.)] {
            let (items, _) = draw(&host, &mut sidebar, &mut state, w, h);
            assert_eq!(names(&host, &items), expected, "side={side}");
            assert_eq!(items[0].rect[0], items[2].rect[0]);
            assert_eq!(items[3].rect[0], items[4].rect[0]);
            assert!(items[2].rect[2] < items[3].rect[0]);
            for item in &items {
                assert!(
                    item.progress.is_some() && !item.enabled,
                    "side={side}: {item:?}"
                );
            }
            assert_eq!(
                state.presented_hit([items[2].rect[2] + 1., items[2].rect[1] + 2.]),
                None
            );
            assert_eq!(sidebar.active_panel(), panel);
        }
        sidebar.toggle_rail();
        assert!(
            draw(&host, &mut sidebar, &mut state, 800., 600.)
                .0
                .is_empty()
        );
        assert!(state.rail_position(None).is_some());
        assert!(state.rail_position(Some(0)).is_none());
        sidebar.toggle_rail();
        assert_eq!(
            names(&host, &draw(&host, &mut sidebar, &mut state, 800., 600.).0),
            expected
        );
    }
}

#[test]
fn rail_late_columns_and_reordered_hotkeys_use_presented_authority() {
    let (mut host, mut sidebar, mut state) = session(0);
    let first = install(&mut host);
    let extra = spawn_new(&mut host, "CAAIRP", 0, 28, 20);
    let keys = Hotkeys::parse("keys", "[Hotkeys]\nRail5=Num5\nRail4=Num4\n").unwrap();
    sidebar.set_rail_keys(&keys);
    {
        let (before, _) = draw(&host, &mut sidebar, &mut state, 800., 600.);
        assert_eq!(before.len(), 5);
        let (id, _, point) = state.rail_position(Some(4)).unwrap();
        assert_eq!(
            sidebar.presented_grid_hit(id, point, false, &BTreeSet::new()),
            None
        );
    };
    host.step(&[Command::Despawn { entity: first }]).unwrap();
    for _ in 0..3600 {
        host.step(&[]).unwrap();
    }
    let (charged, _) = draw(&host, &mut sidebar, &mut state, 800., 600.);
    assert_eq!(charged[4].caption.as_deref(), Some("Num5"));
    let selection = BTreeSet::new();
    let (id, _, point) = state.rail_position(Some(4)).unwrap();
    let hit = sidebar
        .presented_grid_hit(id, point, false, &selection)
        .unwrap();
    let ability = host.symbols().ability("ParaDropSpecial").unwrap();
    assert_eq!(
        sidebar.fresh_grid_click(id, point, false, &host, &selection, hit, false),
        [Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: extra.into(),
            ability
        }]
    );
    let major = host
        .sim()
        .entities()
        .find(|&e| host.sim().template(e) == host.symbols().template("GAWEAT"))
        .unwrap();
    host.step(&[Command::Despawn { entity: major }]).unwrap();
    let (moved, _) = draw(&host, &mut sidebar, &mut state, 800., 600.);
    assert_eq!(moved[3].caption.as_deref(), Some("Num4"));
    assert!(state.rail_position(Some(4)).is_none());
    let (node, _, pos) = state.rail_position(Some(3)).unwrap();
    let latest = sidebar
        .presented_grid_hit(node, pos, false, &selection)
        .unwrap();
    host.step(&[Command::Despawn { entity: extra }]).unwrap();
    assert!(
        sidebar
            .fresh_grid_click(node, pos, false, &host, &selection, latest, false)
            .is_empty()
    );
    let (remaining, _) = draw(&host, &mut sidebar, &mut state, 800., 600.);
    assert_eq!(remaining.len(), 3);
}

#[test]
#[ignore = "requires local retail archives"]
fn retail_rail_mounted_art_and_shared_cameos() {
    use crate::ui_canvas::Widget;
    use std::collections::BTreeSet;
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let mut sources = crate::app::retail::open_visual_sources(&root).unwrap();
    sources.mount_pack(&pack()).unwrap();
    let cameos = sources.cameo_source().unwrap();
    let mut checked = BTreeSet::new();
    for side in [0, 5, 9] {
        let (mut host, mut sidebar, mut state) = session(side);
        state.assets = crate::window::hud::preload(
            &state.config,
            Some(&pack().join("ui-layout.ini")),
            Some(&sources),
        );
        let Widget::SlotGrid(grid) = &state
            .config
            .nodes
            .iter()
            .find(|n| n.name == "Widget_SupportRail")
            .unwrap()
            .widget
        else {
            panic!("rail required")
        };
        let skin = grid.rail.as_ref().unwrap().skin(side).unwrap();
        for mark in [&state.config.comms.beacon, &state.config.comms.radar_beacon] {
            let spec = mark.as_ref().unwrap();
            let count = state.assets.frame_count(spec);
            eprintln!("beacon {:?} {count} frames", spec.image);
            assert!(count > 0);
            let area = [0., 0., 200., 200.];
            for at in 0..count {
                let draws = state.assets.draw(spec, Some(at as u32), area, area, 1.);
                assert!(matches!(&draws[..], [SidebarDraw::Texture { .. }]));
            }
        }
        for name in [
            "image_command_rail",
            "image_command_tiles",
            "image_command_group_1",
            "image_command_group_2",
            "image_command_group_3",
            "image_command_deploy",
            "image_command_stop",
            "image_command_attack_move",
            "image_command_cheer",
            "image_command_beacon",
            "image_command_planning",
        ] {
            let key = hud_id(side, name);
            let spec = &state.config.images[key];
            let clip = [0., 0., 4096., 32.];
            let draws = state.assets.draw(spec, None, clip, clip, 1.0);
            assert!(!draws.is_empty()&&draws.iter().all(|d| matches!(d,SidebarDraw::Texture{image,..} if image.width<=crate::sprite::MAX_SPRITE_FRAME_EXTENT)),"{key}");
        }
        for spec in [&skin.on, &skin.off, &skin.top, &skin.center, &skin.bottom] {
            let name = spec.image.as_deref().unwrap();
            assert!(name.starts_with(if side == 0 { "swside01" } else { "swside02" }));
            if !checked.insert(name.to_owned()) {
                continue;
            }
            let frames = state.assets.frame_count(spec);
            if let Some((origin, _)) = sources.read_with_origin(name, 4 << 20).unwrap() {
                assert_eq!(frames, 1, "{name} in {origin}");
                eprintln!("{name}: decoded from {origin}");
            } else {
                assert_eq!(frames, 0);
                assert!(spec.fallback_color.is_some());
                eprintln!("{name}: missing (configured fallback)");
            }
        }
        assert!(
            state.assets.frame_count(&skin.clock) > 1,
            "side {side} needs the real clock"
        );
        sidebar.load_cameos(&cameos);
        install(&mut host);
        let (icons, draws) = draw(&host, &mut sidebar, &mut state, 800., 600.);
        assert_eq!(icons.len(), 5);
        for icon in icons {
            assert!(
                draws
                    .iter()
                    .any(|d| matches!(d,SidebarDraw::Cameo{clip,..} if *clip==icon.clip)),
                "side {side} missing {:?}",
                icon.button
            );
        }
    }
    assert_eq!(checked.len(), 10);
}

#[test]
fn rail_rejects_invalid_data_before_first_draw() {
    let (host, sidebar, _) = session(0);
    let source = crate::ini::read_bundle(&pack().join("ui-layout.ini"), 1024 * 1024).unwrap();
    for (old, new) in [
        ("Rail.Rows=3", "Rail.Rows=0"),
        ("Ratio=AtMost,99%,50%", "Ratio=AtMost,50%,50%"),
        ("Ratio=Above,75%,100%", "Ratio=Above,100%,75%"),
        ("Ratio=Above,75%,100%", "Ratio=Above,75,100%"),
        (
            "RouteActivity(CMIN,HARV,SMIN,YAREFN)",
            "RouteActivity(CMIN,CMIN)",
        ),
        ("RouteActivity(CMIN,HARV,SMIN,YAREFN)", "RouteActivity()"),
        ("Compare=Power_Supply", "Compare=UnknownSource"),
        ("Preference=RouteActivity", "Preference=Program"),
        ("OfflineColor=128,128,128,255", ""),
        ("Rail.Rows=3", "Rail.Rows=257"),
        ("Rail.Sides.Group_Yuri=9", "Rail.Sides.Group_Yuri=9,9"),
        ("Rail.Sides.Group_Yuri=9", "Rail.Sides.Group_Yuri=5"),
        (
            "Rail.Button.Nuke_Button=3,1,Group_Soviet,Group_Soviet",
            "Rail.Button.Nuke_Button=3,1,Group_Soviet,Group_Allied",
        ),
        (
            "Rail.Button.Nuke_Button=3,1,Group_Soviet,Group_Soviet",
            "Rail.Button.Nuke_Button=3,1,missing",
        ),
        ("Rail.Button.Nuke_Button=3,1", "Rail.Button.Nuke_Button=3,0"),
        (
            "Rail.Button.Nuke_Button=3,1",
            "Rail.Button.NoSuchButton=3,1",
        ),
        ("Rail.Button.Nuke_Button=3,1", "Rail.Button.Nuke_Button=3,3"),
    ] {
        assert!(source.contains(old), "{old}");
        let changed = source.replace(old, new);
        if let Ok(config) = CanvasConfig::compile("ui-layout.ini", &changed, host.symbols()) {
            assert!(
                config
                    .validate_sidebar(host.rules(), Some(sidebar.model()))
                    .is_err(),
                "{new}"
            );
        }
    }
}

#[test]
fn capture_moves_timer_visibility_and_button_authority_to_the_new_owner() {
    let (mut host, mut sidebar, mut state) = session(0);
    spawn_new(&mut host, "AMCV", 0, 32, 33);
    spawn_new(&mut host, "SMCV", 1, 37, 33);
    let airfield = spawn_new(&mut host, "CAAIRP", 1, 10, 10);
    let cast = host.symbols().ability("ParaDropSpecial").unwrap();
    let ordinal = std::num::NonZeroU8::MIN;
    for house in [LOCAL_HOUSE, HouseId(1)] {
        assert!(
            host.sim()
                .observe_ability_timer(house, airfield, cast, ordinal)
                .is_none()
        );
        let before = draw(&host, &mut sidebar, &mut state, 800., 600.).0;
        assert_eq!(before.len(), usize::from(house != LOCAL_HOUSE));
        let engineer = spawn_new(&mut host, "ENGINEER", house.0, 9, 10);
        host.step(&[Command::RequestAbility {
            house,
            caster: engineer.into(),
            ability: host.symbols().ability("Engineer_Capture").unwrap(),
        }])
        .unwrap();
        host.step(&[Command::SelectAbilityTarget {
            house,
            caster: engineer.into(),
            cast: host.sim().cast_sessions(engineer)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(airfield),
        }])
        .unwrap();
        for _ in 0..60 {
            if host.sim().owner(airfield) == Some(house) {
                break;
            }
            host.step(&[]).unwrap();
        }
        assert_eq!(host.sim().owner(airfield), Some(house));
        let after = draw(&host, &mut sidebar, &mut state, 800., 600.).0;
        assert_eq!(after.len(), usize::from(house == LOCAL_HOUSE));
        assert!(
            host.sim()
                .observe_ability_timer(house, airfield, cast, ordinal)
                .is_some()
        );
    }
    assert!(
        host.sim()
            .observe_ability_timer(LOCAL_HOUSE, airfield, cast, ordinal)
            .is_none()
    );
    assert!(state.rail_position(None).is_none());
}

#[test]
fn production_progress_uses_observed_orders_and_survives_page_changes() {
    use crate::sidebar::TacticalTab;
    for (side, yard, build) in [
        (0, "GACNST", "GAPOWR_Build"),
        (5, "NACNST", "NAPOWR_Build"),
        (9, "YACNST", "YAPOWR_Build"),
    ] {
        let (mut host, mut sidebar, mut state) = session(side);
        let caster = spawn_new(&mut host, yard, 0, 11, 11);
        spawn_new(&mut host, "AMCV", 1, 34, 34);
        let id = sidebar
            .panel_info()
            .into_iter()
            .find(|p| p.tactical_tab == Some(TacticalTab::Structure))
            .unwrap()
            .id;
        draw(&host, &mut sidebar, &mut state, 800., 600.);
        assert_eq!(sidebar.panel_progress(id), None);
        host.step(&[
            Command::AddCounter {
                target: ScopeTarget::House(LOCAL_HOUSE),
                counter: host.symbols().counter("Economy_Credits").unwrap(),
                delta: 1000,
            },
            Command::RequestAbility {
                house: LOCAL_HOUSE,
                caster: caster.into(),
                ability: host.symbols().ability(build).unwrap(),
            },
        ])
        .unwrap();
        for _ in 0..15 {
            host.step(&[]).unwrap();
        }
        let indicator = state
            .config
            .layout_for_side(side)
            .unwrap()
            .dialog
            .highlight
            .unwrap()
            .map(|channel| f32::from(channel) / 255.0);
        let paint = |draws: &[SidebarDraw]| {
            draws.iter().find_map(|d| match d {
                SidebarDraw::Rect { rect, color } if *color == indicator => Some(rect[2] - rect[0]),
                _ => None,
            })
        };
        let (_, draws) = draw(&host, &mut sidebar, &mut state, 800., 600.);
        let first = sidebar.panel_progress(id).unwrap();
        assert!(first > 0. && first < 1.);
        let width = paint(&draws).expect("missing artwork uses the theme's in-tab indicator");
        assert!(sidebar.select_tactical_tab(TacticalTab::Defense));
        for _ in 0..45 {
            host.step(&[]).unwrap();
        }
        let (_, draws) = draw(&host, &mut sidebar, &mut state, 800., 600.);
        assert!(sidebar.panel_progress(id).is_some_and(|n| n > first));
        assert!(paint(&draws).is_some_and(|w| w > width));
    }
}
