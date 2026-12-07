// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Convention-based headless scenario execution and recording.
use crate::app::{
    scenario::ScenarioPaths,
    scenario::map as scenario_map,
    scenario::scene::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};
use engine_net::Replay;
use std::{error::Error, ffi::OsString, io, path::PathBuf};

pub(crate) fn run(
    operation: super::super::cli::RunMode,
    args: Vec<OsString>,
) -> Result<(), Box<dyn Error>> {
    use super::super::cli::RunMode;
    let mut name = None;
    let mut assets = None;
    let mut overrides = Vec::new();
    let mut positional = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let key = arg.to_string_lossy();
        if key.starts_with('-') {
            let value = args
                .next()
                .ok_or_else(|| io::Error::other(format!("{key} requires a value")))?;
            match key.as_ref() {
                "--scenario" => {
                    if name.replace(value).is_some() {
                        return Err(io::Error::other("duplicate --scenario").into());
                    }
                }
                "--assets" => {
                    if assets.replace(PathBuf::from(value)).is_some() {
                        return Err(io::Error::other("duplicate --assets").into());
                    }
                }
                "--map" | "--scene" | "--rules" | "--visuals" | "--audio" | "--ai"
                | "--sidebar" | "--strings" | "--ui-layout" | "--csf" => {
                    if overrides.iter().any(|(old, _)| old == key.as_ref()) {
                        return Err(io::Error::other(format!("duplicate {key}")).into());
                    }
                    overrides.push((key.into_owned(), PathBuf::from(value)));
                }
                _ => return Err(io::Error::other(format!("unknown option {key}")).into()),
            }
        } else {
            positional.push(arg);
        }
    }
    let name = name.ok_or_else(|| io::Error::other("missing --scenario"))?;
    let mut paths = ScenarioPaths::resolve(std::path::Path::new(&name))?;
    for (key, path) in overrides {
        let target = match key.as_str() {
            "--map" => &mut paths.map,
            "--scene" => &mut paths.scene,
            "--rules" => &mut paths.rules,
            "--visuals" => &mut paths.visuals,
            "--audio" => &mut paths.audio,
            "--ai" => &mut paths.ai,
            "--sidebar" => &mut paths.sidebar,
            "--strings" => &mut paths.strings,
            "--ui-layout" => &mut paths.ui_layout,
            "--csf" => &mut paths.csf,
            _ => unreachable!(),
        };
        *target = Some(path);
    }
    let output = if operation != RunMode::Run {
        if positional.is_empty() {
            return Err(io::Error::other("missing recording path").into());
        }
        Some(PathBuf::from(positional.remove(0)))
    } else {
        None
    };
    let frames = if operation == RunMode::Verify {
        0
    } else if positional.is_empty() {
        1000
    } else {
        positional.remove(0).to_string_lossy().parse::<usize>()?
    };
    if !positional.is_empty() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    let scene = SceneFile::read(paths.scene.as_deref().ok_or("missing scene")?)?;
    let rules = paths
        .rules
        .as_deref()
        .map(RuleLayerFile::read)
        .transpose()?;
    let map_path = paths.map.as_deref().ok_or("missing map")?;
    if operation == RunMode::Verify {
        use crate::app::session::{RetailPlan, compile_demo_rules_with_plan};
        let replay = Replay::read_file(output.expect("verify path"))?;
        let map = scenario_map::load_scenario_map_for_replay(
            map_path,
            assets.as_deref(),
            &scene,
            rules.as_ref(),
            replay.map_fingerprint(),
        )?;
        let plan = scene
            .retail()
            .map(|_| RetailPlan::new(&map, &scene))
            .transpose()?;
        let compiled = compile_demo_rules_with_plan(rules.as_ref(), plan.as_ref())?;
        let hashes = replay
            .verify_on_map(compiled.rules, std::sync::Arc::new(map.map))
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        println!(
            "verified_frames={} final_hash={:016x}",
            hashes.len(),
            hashes.last().copied().unwrap_or(0)
        );
        return Ok(());
    }
    let (map, art) = if let Some(root) = assets.as_deref() {
        let (map, art) = scenario_map::load_scenario_map_with_art_for_rules(
            map_path,
            root,
            &scene,
            rules.as_ref(),
        )?;
        (map, Some(art))
    } else {
        (
            scenario_map::load_scenario_map_for_rules(map_path, None, &scene, rules.as_ref())?,
            None,
        )
    };
    let mut session = if scene.retail().is_some() {
        ScenarioSession::from_retail_scene(map, rules.as_ref(), &scene)?
    } else {
        ScenarioSession::from_map_with_scene(map.map, rules.as_ref(), &scene)?
    };
    if let Some(path) = paths.ai.as_deref() {
        let text = crate::ini::read(path, crate::session::ai::MAX_CONFIG_BYTES)?;
        let ai = crate::session::ai::AiPlan::compile(
            &path.to_string_lossy(),
            &text,
            session.host.rules(),
            session.host.symbols(),
            session.host.houses().len(),
        )?;
        session.host.configure_ai(Some(ai))?;
    }
    if let Some(path) = paths.visuals.as_deref() {
        let text = crate::ini::read(path, 1024 * 1024)?;
        let config = crate::visuals::VisualConfig::compile(
            &path.to_string_lossy(),
            &text,
            session.host.rules(),
            session.host.symbols(),
        )?;
        if let Some(art) = art.as_ref() {
            crate::visuals::VisualAssets::load(&config, art.source(), Default::default())?;
            art.terrain_shadows
                .rebuild(session.host.map(), Some(&config), art.source())?;
        }
    }
    if let Some(path) = paths.audio.as_deref() {
        use crate::presentation::audio::AudioConfig;
        let text = crate::ini::read(path, AudioConfig::MAX_BYTES)?;
        let config = AudioConfig::compile(&path.to_string_lossy(), &text, session.host.symbols())?;
        for counter in [config.power_counter(), config.power_demand_counter()]
            .into_iter()
            .flatten()
        {
            if session.host.rules().counters()[counter as usize].scope
                != engine_schema::Scope::House
            {
                return Err(io::Error::other("audio power counters require House scope").into());
            }
        }
    }
    validate_presentation(&paths, &session, art.as_ref())?;
    if let Some(path) = output {
        session.record_empty(frames)?.write_file(path)?;
    } else {
        for _ in 0..frames {
            session.host.step(&[])?;
        }
    }
    println!(
        "frames={frames} live={} hash={:016x}",
        session.progress().live,
        session.host.sim().state_hash()
    );
    Ok(())
}

