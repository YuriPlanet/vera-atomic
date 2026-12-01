use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use engine_net::{DemoSession, Replay};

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
    if operation == "--help" || operation == "-h" {
        println!("vera-headless run ASSET_ROOT ARCHIVE ENTRY [ENTITY_COUNT] [FRAMES]");
        println!("vera-headless record ASSET_ROOT ARCHIVE ENTRY OUTPUT [ENTITY_COUNT] [FRAMES]");
        println!("vera-headless verify ASSET_ROOT ARCHIVE ENTRY INPUT");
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
    if operation == "verify" {
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
        let replay = Replay::read_file(output.as_ref().expect("verify has an input"))?;
        let hashes = DemoSession::verify_retail(
            &root,
            &archive.to_string_lossy(),
            &entry.to_string_lossy(),
            &replay,
        )?;
        println!(
            "verified_frames={} final_hash={:016x}",
            hashes.len(),
            hashes.last().copied().unwrap_or(0)
        );
        return Ok(());
    }
    let count = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?
        .unwrap_or(1_000);
    let frames = args
        .next()
        .map(|value| value.to_string_lossy().parse::<usize>())
        .transpose()?
        .unwrap_or(1_000);
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument").into());
    }
    let mut session = DemoSession::load(
        &root,
        &archive.to_string_lossy(),
        &entry.to_string_lossy(),
        count,
    )?;
    let (rules, map) = session.scenario_fingerprints();
    let (houses, setup_commands) = session.setup_sizes();
    println!("map={map:016x} rules={rules:016x} houses={houses} setup={setup_commands}");
    if let Some(output) = output {
        let replay = session.record_scripted(frames)?;
        replay.write_file(output)?;
    } else {
        for frame in 1..=frames {
            session.step(session.scripted_order(frame))?;
        }
    }
    let progress = session.progress();
    println!(
        "frames={frames} live={} arrived={} cycled={} hash={:016x}",
        progress.live,
        progress.arrived,
        progress.cycled,
        session.state_hash()
    );
    Ok(())
}
