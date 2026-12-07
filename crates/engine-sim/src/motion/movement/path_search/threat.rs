// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One immutable threat snapshot for a movement search batch.
use super::*;
use crate::threat::{ThreatError, ThreatSnapshot, ThreatSource};

pub(super) fn for_batch(sim: &Sim, jobs: &[PathTask]) -> Option<ThreatSnapshot> {
    let mut coefficients = [0_u32; PATHS_PER_FRAME];
    for (slot, task) in coefficients.iter_mut().zip(jobs) {
        if task.job.projected.is_ok() {
            *slot = sim.movement_threat_avoidance(task.job.entity);
        }
    }
    // Do not walk sources, allocate, or build a grid for the disabled path.
    if coefficients.iter().all(|coefficient| *coefficient == 0) {
        return None;
    }
    let bounds = sim.map.as_ref().and_then(|map| map.bounds())?;
    let mut alliances = [0_u32; crate::MAX_PLAYERS as usize];
    for (dest, house) in alliances.iter_mut().zip(&sim.house_setup) {
        *dest = house.alliance;
    }
    let sources = sim
        .entities
        .live
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(slot, live)| {
            if !live {
                return None;
            }
            let template = &sim.rules.templates()[sim.entities.templates[slot].0 as usize];
            if template.threat_strength == 0 {
                return None;
            }
            let cell = sim.entities.positions[slot].cell_floor();
            bounds.index(cell)?;
            Some(ThreatSource {
                house: sim.entities.owners[slot],
                cell,
                strength: template.threat_strength,
                range: template.threat_range,
            })
        });
    ThreatSnapshot::prepare(
        bounds,
        &alliances[..sim.house_setup.len()],
        &coefficients[..jobs.len()],
        sources,
    )
    .expect("validated bounded threat sources")
}

/// Cell threat uses the same units as other integer movement penalties.
pub(super) fn units(
    sim: &Sim,
    snapshot: Option<&ThreatSnapshot>,
    job: PathJob,
    cell: CellCoord,
) -> u64 {
    let coefficient = sim.movement_threat_avoidance(job.entity);
    let Some(snapshot) = snapshot.filter(|_| coefficient != 0) else {
        return 0;
    };
    match snapshot.weighted(job.house, cell, coefficient) {
        Ok(value) => value,
        Err(ThreatError::ArithmeticOverflow) => u64::MAX,
        Err(
            ThreatError::InvalidHouse
            | ThreatError::OutsideMap
            | ThreatError::HouseCount
            | ThreatError::SourceLimit,
        ) => {
            unreachable!("validated path cell and owner")
        }
    }
}

pub(super) fn cost(
    sim: &Sim,
    snapshot: Option<&ThreatSnapshot>,
    job: PathJob,
    cell: CellCoord,
) -> u64 {
    units(sim, snapshot, job, cell)
        .saturating_mul(u64::from(sim.rules.pathfinding.orthogonal_step_cost))
}

pub(super) fn add(cost: Option<(u64, u64)>, extra: u64) -> Option<(u64, u64)> {
    cost.map(|(base, penalty)| (base.saturating_add(extra), penalty))
}
