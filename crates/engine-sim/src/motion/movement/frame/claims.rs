// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared deterministic destination claims for movement policy.
use super::*;

pub(in crate::motion::movement) fn claimed_destination(
    unit: &Unit,
    position: Position,
) -> Option<CellCoord> {
    let requested = unit
        .chase_destination
        .or_else(|| unit.orders.front().map(|order| order.points[order.index]))?;
    let effective = unit
        .projected_goal
        .filter(|goal| goal.requested == requested)
        .map(|goal| goal.effective)
        .or_else(|| {
            (unit.chase_destination.is_none()
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move))
            .then_some(requested)
        })?;
    (position != straight::center(effective)).then_some(effective)
}

pub(super) fn projection_blocked(
    sim: &Sim,
    claims: &[(HouseId, CellCoord, u32)],
    cell: CellCoord,
    entity: SlotHandle,
) -> bool {
    let house = sim.entities.owners[entity.slot as usize];
    let mut snapshot = sim.movement.cell_snapshot(cell);
    let occupants = sim.movement.occupants(cell);
    snapshot.exclude(entity);
    let start = claims.partition_point(|&(owner, claimed, _)| (owner, claimed) < (house, cell));
    for &(_, _, slot) in claims[start..]
        .iter()
        .take_while(|&&(owner, claimed, _)| (owner, claimed) == (house, cell))
    {
        if slot == entity.slot {
            continue;
        }
        let claimant = SlotHandle {
            slot,
            generation: sim.entities.generations[slot as usize],
        };
        // A claimant already in this cell (including a reservation) has
        // already consumed its capacity in the snapshot.
        if occupants.contains(&Some(claimant)) {
            continue;
        }
        let access = sim.ground_access(claimant);
        let Some(subslot) = snapshot.select(access, None) else {
            return true;
        };
        if !snapshot.claim(access, subslot) {
            return true;
        }
    }
    snapshot.select(sim.ground_access(entity), None).is_none()
}

pub(in crate::motion::movement) fn initial_claims(sim: &Sim) -> Vec<(HouseId, CellCoord, u32)> {
    let mut current: Vec<_> = sim
        .movement
        .units
        .slots
        .iter()
        .copied()
        .zip(&sim.movement.units.values)
        .filter(|(slot, _)| {
            sim.entities
                .live
                .get(*slot as usize)
                .copied()
                .unwrap_or(false)
                && sim.movement.active.contains(*slot as usize)
                && sim.movement.anchors[*slot as usize]
                    .as_ref()
                    .is_some_and(|anchor| !anchor.nonexclusive)
        })
        .filter_map(|(slot, unit)| {
            let i = slot as usize;
            claimed_destination(unit, sim.entities.positions[i])
                .map(|cell| (sim.entities.owners[i], cell, slot))
        })
        .collect();
    current.sort_unstable();
    current
}