fn validate_presentation(
    paths: &ScenarioPaths,
    session: &ScenarioSession,
    art: Option<&crate::app::retail::RetailArt>,
) -> Result<(), Box<dyn Error>> {
    use crate::sidebar::{MAX_STRING_INI_BYTES, Sidebar, SidebarConfig, StringTable};
    use engine_assets::{
        ArchiveSource,
        csf_file::{CsfFile, MAX_CSF_BYTES},
    };
    use std::{io::Read, sync::Arc};
    let csf = if let Some(path) = &paths.csf {
        let mut data = Vec::new();
        std::fs::File::open(path)?
            .take((MAX_CSF_BYTES + 1) as u64)
            .read_to_end(&mut data)?;
        Some(Arc::new(CsfFile::from_bytes(&data)?))
    } else if let Some(art) = art {
        let mut csf = None;
        let source = art.cameo_source()?;
        for name in ["ra2md.csf", "ra2.csf"] {
            if let Some(bytes) = source.read(name, MAX_CSF_BYTES)? {
                csf = Some(Arc::new(CsfFile::from_bytes(&bytes)?));
                break;
            }
        }
        csf
    } else {
        None
    };
    let strings = paths
        .strings
        .as_ref()
        .map(|path| {
            Ok::<_, io::Error>((
                path.display().to_string(),
                crate::ini::read(path, MAX_STRING_INI_BYTES)?,
            ))
        })
        .transpose()?;
    let strings = StringTable::compile(
        csf,
        strings
            .as_ref()
            .map(|(name, text)| (name.as_str(), text.as_str())),
    )?;
    let sidebar = paths
        .sidebar
        .as_ref()
        .map(|path| {
            let text = crate::ini::read(path, 1024 * 1024)?;
            Ok::<_, Box<dyn Error>>(Sidebar::new(SidebarConfig::compile_with_strings(
                &path.to_string_lossy(),
                &text,
                session.host.rules(),
                session.host.symbols(),
                &strings,
            )?))
        })
        .transpose()?;
    if let Some(path) = &paths.ui_layout {
        let text = crate::ini::read(path, 1024 * 1024)?;
        let canvas = crate::ui_canvas::CanvasConfig::compile(
            &path.to_string_lossy(),
            &text,
            session.host.symbols(),
        )?;
        let panels = sidebar.as_ref().map(|sidebar| {
            sidebar
                .panel_info()
                .into_iter()
                .map(|panel| panel.id)
                .collect::<Vec<_>>()
        });
        canvas.validate_context(session.host.rules(), panels.as_deref())?;
    }
    Ok(())
}
