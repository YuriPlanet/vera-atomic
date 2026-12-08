// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Matched worker-count and observer profiles for the existing battlefield.
use super::*;
use engine_sim::FramePhase;

pub(in crate::app::suites::scale) fn run_matrix(
    output: &Path,
    fog: bool,
    workers: usize,
    observed: bool,
) -> Result<(), Box<dyn Error>> {
    let layout = Layout {
        houses: MAX_PLAYERS as usize,
        fighters: 180,
        ground: 130,
        air: 100,
        reserve: 33,
        frames: FRAMES,
    };
    let mut result = battlefield(
        layout,
        observed,
        Some(output),
        fog.then_some(workers),
        Some(workers),
    )?;
    if result.path_requests == 0
        || result.search_batches == 0
        || (workers == 1 && result.parallel_batches != 0)
        || (workers > 1 && result.parallel_batches == 0)
        || (fog
            && (result.fog_movers_observed != layout.houses
                || result.fog_reveals_expired != layout.houses))
    {
        return Err(io::Error::other(format!(
            "scale workload missing path or sight activity: requests={} batches={} parallel_batches={} peak={} sight_houses={} reveals_expired={}",
            result.path_requests, result.search_batches, result.parallel_batches,
            result.batch_peak, result.fog_movers_observed, result.fog_reveals_expired
        )).into());
    }
    write_hashes(output, &result.hashes)?;
    println!(
        "profile=m54-{}-{workers}-{} frames={} houses={} live={} map={:016x} rules={:016x} final_hash={:016x}",
        if fog { "fog" } else { "mixed" },
        if observed { "on" } else { "off" },
        layout.frames,
        layout.houses,
        layout.houses * layout.per_house(),
        result.map_hash,
        result.rules_hash,
        result.hashes[layout.frames - 1]
    );
    println!(
        "path_workers={workers} path_requests={} search_batches={} parallel_batches={} batch_peak={} fog_mover_houses={} reveals_expired={}",
        result.path_requests,
        result.search_batches,
        result.parallel_batches,
        result.batch_peak,
        result.fog_movers_observed,
        result.fog_reveals_expired
    );
    report_time("step", &mut result.step_ns);
    report_time("snapshot", &mut result.snapshot_ns);
    if observed {
        for (index, name) in [
            "FogSight_inclusive",
            "FogMoveSight_inclusive",
            "FogCommit_inclusive",
        ]
        .into_iter()
        .enumerate()
        {
            if result.phases.fog_samples[index].len() != layout.frames {
                return Err(io::Error::other("incomplete fog probe samples").into());
            }
            println!("{name}_calls={}", result.phases.fog_counts[index]);
            report_time(name, &mut result.phases.fog_samples[index]);
        }
        if result
            .phases
            .samples
            .iter()
            .any(|(_, samples)| samples.len() != layout.frames)
        {
            return Err(io::Error::other("incomplete detailed phase samples").into());
        }
        println!(
            "weapon_candidates={} weapon_budget_units={} production_ready_attempts={} production_charge_due={} ability_ready_attempts={} ability_charge_due={}",
            result.phases.weapon_candidates,
            result.phases.weapon_budget_units,
            result.phases.production_due,
            result.phases.production_charge_due,
            result.phases.ability_due,
            result.phases.ability_charge_due
        );
        for (name, phases) in [
            (
                "Commands_total",
                &[
                    FramePhase::Commands,
                    FramePhase::FogExpiry,
                    FramePhase::CommandDispatch,
                ][..],
            ),
            (
                "Ground_total",
                &[
                    FramePhase::Ground,
                    FramePhase::GroundPaths,
                    FramePhase::GroundMotion,
                    FramePhase::GroundMotionCommit,
                    FramePhase::GroundContacts,
                ][..],
            ),
            (
                "Weapons_total",
                &[FramePhase::Weapons, FramePhase::WeaponCommit][..],
            ),
            (
                "EcaStatus_total",
                &[FramePhase::EcaStatus, FramePhase::StatusPeriodic][..],
            ),
        ] {
            let mut total = vec![0; layout.frames];
            for phase in phases {
                let samples = &result
                    .phases
                    .samples
                    .iter()
                    .find(|(key, _)| key == phase)
                    .expect("configured detailed phase")
                    .1;
                for (sum, sample) in total.iter_mut().zip(samples) {
                    *sum += sample;
                }
            }
            report_time(name, &mut total);
        }
    }
    for (phase, values) in &mut result.phases.samples {
        report_time(&format!("{phase:?}"), values);
    }
    Ok(())
}
