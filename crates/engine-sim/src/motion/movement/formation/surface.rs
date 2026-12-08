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
    edges: Vec<(usize, bool)>,
    assigned: Vec<usize>,
}

struct FormationActors<'a> {
    entities: &'a [SlotHandle],
    accesses: &'a [GroundAccess],
    shared: &'a [bool],
}

struct WaitingActors {
    head: Option<usize>,
    next: Vec<Option<usize>>,
    previous: Vec<Option<usize>>,
}

impl WaitingActors {
    fn new(count: usize) -> Self {
        Self {
            head: (count != 0).then_some(0),
            next: (0..count)
                .map(|index| (index + 1 < count).then_some(index + 1))
                .collect(),
            previous: (0..count).map(|index| index.checked_sub(1)).collect(),
        }
    }

    fn remove(&mut self, actor: usize) {
        let previous = self.previous[actor];
        let next = self.next[actor];
        if let Some(previous) = previous {
            self.next[previous] = next;
        } else {
            self.head = next;
        }
        if let Some(next) = next {
            self.previous[next] = previous;
        }
        self.next[actor] = None;
        self.previous[actor] = None;
    }
}

#[derive(Default)]
struct AugmentWork {
    queue: VecDeque<usize>,
    parent: Vec<Option<(usize, usize)>>,
    seen: Vec<u32>,
    stamp: u32,
}

impl AugmentWork {
    fn begin(&mut self, count: usize, root: usize) {
        self.parent.resize(count, None);
        self.seen.resize(count, 0);
        if self.stamp == u32::MAX {
            self.seen.fill(0);
            self.stamp = 0;
        }
        self.stamp += 1;
        self.queue.clear();
        self.queue.push_back(root);
        self.seen[root] = self.stamp;
    }
}

fn cached_edge(
    candidate: &mut Candidate,
    actor: usize,
    remaining: &mut usize,
    evaluate: &mut impl FnMut(usize, CellCoord, &mut usize) -> Result<bool, ()>,
) -> Result<bool, ()> {
    match candidate
        .edges
        .binary_search_by_key(&actor, |&(index, _)| index)
    {
        Ok(index) => Ok(candidate.edges[index].1),
        Err(index) => {
            let value = evaluate(actor, candidate.cell, remaining)?;
            *remaining = remaining
                .checked_sub(candidate.edges.len() - index)
                .ok_or(())?;
            candidate.edges.insert(index, (actor, value));
            Ok(value)
        }
    }
}

fn available_after_removing(
    candidate: &Candidate,
    actor: usize,
    removed: Option<usize>,
    actors: &FormationActors<'_>,
) -> bool {
    if actors.shared[actor] {
        return true;
    }
    let mut snapshot = candidate.snapshot;
    for &other in &candidate.assigned {
        if Some(other) == removed || actors.shared[other] {
            continue;
        }
        let Some(slot) = snapshot.select(actors.accesses[other], None) else {
            return false;
        };
        if !snapshot.reserve(actors.entities[other], actors.accesses[other], slot) {
            return false;
        }
    }
    snapshot.select(actors.accesses[actor], None).is_some()
}

