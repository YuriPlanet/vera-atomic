// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::RunMode;
use crate::app::suites::{combat, movement_lifecycle};
use engine_net::Replay;
use std::{
    error::Error,
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::PathBuf,
};

pub(super) fn run(
    operation: RunMode,
    mut args: std::vec::IntoIter<OsString>,
) -> Result<(), Box<dyn Error>> {
    let scenario = args
        .next()
        .ok_or_else(|| io::Error::other("missing scenario"))?;
    if scenario != "movement-lifecycle" && scenario != "combat" {
        return Err(io::Error::other("unknown synthetic scenario").into());
    }
    let path = args
        .next()
        .ok_or_else(|| io::Error::other("missing recording path"))?;
    if path == OsStr::new("--trace") {
        if operation != RunMode::Record || scenario != "combat" {
            return Err(io::Error::other("trace requires record --suite combat").into());
        }
        let path = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing trace path"))?,
        );
        if args.next().is_some() {
            return Err(io::Error::other("unexpected trailing argument").into());
        }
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
    let path = PathBuf::from(path);
    let workers = parse_workers(&mut args)?;
    if operation == RunMode::Record {
        if scenario == "combat" {
            let (replay, observed) = if workers.is_some() {
                combat::record_with_workers(workers)?
            } else {
                combat::record()?
            };
            replay.write_file(path)?;
            println!(
                "recorded_frames={} combat={observed:?}",
                replay.frame_count()
            );
        } else {
            let (replay, observations) = if workers.is_some() {
                movement_lifecycle::record_with_workers(workers)?
            } else {
                movement_lifecycle::record()?
            };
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
            if workers.is_some() {
                combat::verify_with_workers(&replay, workers)
            } else {
                combat::verify(&replay)
            }
        } else {
            if workers.is_some() {
                movement_lifecycle::verify_with_workers(&replay, workers)
            } else {
                movement_lifecycle::verify(&replay)
            }
        }
        .map_err(|e| io::Error::other(format!("{e:?}")))?;
        let matches = if scenario == "combat" {
            combat::matches_golden(&hashes)
        } else {
            movement_lifecycle::matches_golden(&hashes)
        };
        if !matches {
            return Err(
                io::Error::other("recording does not match the selected golden hashes").into(),
            );
        }
        println!(
            "verified_frames={} final_hash={:016x}",
            hashes.len(),
            hashes.last().copied().unwrap_or(0)
        );
    }
    Ok(())
}

fn parse_workers(args: &mut std::vec::IntoIter<OsString>) -> io::Result<Option<usize>> {
    let Some(option) = args.next() else {
        return Ok(None);
    };
    if option != "--workers" {
        return Err(io::Error::other("unexpected trailing argument"));
    }
    let workers = match args.next().as_deref().and_then(OsStr::to_str) {
        Some("1") => 1,
        Some("4") => 4,
        Some("8") => 8,
        _ => return Err(io::Error::other("--workers requires 1, 4, or 8")),
    };
    if args.next().is_some() {
        return Err(io::Error::other("unexpected trailing argument"));
    }
    Ok(Some(workers))
}
