// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_net::MAX_RECORDING_FRAMES;
use reload::{ConfigPaths, SandboxReload};
use std::path::{Path, PathBuf};

fn spawn_rate(speed: u8) -> u32 {
    // CnCNet counts down from the fastest speed. Cap unlimited at the same rate.
    timing::RATES[timing::RATES
        .len()
        .saturating_sub(usize::from(speed.max(1)))]
}

fn percent(volume: f32) -> u8 {
    (volume.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn apply_pack_defaults(config_paths: &mut ConfigPaths, pack: &Path) {
    let use_pack_canvas = config_paths.sidebar.is_none();
    for (target, name) in [
        (&mut config_paths.visuals, "visuals.ini"),
        (&mut config_paths.audio, "audio.ini"),
        (&mut config_paths.sidebar, "sidebar.ini"),
        (&mut config_paths.ui_layout, "ui-layout.ini"),
        (&mut config_paths.strings, "strings.ini"),
        (&mut config_paths.hotkeys, "hotkeys.ini"),
    ] {
        let path = pack.join(name);
        if target.is_none() && (name != "ui-layout.ini" || use_pack_canvas) && path.is_file() {
            *target = Some(path);
        }
    }
}

pub(super) fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!(
            "VERA Atomic {} - VERA Atomic Contributors (GPL-3.0-only)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    let is_spawn = args
        .first()
        .is_some_and(|a| a.eq_ignore_ascii_case("-SPAWN"));
    let bare_scenario = !is_spawn
        && args.first().is_some_and(|arg| !arg.starts_with('-'))
        && (args.len() < 3 || args[1].starts_with('-') || args[2].starts_with('-'));
    let legacy =
        !is_spawn && !bare_scenario && args.first().is_some_and(|arg| !arg.starts_with('-'));
    if args
        .first()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        println!(
            "Usage: vera-client [NAME|DIR | --scenario NAME|DIR | -SPAWN] [--pack DIR] [--assets DIR] [--map PATH] [--scene PATH] [--rules PATH] [--presets PATH]... [--sidebar PATH] [--ui-layout PATH] [--visuals PATH] [--audio PATH] [--strings PATH] [--ai PATH] [--hotkeys PATH] [--csf PATH] [--record PATH] [--frames N] [--tps 10|12|15|20|30|60] [--mute] [--right-click-orders] [--subframe-interpolation]"
        );
        return Ok(());
    }
    let mut scenario_name: Option<PathBuf> = bare_scenario.then(|| PathBuf::from(&args[0]));
    let mut map_file: Option<PathBuf> = None;
    let mut count = 1000;
    let mut count_set = false;
    let mut frames = None;
    let mut tps = None;
    let mut record = None;
    let mut scene_file = None;
    let mut asset_dir = None;
    let mut pack_dir = None;
    let mut config_paths = ConfigPaths::default();
    let mut right_click_orders = false;
    let mut subframe_interpolation = false;
    let mut audio_muted = false;
    let mut i = if is_spawn || bare_scenario {
        1
    } else if legacy {
        3
    } else {
        0
    };
    while i < args.len() {
        let flag = args[i].as_str();
        let path = match flag {
            "--hotkeys" => Some(&mut config_paths.hotkeys),
            "--visuals" => Some(&mut config_paths.visuals),
            "--sidebar" => Some(&mut config_paths.sidebar),
            "--ui-layout" => Some(&mut config_paths.ui_layout),
            "--csf" => Some(&mut config_paths.csf),
            "--strings" => Some(&mut config_paths.strings),
            "--audio" => Some(&mut config_paths.audio),
            "--ai" if !is_spawn => Some(&mut config_paths.ai),
            _ => None,
        };
        if let Some(path) = path {
            i += 1;
            if path.is_some() {
                return Err(format!("{flag} may only be specified once").into());
            }
            *path = Some(PathBuf::from(
                args.get(i)
                    .ok_or_else(|| format!("{flag} requires a path"))?,
            ));
        } else if is_spawn && args[i] == "--pack" {
            i += 1;
            if pack_dir.is_some() {
                return Err("--pack may only be specified once".into());
            }
            pack_dir = Some(PathBuf::from(
                args.get(i)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or("--pack requires a directory")?,
            ));
        } else if args[i] == "--assets" {
            i += 1;
            if asset_dir.is_some() {
                return Err("--assets may only be specified once".into());
            }
            asset_dir = Some(PathBuf::from(
                args.get(i)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or("--assets requires a directory")?,
            ));
        } else if !is_spawn && (args[i] == "--scenario" || args[i] == "--map") {
            let target = if args[i] == "--scenario" {
                &mut scenario_name
            } else {
                &mut map_file
            };
            let flag = args[i].clone();
            i += 1;
            if target.is_some() {
                return Err(format!("{flag} may only be specified once").into());
            }
            *target = Some(PathBuf::from(
                args.get(i)
                    .ok_or_else(|| format!("{flag} requires a path"))?,
            ));
        } else if args[i] == "--right-click-orders" {
            right_click_orders = true;
        } else if args[i] == "--subframe-interpolation" {
            subframe_interpolation = true;
        } else if args[i] == "--mute" {
            audio_muted = true;
        } else if args[i] == "--tps" {
            i += 1;
            if tps.is_some() {
                return Err("--tps may only be specified once".into());
            }
            let rate = args
                .get(i)
                .ok_or("--tps requires a value")?
                .parse::<u32>()?;
            if timing::tick_interval(rate).is_none() {
                return Err("--tps must be 10, 12, 15, 20, 30, or 60".into());
            }
            tps = Some(rate);
        } else if is_spawn {
            return Err(
                "-SPAWN accepts --pack DIR, --visuals INI, --sidebar INI, --ui-layout INI, --hotkeys INI, --csf PATH, --strings INI, --audio INI, --mute, --tps, --right-click-orders and --subframe-interpolation".into(),
            );
        } else if args[i] == "--presets" {
            i += 1;
            config_paths.presets.push(PathBuf::from(
                args.get(i).ok_or("--presets requires a path")?,
            ));
        } else if args[i] == "--rules" {
            i += 1;
            if config_paths.rules.is_some() {
                return Err("--rules may only be specified once".into());
            }
            config_paths.rules = Some(PathBuf::from(args.get(i).ok_or("--rules requires a path")?));
        } else if args[i] == "--scene" {
            i += 1;
            if scene_file.is_some() {
                return Err("--scene may only be specified once".into());
            }
            scene_file = Some(PathBuf::from(args.get(i).ok_or("--scene requires a path")?));
        } else if args[i] == "--frames" {
            i += 1;
            frames = Some(
                args.get(i)
                    .ok_or("--frames requires a value")?
                    .parse::<u64>()?,
            );
        } else if args[i] == "--record" {
            i += 1;
            if record.is_some() {
                return Err("--record may only be specified once".into());
            }
            record = Some(PathBuf::from(
                args.get(i).ok_or("--record requires a path")?,
            ));
        } else {
            count = args[i].parse()?;
            count_set = true;
        }
        i += 1;
    }
    if (legacy || is_spawn) && (scenario_name.is_some() || map_file.is_some()) {
        return Err("--scenario and --map cannot be combined with legacy or -SPAWN launch".into());
    }
    if (legacy || is_spawn) && asset_dir.is_some() {
        return Err("--assets is supported only with scenario launches".into());
    }
    if !legacy && !is_spawn {
        let name = scenario_name.as_deref().unwrap_or(Path::new("yr-sandbox"));
        let defaults = support::scenario::ScenarioPaths::resolve(name)?;
        map_file = map_file.or(defaults.map);
        scene_file = scene_file.or(defaults.scene);
        config_paths.rules = config_paths.rules.or(defaults.rules);
        config_paths.sidebar = config_paths.sidebar.or(defaults.sidebar);
        config_paths.visuals = config_paths.visuals.or(defaults.visuals);
        config_paths.audio = config_paths.audio.or(defaults.audio);
        config_paths.strings = config_paths.strings.or(defaults.strings);
        config_paths.ai = config_paths.ai.or(defaults.ai);
        config_paths.ui_layout = config_paths.ui_layout.or(defaults.ui_layout);
        config_paths.hotkeys = config_paths.hotkeys.or(defaults.hotkeys);
        asset_dir = asset_dir.or_else(|| std::env::var_os("VERA_ASSET_ROOT").map(PathBuf::from));
        if asset_dir.as_ref().is_none_or(|path| !path.is_dir()) {
            return Err("retail assets required: set VERA_ASSET_ROOT or pass --assets DIR".into());
        }
    }
    if scene_file.is_some() && count_set {
        return Err("--scene cannot be combined with an entity count".into());
    }
    if !config_paths.presets.is_empty() && config_paths.rules.is_none() {
        return Err("--presets requires a rules INI".into());
    }
    let pack_dir = if is_spawn {
        support::cncnet::discover_pack(pack_dir.as_deref())?
    } else {
        None
    };
    if let Some(pack) = &pack_dir {
        apply_pack_defaults(&mut config_paths, pack);
    }
    let mut files = config_paths.read()?;
    let hotkeys = files.hotkeys()?.with_user();
    let scene = scene_file.as_deref().map(SceneFile::read).transpose()?;
    if record.is_some() {
        let limit = frames.get_or_insert(1000);
        if *limit == 0 || *limit > MAX_RECORDING_FRAMES as u64 {
            return Err(format!("recording frame count must be 1..={MAX_RECORDING_FRAMES}").into());
        }
    }
    let mut spawn_audio = None;
    let mut spawn_colors = None;
    let mut spawn_inputs = None;
    let (mut session, window_size, art) = if is_spawn {
        let (config, launch, map) = support::cncnet::read_spawn_inputs(Path::new("."))?;
        let (config, session, art) = support::cncnet::load_session_with_art_from_inputs(
            Path::new("."),
            config,
            &map,
            pack_dir.as_deref(),
        )?;
        spawn_inputs = Some((launch, map));
        support::cncnet::report(&config, &session);
        tps = Some(tps.unwrap_or_else(|| spawn_rate(config.speed)));
        spawn_audio = Some(config.audio);
        spawn_colors = Some(
            config
                .players
                .iter()
                .map(|player| player.color)
                .collect::<Vec<_>>(),
        );
        (session, config.video, Some(art))
    } else if !legacy {
        let scene = scene.as_ref().ok_or("scenario requires scene.ini")?;
        let (map, art) = support::scenario::load_scenario_map_with_art_for_rules(
            map_file.as_deref().ok_or("scenario requires a map")?,
            asset_dir.as_deref().expect("assets validated"),
            scene,
            files.rules.as_ref(),
        )?;
        let session = if scene.retail().is_some() {
            ScenarioSession::from_retail_scene(map, files.rules.as_ref(), scene)?
        } else {
            ScenarioSession::from_map_with_scene(map.map, files.rules.as_ref(), scene)?
        };
        (session, [1280, 800], Some(art))
    } else {
        let (map, art) = support::scenario::load_retail_map_with_art_for_rules(
            Path::new(&args[0]),
            &args[1],
            &args[2],
            scene.as_ref(),
            files.rules.as_ref(),
        )?;
        (
            if let Some(scene) = &scene {
                if scene.retail().is_some() {
                    ScenarioSession::from_retail_scene(map, files.rules.as_ref(), scene)?
                } else {
                    ScenarioSession::from_map_with_scene(map.map, files.rules.as_ref(), scene)?
                }
            } else {
                ScenarioSession::from_map_with_layer(map.map, count, files.rules.as_ref())?
            },
            [1280, 800],
            Some(art),
        )
    };
    if let Some(art) = &art
        && config_paths.csf.is_none()
    {
        config_paths.apply_asset_csf(&mut files, &art.cameo_source()?)?;
    }
    let mut sidebar = files.sidebar(session.host.rules(), session.host.symbols(), None)?;
    let canvas_config = files.canvas(session.host.symbols())?;
    let panel_ids = sidebar.as_ref().map(|sidebar| sidebar.panel_info());
    canvas_config.validate_context(session.host.rules(), panel_ids.as_deref())?;
    let canvas_assets = if crate::ui_canvas::assets::CanvasAssets::needs_assets(&canvas_config) {
        if let Some(art) = &art {
            if let Ok(source) = art.cameo_source() {
                hud::assets::preload(
                    &canvas_config,
                    config_paths.ui_layout.as_deref(),
                    Some(&source),
                )
            } else {
                hud::assets::preload(
                    &canvas_config,
                    config_paths.ui_layout.as_deref(),
                    Some(art.source()),
                )
            }
        } else {
            hud::assets::preload(&canvas_config, config_paths.ui_layout.as_deref(), None)
        }
    } else {
        crate::ui_canvas::assets::CanvasAssets::default()
    };
    let canvas = hud::CanvasState::prepared(
        canvas_config,
        canvas_assets,
        &session.host,
        &std::collections::BTreeSet::new(),
        window_size,
        sidebar.as_ref(),
    )?;
    let ai = files.ai(&session.host, session.host.symbols())?;
    session.host.configure_ai(ai)?;
    if record.is_some() {
        session.host.start_recording()?;
    } else {
        session.host.start_persistent_recording()?;
    }
    session.host.enable_presentation();
    let frame = session.host.snapshot_for(LOCAL_HOUSE, None);
    let previous_frame = frame.clone();
    let tps = tps.unwrap_or(15);
    let tick_period = timing::tick_interval(tps).expect("validated rate");
    if let (Some(sidebar), Some(art)) = (&mut sidebar, &art)
        && sidebar.has_cameos()
    {
        if let Ok(source) = art.cameo_source() {
            sidebar.load_cameos(&source);
        } else {
            sidebar.load_cameos(art.source());
        }
    }
    crate::sidebar::bitmap::install_font(art.as_ref().map(|a| a.source()));
    let mut minimap = Some({
        let mut minimap = minimap::Minimap::new(session.host.terrain());
        minimap.set_rules(session.host.rules());
        if let Some(art) = &art {
            minimap.set_terrain_art(session.host.terrain(), &art.terrain, &art.radar);
        }
        minimap
    });
    let audio = files
        .audio(session.host.rules(), session.host.symbols())?
        .map(crate::presentation::audio::AudioScheduler::new);
    let mut audio_feedback = audio::AudioFeedback::default();
    if let Some(audio) = &audio {
        audio_feedback.prime_initial(audio.config(), &frame, &session.host);
    }
    let mut audio_player = audio.as_ref().map(|schedule| {
        audio::player(
            config_paths.audio.as_deref(),
            art.as_ref().map(|art| art.source()),
            schedule.config(),
        )
    });
    let levels = spawn_audio.unwrap_or([1.0; 3]).map(percent);
    if let Some(player) = &mut audio_player {
        use crate::presentation::audio::AudioChannel;
        for (channel, level) in [AudioChannel::Effect, AudioChannel::Eva, AudioChannel::Music]
            .into_iter()
            .zip(levels)
        {
            player.set_volume(channel, if audio_muted { 0 } else { level });
        }
        if let Some(audio) = &audio {
            player.start_music(audio.config());
        }
    }
    let mut overlay = overlay::Overlay::new(overlay::ClockPolicy::Local, audio_muted);
    overlay.fx = levels[0];
    overlay.eva = levels[1];
    overlay.music = levels[2];
    let bounds = session.host.map().playable_bounds();
    let mut visuals = match (
        files.visual_config_for_theater(
            session.host.rules(),
            session.host.symbols(),
            art.as_ref().map(|art| art.theater.as_str()),
            sidebar.as_ref(),
        )?,
        &art,
    ) {
        (Some(mut config), Some(art)) => {
            if let Some(colors) = &spawn_colors {
                config.apply_house_color_indices(colors);
            }
            if let Some(plan) = session.retail_plan() {
                config.validate_damage_stages(&plan.damage_stages(session.host.symbols())?)?;
            }
            SceneVisuals::load(config, art.source(), bounds)?
        }
        (Some(_), None) => return Err("visual assets unavailable".into()),
        (None, _) => SceneVisuals::new(bounds),
    };
    if let Some(art) = &art {
        visuals.set_map_overlays(art.map_overlays.clone());
    }
    let visual_alpha = visuals
        .config()
        .map_or_else(Vec::new, |config| config.marker_alphas());
    let meter_colors = meter_colors(visuals.config());
    if let Some(minimap) = &mut minimap {
        minimap.set_house_colors(visuals.config());
    }
    let cache_stats = CacheStats::default();
    let terrain = session.host.terrain();
    let (terrain_index, mut terrain_geometry) = if let Some(art) = &art {
        (
            TerrainIndex::with_art(terrain, &art.terrain)?,
            StaticGeometry::with_art(terrain, &art.terrain, &cache_stats)?,
        )
    } else {
        (
            TerrainIndex::new(terrain),
            StaticGeometry::new(terrain, &cache_stats),
        )
    };
    let mut lighting = visuals::SceneLighting::from_map(
        visuals.config(),
        art.as_ref().and_then(|art| art.lighting),
    );
    lighting.update(&frame, visuals.config());
    lighting.relight(&mut terrain_geometry, terrain);
    visuals.update_with_terrain(
        &frame,
        &frame.transient_fx.cues,
        &visual_alpha,
        Some(&terrain_index),
        Some(&session.host),
    )?;
    visuals.observe_cloak(&frame, &session.host);
    let display_frame = frame.clone();
    let display_sprites = visuals.sprites.clone();
    let sources = art.as_ref().map(|art| art.shared_source());
    let terrain_shadows = if let Some(art) = &art {
        art.terrain_shadows
            .rebuild(session.host.map(), visuals.config(), art.source())?
    } else {
        Default::default()
    };
    let reload = (!is_spawn).then(|| SandboxReload {
        theater: art.as_ref().map(|art| art.theater.clone()),
        sources,
        retail_plan: session.retail_plan(),
        paths: config_paths,
        accepted: files,
        scene,
        count,
    });
    let camera_bounds = camera_bounds::PlayableView::from_map(session.host.map());
    let mut app = App {
        window_size,
        session,
        canvas,
        canvas_cast: crate::window::canvas_cast::CanvasCast::default(),
        frame,
        previous_frame,
        display_frame,
        display_sprites,
        presentation: Handoff::new(PRESENTATION_QUEUE_CAPACITY),
        audio,
        audio_player,
        audio_feedback,
        overlay,
        audio_started: 0,
        audio_dropped: 0,
        visuals,
        lighting,
        terrain_shadows,
        shake: Default::default(),
        sidebar,
        minimap,
        dragging_minimap: false,
        visual_alpha,
        meter_colors,
        terrain_index,
        terrain_geometry,
        cache_stats,
        gpu: None,
        camera: None,
        camera_bounds,
        display_camera: None,
        selected: BTreeSet::new(),
        cursor: [0.0, 0.0],
        cursor_inside: false,
        focused: true,
        world_pressed: None,
        pan: None,
        right_pressed: None,
        right_dragged: false,
        right_click_orders,
        subframe_interpolation,
        hotkeys,
        formation_key: None,
        formation_locks: Default::default(),
        controls: Default::default(),
        center_on_observer: scene_file.is_some() || is_spawn,
        debug_overlay: false,
        spawn_inputs,
        bug_report_pending: false,
        tactical_mode: None,
        shift: false,
        control: false,
        alt: false,
        target_mode: None,
        groups: ControlGroups::default(),
        last_group: None,
        patrol: None,
        orders: VecDeque::new(),
        next_tick: Instant::now() + tick_period,
        next_redraw: Instant::now(),
        last_camera_tick: Instant::now(),
        tick_period,
        tps,
        frames,
        recording: record.is_some(),
        ticks: 0,
        error: None,
        reload,
        reload_notice: None,
        inspector: None,
        order_rejected: false,
        shown_title: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error.into());
    }
    if app.audio.is_some() {
        println!(
            "audio_started={} audio_dropped={}",
            app.audio_started, app.audio_dropped
        );
    }
    if let Some(path) = record {
        let replay = app.session.host.finish_recording()?;
        if replay.frame_count() == 0 {
            return Err("no orders were recorded; no replay was saved".into());
        }
        replay.write_file(&path)?;
        let progress = app.session.progress();
        println!(
            "selected={} live={} arrived={} cycled={} state_hash={:016x} recorded_frames={} terrain_builds={} terrain_uploads={} sprite_instances={} authored_sprites={} path={}",
            app.selected.len(),
            progress.live,
            progress.arrived,
            progress.cycled,
            app.session.host.sim().state_hash(),
            replay.frame_count(),
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
            app.visuals.sprites.instances.len(),
            app.visuals.authored_sprites,
            path.display(),
        );
    } else {
        println!(
            "ticks={} terrain_builds={} terrain_uploads={} sprite_instances={} authored_sprites={}",
            app.ticks,
            app.cache_stats.builds(),
            app.cache_stats.uploads(),
            app.visuals.sprites.instances.len(),
            app.visuals.authored_sprites,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
        use crate::ui_canvas::{
            Action, PanelRef, Widget, assets::CanvasAssets, layout::CanvasLayout,
        };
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
        assert!(files.hotkeys().unwrap().edge_scroll());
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
            assert!(
                matches!(&grid.widget, Widget::SlotGrid(grid) if grid.panel == PanelRef::Active)
            );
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
}
