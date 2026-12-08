// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Bounded, read-only exact reachability for projection and formation matching.
pub(in crate::motion::movement) fn static_surface_reachable(
    sim: &Sim,
    search: &mut SearchWorkspace,
    mover: SlotHandle,
    nodes: (engine_map::SurfaceNode, engine_map::SurfaceNode, Option<u8>),
    profile: &SearchProfile<'_>,
    (remaining, checks, path): (
        &mut usize,
        &mut usize,
        &mut VecDeque<crate::search::SurfacePathStep>,
    ),
) -> Result<bool, SearchFailure> {
    let Some(map) = sim.map.as_ref() else {
        return Ok(false);
    };
    let Some(locomotor) = sim
        .effective_ground_locomotor(mover)
        .ok()
        .flatten()
        .and_then(|id| sim.rules.locomotors.get(id.0 as usize))
    else {
        return Ok(false);
    };
    let nonexclusive = sim.nonexclusive_entity(mover);
    if nodes.0.surface == nodes.1.surface && sim.rules.pathfinding.passage_rules.is_empty() {
        let before = *remaining;
        let surface = nodes.0.surface;
        let structural = |cell| {
            if nonexclusive {
                return false;
            }
            if surface.0 == 0 {
                return sim.movement.occupancy.is_structural(cell);
            }
            sim.movement
                .occupants_node(engine_map::SurfaceNode { surface, cell })
                .into_iter()
                .flatten()
                .any(|occupant| {
                    let template = sim.entities.templates[occupant.slot as usize];
                    sim.rules.templates()[template.0 as usize].footprint.len() > 1
                        || (sim.ground_access(occupant).slots == engine_schema::SubCellSlots::One
                            && matches!(sim.effective_ground_locomotor(occupant), Ok(None)))
                })
        };
        let clear = straight::trace(
            straight::center(nodes.0.cell),
            straight::center(nodes.1.cell),
            remaining,
            |from, to| {
                let a = engine_map::SurfaceNode {
                    surface,
                    cell: from,
                };
                let b = engine_map::SurfaceNode { surface, cell: to };
                if structural(to)
                    || !sim.path_cross_playable(mover, a, b)
                    || !crate::search::can_cross_surface(map, a, b, profile, &|node| {
                        sim.surface_enabled(node)
                    })
                {
                    return false;
                }
                if from.x != to.x
                    && from.y != to.y
                    && profile.corner_mode == engine_schema::CornerMode::Strict
                {
                    !structural(CellCoord { x: from.x, y: to.y })
                        && !structural(CellCoord { x: to.x, y: from.y })
                } else {
                    true
                }
            },
        );
        *checks += before - *remaining;
        if clear {
            return Ok(true);
        }
        if *remaining == 0 {
            return Err(SearchFailure::Budget);
        }
    }
    let edge_fn = |from, to, budget: &mut usize| {
        *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
        Ok(u32::from(sim.path_cross_playable(mover, from, to)))
    };
    let edge = map
        .has_outside_playable_cells()
        .then_some(&edge_fn as crate::search::EdgeMultiplier<'_>);
    let result = search.surface.find_surface_path_with_edges(
        map,
        (
            nodes,
            locomotor.mode == Some(engine_schema::LocomotorMode::Teleport),
        ),
        (profile, &sim.rules.pathfinding),
        (
            |node| sim.surface_enabled(node),
            |node, side, budget: &mut usize| {
                *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                *checks += 1;
                if !sim.rules.pathfinding.passage_rules.is_empty() {
                    let before = *budget;
                    let blocked = sim
                        .passage_entry_blocked(mover, node, budget)
                        .map_err(|_| SearchFailure::Budget)?;
                    *checks += before - *budget;
                    if blocked {
                        return Ok(None);
                    }
                }
                if nonexclusive {
                    return Ok(Some((0, 0)));
                }
                let structural = if node.surface.0 == 0 {
                    sim.movement.occupancy.is_structural(node.cell)
                } else {
                    let mut structural = false;
                    for (index, occupant) in sim
                        .movement
                        .occupants_node(node)
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        if index > 0 {
                            *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                            *checks += 1;
                        }
                        let template = sim.entities.templates[occupant.slot as usize];
                        let footprint = sim.rules.templates()[template.0 as usize].footprint.len();
                        structural |= footprint > 1
                            || (sim.ground_access(occupant).slots
                                == engine_schema::SubCellSlots::One
                                && matches!(sim.effective_ground_locomotor(occupant), Ok(None)));
                    }
                    structural
                };
                if !structural {
                    return Ok(Some((0, 0)));
                }
                if !side
                    && !sim.rules.pathfinding.passage_rules.is_empty()
                    && prospective_structures_open(sim, mover, node, budget, checks)?
                {
                    return Ok(Some((0, 0)));
                }
                Ok(None)
            },
            edge,
        ),
        remaining,
        path,
    );
    match result {
        Ok(()) => Ok(true),
        Err(SearchFailure::NoPath) => Ok(false),
        Err(SearchFailure::Budget) => Err(SearchFailure::Budget),
    }
}

/// Static prechecks may traverse an authored prospective structural occupant
/// only when this mover can receive contact and has not already tried it.
fn prospective_structures_open(
    sim: &Sim,
    mover: SlotHandle,
    node: engine_map::SurfaceNode,
    budget: &mut usize,
    checks: &mut usize,
) -> Result<bool, SearchFailure> {
    let mut saw = false;
    for occupant in sim.movement.occupants_node(node).into_iter().flatten() {
        let template = sim.entities.templates[occupant.slot as usize];
        let structural = sim.rules.templates()[template.0 as usize].footprint.len() > 1
            || (sim.ground_access(occupant).slots == engine_schema::SubCellSlots::One
                && matches!(sim.effective_ground_locomotor(occupant), Ok(None)));
        if !structural {
            continue;
        }
        saw = true;
        let before = *budget;
        let allowed = sim
            .prospective_contact_allowed(mover, occupant, budget)
            .map_err(|_| SearchFailure::Budget)?;
        *checks += before - *budget;
        if !allowed || sim.has_attempted_contact_node(mover, node, occupant) {
            return Ok(false);
        }
    }
    Ok(saw)
}

/// Strict side cells use occupancy and authored Block, never contact.
pub(super) fn side_weight(
    sim: &Sim,
    job: PathJob,
    (cell, surface): (CellCoord, engine_map::SurfaceId),
    budget: &mut usize,
    checks: &mut usize,
) -> Result<Option<(u64, u64)>, SearchFailure> {
    *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
    *checks += 1;
    let node = engine_map::SurfaceNode { cell, surface };
    if !job.nonexclusive && sim.movement.cell_snapshot_node(node).is_occupied() {
        return Ok(None);
    }
    if side_passage_blocked(sim, job.entity, cell, surface, budget, checks)? {
        return Ok(None);
    }
    Ok(Some((0, 0)))
}

/// Passage lookups consume the same request budget as the surrounding search.
pub(super) fn side_passage_blocked(
    sim: &Sim,
    mover: SlotHandle,
    cell: CellCoord,
    surface: engine_map::SurfaceId,
    budget: &mut usize,
    checks: &mut usize,
) -> Result<bool, SearchFailure> {
    if sim.rules.pathfinding.passage_rules.is_empty() {
        return Ok(false);
    }
    let before = *budget;
    let blocked =
        sim.passage_entry_blocked(mover, engine_map::SurfaceNode { cell, surface }, budget);
    *checks += before - *budget;
    blocked.map_err(|_| SearchFailure::Budget)
}
