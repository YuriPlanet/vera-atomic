// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reporting for the mixed combat scale scenario.
use super::*;

pub(super) fn report_time(name: &str, samples: &mut [u128]) {
    if samples.is_empty() {
        return;
    }
    let sum: u128 = samples.iter().sum();
    samples.sort_unstable();
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    println!(
        "{name}_mean_ns={} {name}_p95_ns={p95}",
        sum / samples.len() as u128
    );
}

pub(in crate::app::suites::scale) fn run(
    output: &Path,
    observed: bool,
    compilation: Option<engine_schema::Compilation>,
) -> Result<(), Box<dyn Error>> {
    let layout = Layout {
        houses: MAX_PLAYERS as usize,
        fighters: 180,
        ground: 130,
        air: 100,
        reserve: 33,
        frames: FRAMES,
    };
    let mut result = battlefield_with_rules(
        layout,
        observed,
        Some(output),
        None,
        None,
        false,
        compilation,
    )?;
    write_hashes(output, &result.hashes)?;
    println!(
        "profile=mixed-combat-{} frames={} houses={} per_house={} live={} map={:016x} rules={:016x} final_hash={:016x} snapshot_observer=0",
        if observed { "on" } else { "off" },
        layout.frames,
        layout.houses,
        layout.per_house(),
        layout.houses * layout.per_house(),
        result.map_hash,
        result.rules_hash,
        result.hashes[layout.frames - 1]
    );
    println!(
        "movement_candidates={} movement_pending_peak={} ability_scheduled_peak={} production_pending_peak={} ability_work_max_lateness={}",
        result.candidates,
        result.move_pending_peak,
        result.scheduled_peak,
        result.production_pending_peak,
        result.max_lateness
    );
    println!(
        "instant_shots={} charged_shots={} damage={} ground_moved={} air_moved={} research={} casts={} products={} spent={} production_admitted_frame=1 production_completed_frame={}",
        result.instant_shots,
        result.charged_shots,
        result.damage,
        result.ground_moved,
        result.air_moved,
        result.research_completed,
        result.casts_completed,
        result.products,
        result.spent,
        result.production_frame
    );
    if observed {
        println!(
            "weapon_candidates={} weapon_budget_units={} weapon_recheck_units={} production_ready_attempts={} production_charge_due={} ability_ready_attempts={} ability_charge_due={} production_attempt_max_lateness={} production_oldest_due_lateness={:?} production_charge_max_lateness={} ability_attempt_max_lateness={} ability_oldest_due_lateness={:?}",
            result.phases.weapon_candidates,
            result.phases.weapon_budget_units,
            result.phases.weapon_recheck_units,
            result.phases.production_due,
            result.phases.production_charge_due,
            result.phases.ability_due,
            result.phases.ability_charge_due,
            result.phases.production_lateness,
            result.phases.production_oldest_due_lateness,
            result.phases.production_charge_lateness,
            result.phases.ability_lateness,
            result.phases.ability_oldest_due_lateness
        );
    }
    report_time("step", &mut result.step_ns);
    report_time("snapshot", &mut result.snapshot_ns);
    println!(
        "snapshot_entities_min={} snapshot_entities_max={}",
        result.snapshot_entities.iter().min().copied().unwrap_or(0),
        result.snapshot_entities.iter().max().copied().unwrap_or(0)
    );
    for (phase, values) in &mut result.phases.samples {
        report_time(&format!("{phase:?}"), values);
    }
    Ok(())
}
