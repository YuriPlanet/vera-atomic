// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Surface-specific, bounded formation assignment.
use super::*;
use crate::search::{SearchFailure, SearchProfile, SearchWorkspace, SurfacePathStep};
use engine_map::{SurfaceId, SurfaceNode};
use std::collections::VecDeque;

struct Candidate {
    cell: CellCoord,
    snapshot: CellSnapshot,
    edges: Vec<bool>,
    assigned: Vec<usize>,
}

fn available_after_removing(
    candidate: &Candidate,
    actor: usize,
    removed: Option<usize>,
    entities: &[SlotHandle],
    accesses: &[GroundAccess],
    shared: &[bool],
) -> bool {
    if shared[actor] {
        return true;
    }
    let mut snapshot = candidate.snapshot;
    for &other in &candidate.assigned {
        if Some(other) == removed || shared[other] {
            continue;
        }
        let Some(slot) = snapshot.select(accesses[other], None) else {
            return false;
        };
        if !snapshot.reserve(entities[other], accesses[other], slot) {
            return false;
        }
    }
    snapshot.select(accesses[actor], None).is_some()
}

fn augment(
    root: usize,
    candidates: &mut [Candidate],
    assignments: &mut [Option<usize>],
    entities: &[SlotHandle],
    accesses: &[GroundAccess],
    shared: &[bool],
    remaining: &mut usize,
) -> Result<bool, ()> {
    let mut queue = VecDeque::from([root]);
    let mut parent = vec![None; entities.len()];
    let mut seen = vec![false; entities.len()];
    seen[root] = true;
    let mut found = None;
    while let Some(actor) = queue.pop_front() {
        for (index, candidate) in candidates.iter().enumerate() {
            *remaining = remaining.checked_sub(1).ok_or(())?;
            if !candidate.edges[actor] || assignments[actor] == Some(index) {
                continue;
            }
            if available_after_removing(candidate, actor, None, entities, accesses, shared) {
                found = Some((actor, index));
                break;
            }
            for &other in &candidate.assigned {
                *remaining = remaining.checked_sub(1).ok_or(())?;
                if !seen[other]
                    && available_after_removing(
                        candidate,
                        actor,
                        Some(other),
                        entities,
                        accesses,
                        shared,
                    )
                {
                    seen[other] = true;
                    parent[other] = Some((actor, index));
                    queue.push_back(other);
                }
            }
        }
        if found.is_some() {
            break;
        }
    }
    let Some((mut actor, mut destination)) = found else {
        return Ok(false);
    };
    loop {
        if let Some(old) = assignments[actor] {
            let index = candidates[old]
                .assigned
                .iter()
                .position(|&value| value == actor)
                .expect("assigned actor");
            candidates[old].assigned.remove(index);
        }
        candidates[destination].assigned.push(actor);
        assignments[actor] = Some(destination);
        if let Some((previous, next)) = parent[actor] {
            actor = previous;
            destination = next;
        } else {
            break;
        }
    }
    Ok(true)
}

impl Sim {
    pub(in crate::motion::movement) fn issue_layered_formation(
        &mut self,
        map: &StaticMap,
        source: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
        destination_surface: Option<SurfaceId>,
    ) -> bool {
        let Some(orders) =
            self.plan_layered_formation(map, source, points, (append, kind, destination_surface))
        else {
            return false;
        };
        self.finish_formation_orders(orders, append, None);
        true
    }

