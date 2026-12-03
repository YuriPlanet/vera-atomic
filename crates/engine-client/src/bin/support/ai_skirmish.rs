// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::support::{
    demo::{DemoSession, RuleLayerFile, compile_demo_rules},
    scene::SceneFile,
};
use engine_client::session::ai::{AiPlan, MAX_CONFIG_BYTES};
use engine_net::{MAX_RECORDING_FRAMES, Replay};
use engine_sim::{HouseId, HouseOutcome};
use std::{error::Error, ffi::OsString, io, path::Path, path::PathBuf, sync::Arc};

#[cfg(test)]
#[path = "ai_skirmish/tests.rs"]
mod tests;

const DEFAULT_FRAMES: u64 = 3_000;

fn take_path(
    args: &mut impl Iterator<Item = OsString>,
    label: &'static str,
) -> io::Result<PathBuf> {
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other(format!("missing {label}")))
}

fn open(scene: &Path, rules: &Path) -> Result<DemoSession, Box<dyn Error>> {
    let scene = SceneFile::read(scene)?;
    let layer = RuleLayerFile::read(rules)?;
    DemoSession::from_map_with_scene(scene.grid_map()?, Some(&layer), &scene)
}

fn configure(session: &mut DemoSession, ai: &Path) -> Result<(), Box<dyn Error>> {
    let host = &mut session.host;
    let text = engine_client::ini::read(ai, MAX_CONFIG_BYTES)?;
    let plan = AiPlan::compile(
        &ai.to_string_lossy(),
        &text,
        host.rules(),
        host.symbols(),
        host.houses().len(),
    )?;
    host.configure_ai(Some(plan))?;
    Ok(())
}

fn winner(session: &DemoSession) -> Option<HouseId> {
    (0..session.host.houses().len() as u32)
        .map(HouseId)
        .find(|&house| session.host.sim().house_outcome(house) == Some(HouseOutcome::Victorious))
}

pub(super) fn record(mut args: impl Iterator<Item = OsString>) -> Result<(), Box<dyn Error>> {
    let scene = take_path(&mut args, "SCENE")?;
    let rules = take_path(&mut args, "RULES")?;
    let ai = take_path(&mut args, "AI")?;
    let output = take_path(&mut args, "OUTPUT")?;
    let limit = match args.next() {
        Some(frames) => frames.to_string_lossy().parse::<u64>()?,
        None => DEFAULT_FRAMES,
    };
    if limit == 0 || limit > MAX_RECORDING_FRAMES as u64 || args.next().is_some() {
        return Err(io::Error::other("expected a positive supported frame limit").into());
    }
    let mut session = open(&scene, &rules)?;
    configure(&mut session, &ai)?;
    session.host.start_recording()?;
    let mut submitted = 0;
    let mut deferred = 0;
    let mut diagnostics = 0;
    for _ in 0..limit {
        session.host.step(&[])?;
        let work = session.host.ai_work();
        submitted += work.commands;
        deferred += work.exhausted_commanders;
        diagnostics += session.host.sim().diagnostics().len();
        if winner(&session).is_some() {
            break;
        }
    }
    let replay = session.host.finish_recording()?;
    replay.write_file(output)?;
    println!(
        "recorded_frames={} winner={:?} ai_commands={} ai_budget_deferred={} event_diagnostics={} final_hash={:016x}",
        replay.frame_count(),
        winner(&session).map(|house| house.0),
        submitted,
        deferred,
        diagnostics,
        session.host.sim().state_hash()
    );
    Ok(())
}

pub(super) fn verify(mut args: impl Iterator<Item = OsString>) -> Result<(), Box<dyn Error>> {
    let scene = take_path(&mut args, "SCENE")?;
    let rules = take_path(&mut args, "RULES")?;
    let input = take_path(&mut args, "INPUT")?;
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    let map = Arc::new(SceneFile::read(&scene)?.grid_map()?);
    let layer = RuleLayerFile::read(&rules)?;
    let compiled = compile_demo_rules(Some(&layer))?;
    let replay = Replay::read_file(input)?;
    let hashes = replay
        .verify_on_map(compiled.rules, map)
        .map_err(|error| io::Error::other(format!("replay verification: {error:?}")))?;
    println!(
        "verified_frames={} final_hash={:016x}",
        hashes.len(),
        hashes.last().copied().unwrap_or_default()
    );
    Ok(())
}
