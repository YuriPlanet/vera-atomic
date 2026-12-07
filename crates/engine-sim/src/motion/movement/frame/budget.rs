// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Route non-resumable target checks through ordinary bounded search retries.
use super::*;

pub(super) fn enqueue_failure(
    sim: &Sim,
    jobs: &mut Vec<path_search::PathTask>,
    entity: SlotHandle,
    locomotor: usize,
    nonexclusive: bool,
) {
    let unit = sim
        .movement
        .units
        .get(entity.slot)
        .expect("queued movement actor");
    let requested = unit.chase_destination.unwrap_or_else(|| {
        let order = unit.orders.front().expect("queued movement order");
        order.points[order.index]
    });
    let start = sim.movement.anchors[entity.slot as usize]
        .as_ref()
        .and_then(Anchor::cell)
        .expect("validated movement anchor");
    let urgency = sim
        .rules
        .pathfinding
        .replan_urgency_steps
        .partition_point(|step| *step <= unit.replans)
        .saturating_sub(1)
        .min(2);
    jobs.push(path_search::PathTask {
        job: path_search::PathJob {
            entity,
            house: sim.entities.owners[entity.slot as usize],
            start,
            requested,
            target: requested,
            old_claim: claimed_destination(unit, sim.entities.positions[entity.slot as usize]),
            locomotor,
            nonexclusive,
            urgency,
            direct: false,
            dynamic_unreachable: false,
            projected: Err(SearchFailure::Budget),
            remaining: 0,
            probe: None,
            diagnose_static: false,
            surface: None,
        },
        corridor: None,
        weighted_graph: None,
    });
}