    pub(super) fn plan_layered_formation(
        &mut self,
        map: &StaticMap,
        source: &[SlotHandle],
        points: &[CellCoord],
        (append, kind, destination_surface): (bool, OrderKind, Option<SurfaceId>),
    ) -> Option<Vec<PlannedOrder>> {
        let mut surfaces: Vec<_> = destination_surface.map_or_else(
            || {
                source
                    .iter()
                    .map(|entity| self.entities.surfaces[entity.slot as usize])
                    .collect()
            },
            |surface| vec![surface.0],
        );
        surfaces.sort_unstable();
        surfaces.dedup();
        let mut destinations = vec![Vec::with_capacity(points.len()); source.len()];
        let mut remaining = FORMATION_LIMIT;
        let mut checks = 0;
        let mut search = SearchWorkspace::default();
        let mut scratch = VecDeque::<SurfacePathStep>::new();
        for (point_index, &target) in points.iter().enumerate() {
            for &surface in &surfaces {
                let mut indices: Vec<_> = source
                    .iter()
                    .enumerate()
                    .filter_map(|(index, entity)| {
                        (destination_surface.is_some()
                            || self.entities.surfaces[entity.slot as usize] == surface)
                            .then_some(index)
                    })
                    .collect();
                let origin = |index: usize| {
                    self.movement.anchors[source[index].slot as usize]
                        .as_ref()
                        .and_then(Anchor::cell)
                        .expect("validated anchor")
                };
                let (sum_x, sum_y) = indices.iter().fold((0_i128, 0_i128), |(x, y), &index| {
                    let cell = origin(index);
                    (x + i128::from(cell.x), y + i128::from(cell.y))
                });
                let count = indices.len() as i128;
                let anchor_index = *indices
                    .iter()
                    .min_by_key(|&&index| {
                        let cell = origin(index);
                        let dx = i128::from(cell.x) * count - sum_x;
                        let dy = i128::from(cell.y) * count - sum_y;
                        (dx * dx + dy * dy, cell.y, cell.x, source[index])
                    })
                    .expect("nonempty surface group");
                let anchor = origin(anchor_index);
                indices.sort_unstable_by_key(|&index| {
                    let cell = origin(index);
                    let dx = i128::from(cell.x) - i128::from(anchor.x);
                    let dy = i128::from(cell.y) - i128::from(anchor.y);
                    (dx * dx + dy * dy, cell.y, cell.x, source[index])
                });
                let actors: Vec<_> = indices.iter().map(|&index| source[index]).collect();
                let accesses: Vec<_> = actors
                    .iter()
                    .map(|&entity| self.ground_access(entity))
                    .collect();
                let shared: Vec<_> = actors
                    .iter()
                    .map(|&entity| self.nonexclusive_entity(entity))
                    .collect();
                let starts: Vec<_> = indices
                    .iter()
                    .map(|&index| {
                        destinations[index].last().copied().unwrap_or_else(|| {
                            self.movement.anchors[source[index].slot as usize]
                                .as_ref()
                                .and_then(Anchor::cell)
                                .expect("validated anchor")
                        })
                    })
                    .collect();
                let target_node = SurfaceNode {
                    surface: SurfaceId(surface),
                    cell: target,
                };
                let mut blocked = vec![false; actors.len()];
                for (index, &actor) in actors.iter().enumerate() {
                    let id = self
                        .effective_ground_locomotor(actor)
                        .ok()
                        .flatten()
                        .expect("validated actor");
                    let loco = &self.rules.locomotors[id.0 as usize];
                    let profile = SearchProfile {
                        surfaces: loco.surfaces.0,
                        corner_mode: self.rules.pathfinding.corner_mode,
                        speed_by_land: &loco.speed_by_land,
                        nav_clearance: loco.nav_clearance,
                    };
                    let context = super::super::path_cost::PathCostContext {
                        mover: actor,
                        profile: &profile,
                        nonexclusive: shared[index],
                        urgency: 0,
                        access: accesses[index],
                        excluded: source,
                    };
                    match self.path_goal_blocked_node(
                        &context,
                        target_node,
                        &mut remaining,
                        &mut checks,
                    ) {
                        Ok(value) => blocked[index] = value,
                        Err(_) => {
                            self.movement.work.path_cost_checks += checks;
                            self.movement.diagnostics.push(MovementDiagnostic {
                                frame: self.frame,
                                entity: None,
                                kind: MovementDiagnosticKind::FormationBudget,
                            });
                            return None;
                        }
                    }
                }
                let blocked_target = blocked.iter().any(|&value| value);
                if blocked_target
                    && self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Fail
                {
                    for &index in &indices {
                        destinations[index].push(target);
                    }
                    continue;
                }
                let mut assignments = vec![None; actors.len()];
                let mut candidates = Vec::<Candidate>::new();
                let mut budget_failure = false;
                let bounds = map.bounds().expect("validated map");
                let mut offered = Vec::<CellCoord>::new();
                let mut visit = |cell, preferred: Option<usize>| {
                    if offered.binary_search(&cell).is_ok() {
                        for actor in 0..actors.len() {
                            if preferred.is_some_and(|selected| selected != actor) {
                                continue;
                            }
                            if assignments[actor].is_none()
                                && augment(
                                    actor,
                                    &mut candidates,
                                    &mut assignments,
                                    &actors,
                                    &accesses,
                                    &shared,
                                    &mut remaining,
                                )
                                .is_err()
                            {
                                budget_failure = true;
                                return false;
                            }
                        }
                        return assignments.iter().any(Option::is_none);
                    }
                    let insert = offered.binary_search(&cell).unwrap_err();
                    offered.insert(insert, cell);
                    let Some(next) = remaining.checked_sub(1) else {
                        budget_failure = true;
                        return false;
                    };
                    remaining = next;
                    if blocked_target
                        && ((i64::from(cell.x) - i64::from(target.x)).abs() > 1
                            || (i64::from(cell.y) - i64::from(target.y)).abs() > 1)
                    {
                        return true;
                    }
                    let node = SurfaceNode {
                        surface: SurfaceId(surface),
                        cell,
                    };
                    if !self.surface_enabled(node) || map.surface_cell(node).is_none() {
                        return true;
                    }
                    let mut snapshot = self.movement.cell_snapshot_node(node);
                    for occupant in self.movement.occupants_node(node).into_iter().flatten() {
                        if source.binary_search(&occupant).is_ok() {
                            snapshot.exclude(occupant);
                        }
                    }
                    let mut edges = vec![false; actors.len()];
                    for (index, &actor) in actors.iter().enumerate() {
                        let Some(next) = remaining.checked_sub(1) else {
                            budget_failure = true;
                            return false;
                        };
                        remaining = next;
                        if cell == target && blocked[index] {
                            continue;
                        }
                        let id = self
                            .effective_ground_locomotor(actor)
                            .ok()
                            .flatten()
                            .expect("validated actor");
                        let loco = &self.rules.locomotors[id.0 as usize];
                        let profile = SearchProfile {
                            surfaces: loco.surfaces.0,
                            corner_mode: self.rules.pathfinding.corner_mode,
                            speed_by_land: &loco.speed_by_land,
                            nav_clearance: loco.nav_clearance,
                        };
                        if !map.surface_cell(node).is_some_and(|terrain| {
                            terrain.allows_surface(profile.surfaces)
                                && profile
                                    .speed_by_land
                                    .get(usize::from(terrain.land_type))
                                    .is_some_and(|&speed| speed > 0)
                                && (profile.nav_clearance <= 1
                                    || map.clearance(node) >= profile.nav_clearance)
                        }) {
                            continue;
                        }
                        if !shared[index] && snapshot.select(accesses[index], None).is_none() {
                            continue;
                        }
                        let start = SurfaceNode {
                            surface: if point_index == 0 {
                                SurfaceId(self.entities.surfaces[actor.slot as usize])
                            } else {
                                SurfaceId(surface)
                            },
                            cell: starts[index],
                        };
                        let heading = if point_index == 0 && !append {
                            self.movement
                                .units
                                .get(actor.slot)
                                .and_then(|unit| unit.entry_heading)
                        } else {
                            None
                        };
                        match super::super::path_search::static_surface_reachable(
                            self,
                            &mut search,
                            actor,
                            (start, node, heading),
                            &profile,
                            (&mut remaining, &mut checks, &mut scratch),
                        ) {
                            Ok(value) => edges[index] = value,
                            Err(SearchFailure::Budget) => {
                                budget_failure = true;
                                return false;
                            }
                            Err(_) => {}
                        }
                    }
                    if edges.iter().any(|&edge| edge) {
                        candidates.push(Candidate {
                            cell,
                            snapshot,
                            edges,
                            assigned: Vec::new(),
                        });
                        for actor in 0..actors.len() {
                            if preferred.is_some_and(|selected| selected != actor) {
                                continue;
                            }
                            if assignments[actor].is_none() {
                                match augment(
                                    actor,
                                    &mut candidates,
                                    &mut assignments,
                                    &actors,
                                    &accesses,
                                    &shared,
                                    &mut remaining,
                                ) {
                                    Ok(_) => {}
                                    Err(()) => {
                                        budget_failure = true;
                                        return false;
                                    }
                                }
                            }
                        }
                    }
                    assignments.iter().any(Option::is_none)
                };
                let mut more = true;
                for (actor, access) in accesses.iter().enumerate() {
                    if access.slots != engine_schema::SubCellSlots::One {
                        more = visit(target, Some(actor));
                        if !more {
                            break;
                        }
                    }
                }
                if more {
                    for (actor, &start) in starts.iter().enumerate() {
                        let dx = i64::from(start.x) - i64::from(anchor.x);
                        let dy = i64::from(start.y) - i64::from(anchor.y);
                        for (ox, oy) in [(dx, dy), (dx.signum(), dy.signum())] {
                            let (Ok(x), Ok(y)) = (
                                i32::try_from(i64::from(target.x) + ox),
                                i32::try_from(i64::from(target.y) + oy),
                            ) else {
                                continue;
                            };
                            let cell = CellCoord { x, y };
                            if bounds.index(cell).is_some() {
                                more = visit(cell, Some(actor));
                                if !more {
                                    break;
                                }
                            }
                        }
                        if !more {
                            break;
                        }
                    }
                }
                if more {
                    formation_candidates(bounds, target, |cell| visit(cell, None));
                }
                if assignments.iter().any(Option::is_none) {
                    self.movement.work.candidate_checks += FORMATION_LIMIT - remaining;
                    self.movement.work.path_cost_checks += checks;
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: None,
                        kind: if budget_failure {
                            MovementDiagnosticKind::FormationBudget
                        } else {
                            MovementDiagnosticKind::FormationFull
                        },
                    });
                    return None;
                }
                for (index, assignment) in indices.into_iter().zip(assignments) {
                    destinations[index].push(candidates[assignment.expect("assigned")].cell);
                }
            }
        }
        self.movement.work.candidate_checks += FORMATION_LIMIT - remaining;
        self.movement.work.path_cost_checks += checks;
        let mut orders = Vec::with_capacity(source.len());
        for (&entity, points) in source.iter().zip(destinations) {
            let armed = !self.rules.templates()
                [self.entities.templates[entity.slot as usize].0 as usize]
                .weapon_slots
                .is_empty();
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            orders.push(PlannedOrder {
                entity,
                points,
                kind: entity_kind,
                surface: Some(
                    destination_surface
                        .unwrap_or(SurfaceId(self.entities.surfaces[entity.slot as usize])),
                ),
            });
        }
        Some(orders)
    }
}
