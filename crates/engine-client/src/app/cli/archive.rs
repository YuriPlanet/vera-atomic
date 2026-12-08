// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::RunMode;
use crate::app::session::{RuleLayerFile, ScenarioSession};
use engine_net::Replay;
use std::{
    error::Error,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

pub(super) fn run(
    operation: RunMode,
    mut args: std::vec::IntoIter<OsString>,
) -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(
        args.next()
            .ok_or_else(|| io::Error::other("missing ASSET_ROOT"))?,
    );
    let archive = args
        .next()
        .ok_or_else(|| io::Error::other("missing ARCHIVE"))?;
    let entry = args
        .next()
        .ok_or_else(|| io::Error::other("missing ENTRY"))?;
    let output = if operation == RunMode::Record || operation == RunMode::Verify {
        Some(PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing recording path"))?,
        ))
    } else {
        None
    };
    let mut options = args.collect::<Vec<_>>();
    let mut presets = Vec::new();
    while let Some(index) = options.iter().position(|arg| arg == "--presets") {
        let path = options
            .get(index + 1)
            .ok_or_else(|| io::Error::other("--presets requires a path"))?
            .clone();
        presets.push(PathBuf::from(path));
        options.drain(index..index + 2);
    }
    let rules = if let Some(index) = options.iter().position(|arg| arg == "--rules") {
        let path = options
            .get(index + 1)
            .ok_or_else(|| io::Error::other("--rules requires a path"))?;
        let layer = RuleLayerFile::read_with_presets(std::path::Path::new(path), &presets)?;
        options.drain(index..index + 2);
        Some(layer)
    } else {
        None
    };
    if !presets.is_empty() && rules.is_none() {
        return Err("--presets requires a rules INI".into());
    }
    let scene_path = if let Some(index) = options.iter().position(|arg| arg == "--scene") {
        let path = options
            .get(index + 1)
            .ok_or_else(|| io::Error::other("--scene requires a path"))?
            .clone();
        options.drain(index..index + 2);
        if options.iter().any(|arg| arg == "--scene") {
            return Err(io::Error::other("--scene may only be specified once").into());
        }
        Some(path)
    } else {
        None
    };
    let mut args = options.into_iter();
    if operation == RunMode::Verify {
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let replay = Replay::read_file(output.as_ref().expect("verify has an input"))?;
        let scene = scene_path
            .as_ref()
            .map(|path| crate::app::scenario::scene::SceneFile::read(Path::new(path)))
            .transpose()?;
        let hashes = ScenarioSession::verify_retail(
            &root,
            &archive.to_string_lossy(),
            &entry.to_string_lossy(),
            &replay,
            rules.as_ref(),
            scene.as_ref(),
        )?;
        println!(
            "verified_frames={} final_hash={:016x}",
            hashes.len(),
            hashes.last().copied().unwrap_or(0)
        );
        return Ok(());
    }
    let first = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?;
    let second = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?;
    let (count, frames) = if scene_path.is_some() {
        if second.is_some() {
            return Err(
                io::Error::other("--scene accepts at most one positional frame count").into(),
            );
        }
        (1_000, first.unwrap_or(1_000))
    } else {
        (first.unwrap_or(1_000), second.unwrap_or(1_000))
    };
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    let mut session = if let Some(path) = &scene_path {
        let scene = crate::app::scenario::scene::SceneFile::read(Path::new(path))?;
        println!("scene=explicit inputs=none");
        ScenarioSession::load_scene(
            &root,
            &archive.to_string_lossy(),
            &entry.to_string_lossy(),
            rules.as_ref(),
            &scene,
        )?
    } else {
        ScenarioSession::load(
            &root,
            &archive.to_string_lossy(),
            &entry.to_string_lossy(),
            count,
            rules.as_ref(),
        )?
    };
    let (rules, map) = session.host.scenario_fingerprints();
    let houses = session.host.houses().len();
    let setup_commands = session.host.setup_commands().len();
    println!("map={map:016x} rules={rules:016x} houses={houses} setup={setup_commands}");
    if let Some(output) = output {
        let replay = if scene_path.is_some() {
            session.record_empty(frames)?
        } else {
            session.record_scripted(frames)?
        };
        replay.write_file(output)?;
    } else {
        for frame in 1..=frames {
            if scene_path.is_some() {
                session.host.step(&[])?;
            } else {
                session.step(session.scripted_order(frame))?;
            }
        }
    }
    let progress = session.progress();
    println!(
        "frames={frames} live={} arrived={} cycled={} hash={:016x}",
        progress.live,
        progress.arrived,
        progress.cycled,
        session.host.sim().state_hash()
    );
    Ok(())
}