fn augment(
    root: usize,
    candidates: &mut [Candidate],
    assignments: &mut [Option<usize>],
    actors: &FormationActors<'_>,
    remaining: &mut usize,
    evaluate: &mut impl FnMut(usize, CellCoord, &mut usize) -> Result<bool, ()>,
    work: &mut AugmentWork,
) -> Result<bool, ()> {
    work.begin(actors.entities.len(), root);
    let mut found = None;
    while let Some(actor) = work.queue.pop_front() {
        for (index, candidate) in candidates.iter_mut().enumerate() {
            *remaining = remaining.checked_sub(1).ok_or(())?;
            if assignments[actor] == Some(index)
                || !cached_edge(candidate, actor, remaining, evaluate)?
            {
                continue;
            }
            if available_after_removing(candidate, actor, None, actors) {
                found = Some((actor, index));
                break;
            }
            for &other in &candidate.assigned {
                *remaining = remaining.checked_sub(1).ok_or(())?;
                if work.seen[other] != work.stamp
                    && available_after_removing(candidate, actor, Some(other), actors)
                {
                    work.seen[other] = work.stamp;
                    work.parent[other] = Some((actor, index));
                    work.queue.push_back(other);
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
        if let Some(old) = assignments[actor]
            && !actors.shared[actor]
        {
            let index = candidates[old]
                .assigned
                .iter()
                .position(|&value| value == actor)
                .expect("assigned actor");
            *remaining = remaining
                .checked_sub(candidates[old].assigned.len() - index - 1)
                .ok_or(())?;
            candidates[old].assigned.remove(index);
        }
        if !actors.shared[actor] {
            candidates[destination].assigned.push(actor);
        }
        assignments[actor] = Some(destination);
        if actor != root {
            let (previous, next) = work.parent[actor].expect("augment parent");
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
        self.plan_layered_formation_with_budget(
            map,
            source,
            points,
            (append, kind, destination_surface),
            FORMATION_LIMIT,
        )
    }

    pub(super) fn plan_layered_formation_with_budget(
        &mut self,
        map: &StaticMap,
        source: &[SlotHandle],
        points: &[CellCoord],
        (append, kind, destination_surface): (bool, OrderKind, Option<SurfaceId>),
        budget: usize,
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
        let mut remaining = budget;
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
                let mut actors: Vec<_> = indices.iter().map(|&index| source[index]).collect();
                let mut accesses: Vec<_> = actors
                    .iter()
                    .map(|&entity| self.ground_access(entity))
                    .collect();
                let mut shared: Vec<_> = actors
                    .iter()
                    .map(|&entity| self.nonexclusive_entity(entity))
                    .collect();
                let mut starts: Vec<_> = indices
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
                let homogeneous = blocked_target
                    && !map.has_outside_playable_cells()
                    && self.rules.pathfinding.passage_rules.is_empty()
                    && shared.iter().all(|&value| !value)
                    && accesses.iter().all(|&access| access == accesses[0])
                    && actors.iter().all(|&actor| {
                        self.entities.surfaces[actor.slot as usize]
                            == self.entities.surfaces[actors[0].slot as usize]
                            && self.effective_ground_locomotor(actor)
                                == self.effective_ground_locomotor(actors[0])
                    });
                if homogeneous {
                    let mut order: Vec<_> = (0..actors.len()).collect();
                    order.sort_unstable_by_key(|&i| {
                        let dx = i128::from(starts[i].x) - i128::from(target.x);
                        let dy = i128::from(starts[i].y) - i128::from(target.y);
                        (dx * dx + dy * dy, actors[i])
                    });
                    indices = order.iter().map(|&i| indices[i]).collect();
                    actors = order.iter().map(|&i| actors[i]).collect();
                    accesses = order.iter().map(|&i| accesses[i]).collect();
                    shared = order.iter().map(|&i| shared[i]).collect();
                    starts = order.iter().map(|&i| starts[i]).collect();
                    blocked = order.iter().map(|&i| blocked[i]).collect();
                }
                if blocked_target
                    && self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Fail
                {
                    for &index in &indices {
                        destinations[index].push(target);
                    }
                    continue;
                }
                let actor_view = FormationActors {
                    entities: &actors,
                    accesses: &accesses,
                    shared: &shared,
                };
                let mut assignments = vec![None; actors.len()];
                let mut waiting = WaitingActors::new(actors.len());
                let mut unassigned = actors.len();
                let mut candidates = Vec::<Candidate>::new();
                let mut augment_work = AugmentWork::default();
                let mut budget_failure = false;
                let mut angular_used = 0;
                let bounds = map.bounds().expect("validated map");
                // A missing surface projects only to its immediate neighbors;
                // an existing blocked surface expands until the work budget.
                let missing_target_surface =
                    map.surface_cell(target_node).is_none() || !self.surface_enabled(target_node);
                let blocked_radius = if missing_target_surface {
                    2
                } else {
                    bounds.width().saturating_add(bounds.height())
                };
                // Cache only requested actor edges; use augmenting search only
                // when a direct preferred reservation could not be made.
                let mut offered = Vec::<(CellCoord, Option<usize>)>::new();
                let mut evaluate = |index: usize, cell: CellCoord, budget: &mut usize| {
                    *budget = budget.checked_sub(1).ok_or(())?;
                    if cell == target && blocked[index] {
                        return Ok(false);
                    }
                    let actor = actors[index];
                    let node = SurfaceNode {
                        surface: SurfaceId(surface),
                        cell,
                    };
                    if map.has_outside_playable_cells() && !self.path_cell_playable(actor, node) {
                        return Ok(false);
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
                        return Ok(false);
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
                        (budget, &mut checks, &mut scratch),
                    ) {
                        Ok(value) => Ok(value),
                        Err(SearchFailure::NoPath) => Ok(false),
                        Err(_) => Err(()),
                    }
                };
                let mut visit = |cell, preferred: Option<usize>, remaining: &mut usize| {
                    let Some(next) = remaining.checked_sub(1) else {
                        budget_failure = true;
                        return (false, false);
                    };
                    *remaining = next;
                    let mut new_candidate = false;
                    let candidate_index = match offered
                        .binary_search_by_key(&cell, |&(cell, _)| cell)
                    {
                        Ok(index) => offered[index].1,
                        Err(index) => {
                            let Some(next) = remaining.checked_sub(1) else {
                                budget_failure = true;
                                return (false, false);
                            };
                            *remaining = next;
                            let node = SurfaceNode {
                                surface: SurfaceId(surface),
                                cell,
                            };
                            let radius = (i64::from(cell.x) - i64::from(target.x)).unsigned_abs()
                                + (i64::from(cell.y) - i64::from(target.y)).unsigned_abs();
                            let permitted = (!blocked_target || radius <= blocked_radius as u64)
                                && (!missing_target_surface
                                    || ((i64::from(cell.x) - i64::from(target.x)).abs() <= 1
                                        && (i64::from(cell.y) - i64::from(target.y)).abs() <= 1))
                                && self.surface_enabled(node)
                                && map.surface_cell(node).is_some();
                            let candidate_index = permitted.then(|| {
                                new_candidate = true;
                                let mut snapshot = self.movement.cell_snapshot_node(node);
                                for occupant in
                                    self.movement.occupants_node(node).into_iter().flatten()
                                {
                                    if source.binary_search(&occupant).is_ok() {
                                        snapshot.exclude(occupant);
                                    }
                                }
                                let index = candidates.len();
                                candidates.push(Candidate {
                                    cell,
                                    snapshot,
                                    edges: Vec::new(),
                                    assigned: Vec::new(),
                                });
                                index
                            });
                            let Some(next) = remaining.checked_sub(offered.len() - index) else {
                                budget_failure = true;
                                return (false, false);
                            };
                            *remaining = next;
                            offered.insert(index, (cell, candidate_index));
                            candidate_index
                        }
                    };
                    if let Some(actor) = preferred {
                        if assignments[actor].is_none()
                            && let Some(index) = candidate_index
                        {
                            let candidate = &mut candidates[index];
                            if available_after_removing(candidate, actor, None, &actor_view) {
                                match cached_edge(candidate, actor, remaining, &mut evaluate) {
                                    Ok(true) => {
                                        if !actor_view.shared[actor] {
                                            candidate.assigned.push(actor);
                                        }
                                        assignments[actor] = Some(index);
                                        waiting.remove(actor);
                                        unassigned -= 1;
                                    }
                                    Ok(false) => {}
                                    Err(()) => {
                                        budget_failure = true;
                                        return (false, false);
                                    }
                                }
                            }
                        }
                    } else if let Some(index) = candidate_index {
                        let mut direct = false;
                        let mut cursor = waiting.head;
                        while let Some(actor) = cursor {
                            cursor = waiting.next[actor];
                            let Some(next) = remaining.checked_sub(1) else {
                                budget_failure = true;
                                return (false, false);
                            };
                            *remaining = next;
                            let candidate = &mut candidates[index];
                            if available_after_removing(candidate, actor, None, &actor_view) {
                                match cached_edge(candidate, actor, remaining, &mut evaluate) {
                                    Ok(true) => {
                                        if !actor_view.shared[actor] {
                                            candidate.assigned.push(actor);
                                        }
                                        assignments[actor] = Some(index);
                                        waiting.remove(actor);
                                        unassigned -= 1;
                                        direct = true;
                                    }
                                    Ok(false) => {}
                                    Err(()) => {
                                        budget_failure = true;
                                        return (false, false);
                                    }
                                }
                            }
                        }
                        if !direct && new_candidate {
                            let mut cursor = waiting.head;
                            while let Some(actor) = cursor {
                                cursor = waiting.next[actor];
                                match augment(
                                    actor,
                                    &mut candidates,
                                    &mut assignments,
                                    &actor_view,
                                    remaining,
                                    &mut evaluate,
                                    &mut augment_work,
                                ) {
                                    Ok(true) => {
                                        waiting.remove(actor);
                                        unassigned -= 1;
                                    }
                                    Ok(false) => {}
                                    Err(()) => {
                                        budget_failure = true;
                                        return (false, false);
                                    }
                                }
                            }
                        }
                    }
                    (
                        unassigned != 0,
                        preferred.is_some_and(|actor| assignments[actor].is_some()),
                    )
                };
                let mut more = true;
                for (actor, access) in accesses.iter().enumerate() {
                    if access.slots != engine_schema::SubCellSlots::One {
                        more = visit(target, Some(actor), &mut remaining).0;
                        if !more {
                            break;
                        }
                    }
                }
                if more {
                    for (actor, &start) in starts.iter().enumerate() {
                        let dx = i64::from(start.x) - i64::from(anchor.x);
                        let dy = i64::from(start.y) - i64::from(anchor.y);
                        let gather = self.rules.pathfinding.group_formation
                            == engine_schema::GroupFormation::Gather;
                        let probe_count = if gather {
                            u32::from(self.rules.pathfinding.gather_ray_steps) + 1
                        } else {
                            2
                        };
                        let mut assigned = false;
                        for probe in 0..probe_count {
                            if gather && probe > 0 && dx == 0 && dy == 0 {
                                break;
                            }
                            let (ox, oy) = if gather {
                                gather_ray::offset(dx, dy, probe as u16)
                            } else if probe == 0 {
                                (dx, dy)
                            } else {
                                (dx.signum(), dy.signum())
                            };
                            let (Ok(x), Ok(y)) = (
                                i32::try_from(i64::from(target.x) + ox),
                                i32::try_from(i64::from(target.y) + oy),
                            ) else {
                                if gather {
                                    break;
                                }
                                continue;
                            };
                            let cell = CellCoord { x, y };
                            if bounds.index(cell).is_some() {
                                let (keep_going, done) = visit(cell, Some(actor), &mut remaining);
                                more = keep_going;
                                assigned = done;
                                if !more || done {
                                    break;
                                }
                            } else if gather {
                                break;
                            }
                        }
                        if gather && angular::worth_attempting(actors.len()) && !assigned && more {
                            for radius in 1..bounds.width().saturating_add(bounds.height()) {
                                if blocked_target && radius > blocked_radius {
                                    break;
                                }
                                let mut extra = 0;
                                let limit = angular::LIMIT
                                    .saturating_sub(angular_used)
                                    .min(remaining / 2);
                                if limit == 0 {
                                    break;
                                }
                                let ring = angular::ring(
                                    bounds,
                                    target,
                                    (dx, dy),
                                    radius,
                                    &mut extra,
                                    limit,
                                );
                                angular_used += extra;
                                remaining -= extra;
                                let Ok(candidates) = ring else {
                                    break;
                                };
                                for cell in candidates {
                                    let (keep_going, done) =
                                        visit(cell, Some(actor), &mut remaining);
                                    more = keep_going;
                                    assigned = done;
                                    if !more || done {
                                        break;
                                    }
                                }
                                if !more || assigned {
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
                    formation_candidates(bounds, target, |cell| {
                        let radius = (i64::from(cell.x) - i64::from(target.x)).unsigned_abs()
                            + (i64::from(cell.y) - i64::from(target.y)).unsigned_abs();
                        (!blocked_target || radius <= blocked_radius as u64)
                            && visit(cell, None, &mut remaining).0
                    });
                }
                if assignments.iter().any(Option::is_none) {
                    self.movement.work.candidate_checks += budget - remaining;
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
        self.movement.work.candidate_checks += budget - remaining;
        self.movement.work.path_cost_checks += checks;
        let mut orders = Vec::with_capacity(source.len());
        for (&entity, points) in source.iter().zip(destinations) {
            let armed = self
                .weapons
                .template_has_weapon(self.entities.templates[entity.slot as usize]);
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
