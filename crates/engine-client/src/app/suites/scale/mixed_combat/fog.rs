// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fog-enabled version of the existing mixed combat scale scenario.
use super::*;

/// The opposing formations use different X coordinates in alternating houses.
pub(super) fn probe(house: usize) -> CellCoord {
    if house.is_multiple_of(2) {
        offset(house, 2, 22)
    } else {
        offset(house, 24, 1)
    }
}

pub(super) fn run(
    output: &Path,
    workers: usize,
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
        false,
        Some(output),
        Some(workers),
        None,
        false,
        compilation,
    )?;
    if result.path_requests == 0
        || result.search_batches == 0
        || (workers == 1 && result.parallel_batches != 0)
        || (workers > 1 && result.parallel_batches == 0)
        || result.fog_movers_observed != layout.houses
        || result.fog_reveals_expired != layout.houses
    {
        return Err(io::Error::other(format!(
            "fog workload missing path or sight activity: requests={} batches={} parallel_batches={} peak={} sight_houses={} reveals_expired={}",
            result.path_requests, result.search_batches, result.parallel_batches,
            result.batch_peak, result.fog_movers_observed, result.fog_reveals_expired
        )).into());
    }
    write_hashes(output, &result.hashes)?;
    println!(
        "profile=fog-{workers} fog=enabled frames={} houses={} live={} map={:016x} rules={:016x} final_hash={:016x}",
        layout.frames,
        layout.houses,
        layout.houses * layout.per_house(),
        result.map_hash,
        result.rules_hash,
        result.hashes[layout.frames - 1]
    );
    println!(
        "path_workers={workers} path_requests={} search_batches={} parallel_batches={} batch_peak={} fog_mover_houses={} reveals_expired={} fog_work_limit=0 ground_moved={} air_moved={}",
        result.path_requests,
        result.search_batches,
        result.parallel_batches,
        result.batch_peak,
        result.fog_movers_observed,
        result.fog_reveals_expired,
        result.ground_moved,
        result.air_moved
    );
    report_time("step", &mut result.step_ns);
    report_time("snapshot", &mut result.snapshot_ns);
    Ok(())
}
