// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Direct movement geometry and bounded straight-line proof.
use super::*;

/// A shared straight segment preserves its current slot offset at every cell.
/// Whole-cell and nonexclusive movement retain their existing center geometry.
pub(super) fn direct_geometry(
    sim: &Sim,
    job: PathJob,
    access: GroundAccess,
) -> Option<(Position, Position, Option<SubSlot>)> {
    let dx = job.start.x.abs_diff(job.target.x);
    let dy = job.start.y.abs_diff(job.target.y);
    if sim.rules.pathfinding.path_smoothing == engine_schema::PathSmoothing::Octile
        && dx != 0
        && dy != 0
        && dx != dy
    {
        return None;
    }
    if job.nonexclusive || access.slots == engine_schema::SubCellSlots::One {
        return Some((
            straight::center(job.start),
            straight::center(job.target),
            None,
        ));
    }
    let placement = sim.movement.anchors[job.entity.slot as usize]
        .as_ref()?
        .placement?;
    if placement.cell != job.start {
        return None;
    }
    let destination = subcell::slot_center(
        CellLease {
            surface: engine_map::SurfaceId(0),
            cell: job.target,
            slot: placement.slot,
        },
        access.slots,
    )?;
    Some((
        sim.entities.positions[job.entity.slot as usize],
        destination,
        Some(placement.slot),
    ))
}

pub(super) struct DirectBudget<'a> {
    pub(super) remaining: &'a std::cell::Cell<usize>,
    pub(super) checks: &'a std::cell::Cell<usize>,
}

pub(super) fn direct_blocked(
    sim: &Sim,
    job: PathJob,
    access: GroundAccess,
    preferred: Option<SubSlot>,
    to: CellCoord,
    cell: CellCoord,
    budget: &DirectBudget<'_>,
) -> bool {
    if cell != to {
        let mut remaining = budget.remaining.get();
        let mut checks = budget.checks.get();
        let blocked = static_surface::side_passage_blocked(
            sim,
            job.entity,
            cell,
            engine_map::SurfaceId(0),
            &mut remaining,
            &mut checks,
        );
        budget.remaining.set(remaining);
        budget.checks.set(checks);
        return blocked.unwrap_or(true) || (!job.nonexclusive && sim.movement.cell_occupied(cell));
    }
    if job.nonexclusive {
        return false;
    }
    // Another occupant in a transit cell can lie on the continuous ray even
    // when the mover's own sub-slot is free. Let ordinary step arbitration
    // handle that case. A compatible final target may still be shared.
    if preferred.is_some() && cell != job.target && sim.movement.cell_occupied(cell) {
        let Some(left) = budget.remaining.get().checked_sub(1) else {
            return true;
        };
        budget.remaining.set(left);
        budget.checks.set(budget.checks.get() + 1);
        if sim
            .movement
            .occupants(cell)
            .into_iter()
            .flatten()
            .any(|occupant| occupant != job.entity)
        {
            return true;
        }
    }
    sim.movement
        .select_lease(cell, access, Some(job.entity), preferred)
        .is_none_or(|lease| preferred.is_some_and(|slot| lease.slot != slot))
}

/// Prove a zero-cost straight segment without requiring a structural graph.
pub(in crate::motion::movement) fn probe_direct(sim: &Sim, job: PathJob) -> DirectProbe {
    let map = sim.map.as_ref().expect("ground search has a map");
    let locomotor = &sim.rules.locomotors[job.locomotor];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        corner_mode: sim.rules.pathfinding.corner_mode,
        speed_by_land: &locomotor.speed_by_land,
        nav_clearance: locomotor.nav_clearance,
    };
    let context = path_cost::PathCostContext {
        mover: job.entity,
        excluded: &[],
        profile: &profile,
        nonexclusive: job.nonexclusive,
        urgency: job.urgency,
        access: sim.ground_access(job.entity),
    };
    let Some((start, target, preferred)) = direct_geometry(sim, job, context.access) else {
        return DirectProbe {
            clear: false,
            remaining: job.remaining,
            trace_work: 0,
            cost_checks: 0,
        };
    };
    let budget = std::cell::Cell::new(job.remaining);
    let checks = std::cell::Cell::new(0);
    let direct_budget = DirectBudget {
        remaining: &budget,
        checks: &checks,
    };
    let mut trace_remaining = job.remaining;
    let clear = straight::trace(start, target, &mut trace_remaining, |from, to| {
        let Some(left) = budget.get().checked_sub(1) else {
            return false;
        };
        budget.set(left);
        if !sim.path_cross_playable(
            job.entity,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: from,
            },
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: to,
            },
        ) || kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
            || !straight::open_cross_configured(
                map,
                from,
                to,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
                (locomotor.nav_clearance, profile.corner_mode),
                |cell| {
                    direct_blocked(
                        sim,
                        job,
                        context.access,
                        preferred,
                        to,
                        cell,
                        &direct_budget,
                    )
                },
            )
        {
            return false;
        }
        let mut left = budget.get();
        let mut count = checks.get();
        let cost = sim.path_cell_cost(&context, to, &mut left, &mut count);
        budget.set(left);
        checks.set(count);
        matches!(cost, Ok(Some((0, 0))))
    });
    DirectProbe {
        clear,
        remaining: budget.get(),
        trace_work: job.remaining - trace_remaining,
        cost_checks: checks.get(),
    }
}
