// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::app::{cncnet, suites::scale};
use std::{error::Error, ffi::OsString, io, path::PathBuf};

mod archive;
mod battle;
mod export;
mod suite;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunMode {
    Run,
    Record,
    Verify,
}

pub fn run() -> Result<(), Box<dyn Error>> {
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
        println!(
            "vera-headless run|record|verify --scenario NAME|DIR [RECORDING] [FRAMES] [--assets DIR] [--rules PATH] [--presets PATH]..."
        );
        println!(
            "vera-headless record|verify --suite movement-lifecycle|combat RECORDING [--workers 1|4|8]"
        );
        println!("vera-headless record --suite combat --trace OUTPUT");
        println!("vera-headless verify --bundle DIRECTORY");
        println!("vera-headless bench m2-scale PROFILE HASH_OUTPUT [--rules PATH.vrules]");
        println!("{}", battle::HELP);
        println!("vera-headless spawn inspect|check DIRECTORY [--pack DIR]");
        println!("vera-headless export preset INPUT.ini OUTPUT.vrules");
        println!(
            "vera-headless export rules --rules INPUT.ini [--presets PATH]... [--strip-all] OUTPUT.vrules"
        );
        println!("vera-headless export scale PROFILE OUTPUT.vrules");
        println!("vera-headless export skirmish PACK_DIRECTORY OUTPUT.vrules [--presets PATH]...");
        println!(
            "RuntimeRules retains external names marked @PublicBinding=yes; --strip-all removes all names"
        );
        return Ok(());
    }
    let args = args.collect::<Vec<_>>();
    match operation.to_str() {
        Some("battle") => battle::run(args),
        Some("spawn") => spawn(args.into_iter()),
        Some("bench") => bench(args.into_iter()),
        Some("export") => export::run(args),
        Some("run") => run_session(RunMode::Run, args),
        Some("record") => run_session(RunMode::Record, args),
        Some("verify") => run_session(RunMode::Verify, args),
        _ => Err(
            io::Error::other("expected run, record, verify, export, bench battle or spawn").into(),
        ),
    }
}

fn run_session(mode: RunMode, mut args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    if mode == RunMode::Verify && args.first().is_some_and(|v| v == "--bundle") {
        if args.len() != 2 {
            return Err(io::Error::other("verify --bundle requires exactly one directory").into());
        }
        let hashes = crate::app::bundle::verify(&PathBuf::from(&args[1]))?;
        println!(
            "bundle verified: {} frames, final hash {}",
            hashes.len(),
            hashes
                .last()
                .map_or_else(|| "none".to_owned(), |h| format!("{h:016x}"))
        );
        Ok(())
    } else if mode != RunMode::Run && args.first().is_some_and(|v| v == "--suite") {
        args.remove(0);
        suite::run(mode, args.into_iter())
    } else if args.iter().any(|arg| arg == "--scenario") {
        crate::app::scenario::cli::run(mode, args)
    } else {
        archive::run(mode, args.into_iter())
    }
}

fn spawn(mut args: std::vec::IntoIter<OsString>) -> Result<(), Box<dyn Error>> {
    let mode = args
        .next()
        .ok_or_else(|| io::Error::other("expected spawn inspect or check"))?;
    if mode != "inspect" && mode != "check" {
        return Err(io::Error::other("expected spawn inspect or check").into());
    }
    let root = PathBuf::from(
        args.next()
            .ok_or_else(|| io::Error::other("missing DIRECTORY"))?,
    );
    let pack = match args.next() {
        None => None,
        Some(flag) if flag == "--pack" => {
            Some(PathBuf::from(args.next().ok_or_else(|| {
                io::Error::other("missing --pack directory")
            })?))
        }
        Some(_) => return Err(io::Error::other("unexpected trailing argument").into()),
    };
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    if mode == "inspect" {
        let (config, bytes) = cncnet::read(&root)?;
        let parts = if crate::app::map_package::native(&bytes) {
            crate::app::map_package::Scene::decode(&bytes)?.parts
        } else {
            cncnet::map::extract(&bytes)?
        };
        println!(
            "spawn parsed: scenario={} houses={} waypoints={} typed_rule_bytes={}",
            config.scenario.display(),
            config.players.len(),
            parts.starts.len(),
            parts.typed_layer.len()
        );
        println!("spawn parsed: this command does not validate terrain or execute rules");
    } else {
        let pack = cncnet::discover_pack(pack.as_deref())?;
        let (config, session) = cncnet::load_session_with_pack(&root, pack.as_deref())?;
        cncnet::report(&config, &session);
    }
    Ok(())
}

fn bench(mut args: std::vec::IntoIter<OsString>) -> Result<(), Box<dyn Error>> {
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
    let rules = match args.next() {
        None => None,
        Some(flag) if flag == "--rules" => {
            let path = PathBuf::from(args.next().ok_or("--rules requires a path")?);
            if path
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("vrules"))
            {
                return Err("benchmark --rules requires RuntimeRules .vrules".into());
            }
            let layer = crate::app::session::RuleLayerFile::read(&path)?;
            Some(crate::app::session::compile_scenario_rules(Some(&layer))?)
        }
        Some(_) => return Err(io::Error::other("expected --rules or end of arguments").into()),
    };
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    scale::run_with_rules(&profile.to_string_lossy(), &output, rules)
}
