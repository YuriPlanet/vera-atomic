// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[path = "support/ai_skirmish.rs"]
mod ai_skirmish;
#[path = "support/combat.rs"]
mod combat;
#[path = "support/movement_lifecycle.rs"]
mod movement_lifecycle;
#[path = "support/scale.rs"]
mod scale;
mod support;
use engine_net::Replay;
use support::demo::{DemoSession, RuleLayerFile};

#[cfg(test)]
#[path = "support/demo_recording_tests.rs"]
mod demo_recording_tests;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vera-headless: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let operation = args.next().unwrap_or_else(|| "--help".into());
    if operation == "--version" {
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        println!(
            "VERA Atomic {} - VERA Atomic Contributors (GPL-3.0-only)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if operation == "--help" || operation == "-h" {
        println!("vera-headless inspect-spawn DIRECTORY");
        println!("vera-headless check-spawn DIRECTORY");
        println!("vera-headless grid SCENE RULES [FRAMES]");
        println!(
            "vera-headless run ASSET_ROOT ARCHIVE ENTRY [ENTITY_COUNT] [FRAMES] [--rules INI] | [FRAMES] --scene INI"
        );
        println!(
            "vera-headless record ASSET_ROOT ARCHIVE ENTRY OUTPUT [ENTITY_COUNT] [FRAMES] [--rules INI] | [FRAMES] --scene INI"
        );
        println!("vera-headless verify ASSET_ROOT ARCHIVE ENTRY INPUT [--rules INI]");
        println!("vera-headless record-synthetic movement-lifecycle OUTPUT");
        println!("vera-headless verify-synthetic movement-lifecycle INPUT");
        println!("vera-headless record-synthetic combat OUTPUT");
        println!("vera-headless verify-synthetic combat INPUT");
        println!("vera-headless trace-synthetic combat OUTPUT");
        println!(
            "vera-headless record-ai-skirmish SCENE RULES AI OUTPUT [FRAMES] [--retail ASSET_ROOT ARCHIVE ENTRY]"
        );
        println!(
            "vera-headless verify-ai-skirmish SCENE RULES INPUT [--retail ASSET_ROOT ARCHIVE ENTRY]"
        );
        println!(
            "vera-headless bench m2-scale mixed|burst|status|production|abilities|yielding|objects|mixed-combat-off|mixed-combat-on|subcell HASH_OUTPUT"
        );
        return Ok(());
    }
    if operation == "record-ai-skirmish" {
        return ai_skirmish::record(args);
    }
    if operation == "verify-ai-skirmish" {
        return ai_skirmish::verify(args);
    }
    if operation == "grid" {
        let scene = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing SCENE"))?,
        );
        let rules = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing RULES"))?,
        );
        let frames = args
            .next()
            .map(|value| value.to_string_lossy().parse::<u32>())
            .transpose()?
            .unwrap_or(100);
        if frames > 10_000 {
            return Err(io::Error::other("FRAMES must be in 0..=10000").into());
        }
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let scene = support::scene::SceneFile::read(&scene)?;
        let layer = RuleLayerFile::read(&rules)?;
        let mut session =
            DemoSession::from_map_with_scene(scene.grid_map()?, Some(&layer), &scene)?;
        let bounds = session
            .host
            .map()
            .bounds()
            .ok_or_else(|| io::Error::other("grid map is empty"))?;
        for _ in 0..frames {
            session.host.step(&[])?;
        }
        println!(
            "map_width={} map_height={} frames={} live={} hash={:016x}",
            bounds.width(),
            bounds.height(),
            frames,
            session.progress().live,
            session.host.sim().state_hash()
        );
        return Ok(());
    }
    if operation == "inspect-spawn" {
        let root = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing DIRECTORY"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let (config, bytes) = support::cncnet::read(&root)?;
        let parts = support::cncnet_map::extract(&bytes)?;
        println!(
            "spawn parsed: scenario={} houses={} waypoints={} typed_rule_bytes={}",
            config.scenario.display(),
            config.players.len(),
            parts.starts.len(),
            parts.typed_layer.len()
        );
        println!("spawn parsed: this command does not validate terrain or execute rules");
        return Ok(());
    }
    if operation == "check-spawn" {
        let root = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing DIRECTORY"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let (config, session) = support::cncnet::load_session(&root)?;
        support::cncnet::report(&config, &session);
        return Ok(());
    }
    if operation == "bench" {
        let scenario = args
            .next()
            .ok_or_else(|| io::Error::other("missing scenario"))?;
        if scenario != "m2-scale" {
            return Err(io::Error::other("unknown benchmark scenario").into());
        }
        let profile = args
            .next()
            .ok_or_else(|| io::Error::other("missing scale profile"))?;
        let output = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing hash output path"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        return scale::run(&profile.to_string_lossy(), &output);
    }
    if operation == "trace-synthetic" {
        if args.next().as_deref() != Some(std::ffi::OsStr::new("combat")) {
            return Err(io::Error::other("expected combat scenario").into());
        }
        let path = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing trace path"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        use std::io::Write;
        let (_, _, trace) = combat::record_with_trace(true)?;
        let mut output = io::BufWriter::new(
            std::fs::File::options()
                .write(true)
                .create_new(true)
                .open(path)?,
        );
        for record in trace {
            writeln!(output, "frame={} {:?}", record.frame, record.event)?;
        }
        output.flush()?;
        return Ok(());
    }
    if operation == "record-synthetic" || operation == "verify-synthetic" {
        let scenario = args
            .next()
            .ok_or_else(|| io::Error::other("missing scenario"))?;
        if scenario != "movement-lifecycle" && scenario != "combat" {
            return Err(io::Error::other("unknown synthetic scenario").into());
        }
        let path = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing recording path"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        if operation == "record-synthetic" {
            if scenario == "combat" {
                let (replay, observed) = combat::record()?;
                replay.write_file(path)?;
                println!(
                    "recorded_frames={} combat={observed:?}",
                    replay.frame_count()
                );
            } else {
                let (replay, observations) = movement_lifecycle::record()?;
                replay.write_file(path)?;
                println!(
                    "recorded_frames={} detoured={} wall_avoided={} initial_arrived={} patrolled={} entity_replaced={} production_waited={} produced={} reward_produced={} cancel_refund={} destroy_refund={} factory_link_kept={}",
                    replay.frame_count(),
                    observations.detoured,
                    observations.wall_avoided,
                    observations.initial_arrived,
                    observations.patrolled,
                    observations.replaced,
                    observations.paid_while_exit_blocked,
                    observations.produced,
                    observations.reward_produced,
                    observations.cancelled_refunded,
                    observations.removed_factory_refunded,
                    observations.factory_link_kept
                );
            }
        } else {
            let replay = Replay::read_file(path)?;
            if replay.frame_count() != 500 {
                return Err(io::Error::other("expected exactly 500 frames").into());
            }
            let hashes = if scenario == "combat" {
                combat::verify(&replay)
            } else {
                movement_lifecycle::verify(&replay)
            }
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
            let matches = if scenario == "combat" {
                combat::matches_golden(&hashes)
            } else {
                movement_lifecycle::matches_golden(&hashes)
            };
            if !matches {
                return Err(io::Error::other(
                    "recording does not match the selected golden hashes",
                )
                .into());
            }
            println!(
                "verified_frames={} final_hash={:016x}",
                hashes.len(),
                hashes.last().copied().unwrap_or(0)
            );
        }
        return Ok(());
    }
    if operation != "run" && operation != "record" && operation != "verify" {
        return Err(io::Error::other("expected run, record, verify or --help").into());
    }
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
    let output = if operation == "record" || operation == "verify" {
        Some(PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing recording path"))?,
        ))
    } else {
        None
    };
    let mut options = args.collect::<Vec<_>>();
    let rules = if let Some(index) = options.iter().position(|arg| arg == "--rules") {
        let path = options
            .get(index + 1)
            .ok_or_else(|| io::Error::other("--rules requires a path"))?;
        let layer = RuleLayerFile::read(std::path::Path::new(path))?;
        options.drain(index..index + 2);
        Some(layer)
    } else {
        None
    };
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
    if operation == "verify" {
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let replay = Replay::read_file(output.as_ref().expect("verify has an input"))?;
        let scene = scene_path
            .as_ref()
            .map(|path| support::scene::SceneFile::read(Path::new(path)))
            .transpose()?;
        let hashes = DemoSession::verify_retail(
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
        let scene = support::scene::SceneFile::read(Path::new(path))?;
        println!("scene=explicit inputs=none");
        DemoSession::load_scene(
            &root,
            &archive.to_string_lossy(),
            &entry.to_string_lossy(),
            rules.as_ref(),
            &scene,
        )?
    } else {
        DemoSession::load(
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
