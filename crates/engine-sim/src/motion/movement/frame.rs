// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame ground movement planning and commit.

use super::*;

mod goal_surface;
use crate::search::{
    ComponentResult, SEARCH_LIMIT, SearchFailure, SearchProfile, ZoneQueryError, ZoneRequest,
    ZoneWork,
};

// One maximum-sized map per frame; smaller maps can build multiple profiles.
const ZONE_BUILD_CELLS_PER_FRAME: usize = 512 * 512;

pub(super) fn claimed_destination(unit: &Unit, position: Position) -> Option<CellCoord> {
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

fn projection_blocked(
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

pub(super) fn initial_claims(sim: &Sim) -> Vec<(HouseId, CellCoord, u32)> {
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

impl Movement {
    pub(crate) fn prewarm_zones(&mut self, map: Option<&StaticMap>, rules: &engine_schema::Rules) {
        let Some(map) = map else { return };
        for template in rules.templates() {
            let Some(locomotor) = template
                .locomotor
                .and_then(|id| rules.locomotors.get(id.0 as usize))
            else {
                continue;
            };
            if locomotor.mode != Some(engine_schema::LocomotorMode::Ground) {
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: rules.pathfinding.corner_mode,
                speed_by_land: &locomotor.speed_by_land,
                nav_clearance: locomotor.nav_clearance,
            };
            if !self.zones.prewarm(map, &profile) {
                break;
            }
        }
    }
}

impl Sim {
    pub(crate) fn advance_movement<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.update_combat_movement();
        self.movement.zones.expire_structural_query(self.frame);
        let Some(map) = self.map.as_ref().map(std::sync::Arc::clone) else {
            return;
        };
        let mut previous = None;
        let mut zone_cells_left = ZONE_BUILD_CELLS_PER_FRAME;
        let mut deferred = Vec::new();
        let mut claims: Option<Vec<(HouseId, CellCoord, u32)>> = None;
        let mut jobs = std::mem::take(&mut self.movement.search_jobs);
        // Freeze the due prefix once. Follow-up orders and retries wait for
        // the next frame, even when a preceding batch commits immediately.
        let mut admitted = [None; PATHS_PER_FRAME];
        for slot in &mut admitted {
            if self
                .movement
                .requests
                .peek_first()
                .is_some_and(|request| request.0 > self.frame)
            {
                break;
            }
            let Some(request) = self.movement.requests.pop_first() else {
                break;
            };
            *slot = Some(request);
        }
        for request in admitted.into_iter().flatten() {
            self.movement.work.requests_out_of_order |= previous.is_some_and(|key| request < key);
            previous = Some(request);
            self.movement.work.requests += 1;
            let entity = request.1;
            let house = self.entities.owners[entity.slot as usize];
            let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten() else {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            };
            let access = self.ground_access(entity);
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            let requested = unit.chase_destination.unwrap_or_else(|| {
                unit.orders.front().unwrap().points[unit.orders.front().unwrap().index]
            });
            let start = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .unwrap()
                .cell()
                .unwrap();
            let home_position = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.placement)
                .and_then(|lease| subcell::slot_center(lease, access.slots))
                .unwrap_or_else(|| straight::center(start));
            let nonexclusive = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .is_some_and(|anchor| anchor.nonexclusive);
            let locomotor_index = locomotor.0 as usize;
            let locomotor = &self.rules.locomotors[locomotor_index];
            let placement = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.placement)
                .expect("validated ground anchor");
            let surface_target = unit.orders.front().and_then(|order| order.surface);
            // Preserve teleport operations that stay on the current surface.
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && surface_target.is_none_or(|surface| surface == placement.surface)
                && unit.reserved.is_none()
            {
                let node = placement.node();
                let valid_start = self.surface_enabled(node)
                    && (locomotor.nav_clearance <= 1
                        || map.clearance(node) >= locomotor.nav_clearance)
                    && map.surface_cell(node).is_some_and(|cell| {
                        cell.allows_surface(locomotor.surfaces.0)
                            && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
                    });
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                if valid_start {
                    unit.path.set_single_node(engine_map::SurfaceNode {
                        surface: placement.surface,
                        cell: requested,
                    });
                    unit.straight = false;
                } else {
                    unit.surface_paused = true;
                    self.movement.active.set(entity.slot as usize, false);
                }
                continue;
            }
            if map.has_topology() || placement.surface.0 != 0 || surface_target.is_some() {
                let start_node = placement.node();
                let target_node = engine_map::SurfaceNode {
                    surface: surface_target.unwrap_or(start_node.surface),
                    cell: requested,
                };
                if unit.reserved.is_none()
                    && self.entities.positions[entity.slot as usize] != home_position
                {
                    self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                    let unit = self.movement.units.get_mut(entity.slot).unwrap();
                    unit.request = None;
                    unit.path.set_single_node(start_node);
                    unit.straight = true;
                    continue;
                }
                let urgency = self
                    .rules
                    .pathfinding
                    .replan_urgency_steps
                    .partition_point(|step| *step <= unit.replans)
                    .saturating_sub(1)
                    .min(2);
                let entry_heading = unit.entry_heading;
                let speed_by_land = locomotor.speed_by_land;
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    corner_mode: self.rules.pathfinding.corner_mode,
                    speed_by_land: &speed_by_land,
                    nav_clearance: locomotor.nav_clearance,
                };
                let (mut projected, mut remaining) = self.surface_target_with_policy(
                    &map,
                    entity,
                    (start_node, target_node),
                    &profile,
                    nonexclusive,
                    urgency,
                    SEARCH_LIMIT,
                    &[],
                    false,
                    None,
                );
                if projected != Ok(requested) && !jobs.is_empty() {
                    self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                    (projected, remaining) = self.surface_target_with_policy(
                        &map,
                        entity,
                        (start_node, target_node),
                        &profile,
                        nonexclusive,
                        urgency,
                        remaining,
                        &[],
                        false,
                        None,
                    );
                }
                if projected == Err(SearchFailure::Budget) {
                    self.movement.units.get_mut(entity.slot).unwrap().request = Some(request);
                    deferred.push(request);
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::SearchBudget,
                    });
                    continue;
                }
                if projected == Ok(requested)
                    && let Some((job, probe)) = self.surface_direct_probe(
                        entity,
                        (start_node, target_node),
                        locomotor_index,
                        remaining,
                    )
                {
                    remaining = probe.remaining;
                    if probe.clear {
                        jobs.push(path_search::PathTask {
                            job: path_search::PathJob {
                                probe: Some(probe),
                                ..job
                            },
                            corridor: None,
                        });
                        continue;
                    }
                    self.movement.work.straight_checks += probe.trace_work;
                    self.movement.work.path_cost_checks += probe.cost_checks;
                }
                let target_node = engine_map::SurfaceNode {
                    cell: projected.unwrap_or(requested),
                    ..target_node
                };
                jobs.push(path_search::PathTask {
                    job: path_search::PathJob {
                        entity,
                        house,
                        start,
                        requested,
                        target: target_node.cell,
                        old_claim: None,
                        locomotor: locomotor_index,
                        nonexclusive,
                        urgency,
                        direct: false,
                        dynamic_unreachable: false,
                        projected,
                        remaining,
                        probe: None,
                        diagnose_static: projected.is_ok()
                            && (self.rules.pathfinding.blocked_goal
                                == engine_schema::BlockedGoal::Adjacent
                                || self.rules.pathfinding.unreachable_goal
                                    == engine_schema::UnreachableGoal::Project),
                        surface: Some((start_node, target_node, entry_heading)),
                    },
                    corridor: None,
                });
                continue;
            }
            if !crate::search::clearance_ok(&map, start, locomotor.nav_clearance)
                || !map.cell(start).is_some_and(|cell| {
                    cell.allows_surface(locomotor.surfaces.0)
                        && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
                })
            {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if unit.reserved.is_none()
                && self.entities.positions[entity.slot as usize] != home_position
            {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.path.set_single_node(engine_map::SurfaceNode {
                    surface: placement.surface,
                    cell: start,
                });
                unit.straight = true;
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: self.rules.pathfinding.corner_mode,
                speed_by_land: &locomotor.speed_by_land,
                nav_clearance: locomotor.nav_clearance,
            };
            let mut zone_work = ZoneWork::default();
            let old_claim =
                claimed_destination(unit, self.entities.positions[entity.slot as usize]);
            let urgency = self
                .rules
                .pathfinding
                .replan_urgency_steps
                .partition_point(|step| *step <= unit.replans)
                .saturating_sub(1)
                .min(2);
            let mut goal_budget = SEARCH_LIMIT;
            let mut goal_checks = 0;
            let context = path_cost::PathCostContext {
                mover: entity,
                excluded: &[],
                profile: &profile,
                nonexclusive,
                urgency,
                access,
            };
            let goal_blocked = match self.path_goal_blocked(
                &context,
                requested,
                &mut goal_budget,
                &mut goal_checks,
            ) {
                Ok(blocked) => blocked,
                Err(SearchFailure::Budget) => {
                    self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                    self.movement.units.get_mut(entity.slot).unwrap().request = Some(request);
                    deferred.push(request);
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::SearchBudget,
                    });
                    continue;
                }
                Err(SearchFailure::NoPath) => true,
            };
            self.movement.work.path_cost_checks += goal_checks;
            let adjacent_only = goal_blocked
                && self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Adjacent;
            let may_project = if goal_blocked {
                adjacent_only
            } else {
                self.rules.pathfinding.unreachable_goal == engine_schema::UnreachableGoal::Project
            };
            if !goal_blocked || may_project {
                let cold_cells = self.movement.zones.cold_build_cells(&map, &profile);
                if cold_cells > zone_cells_left {
                    self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                    let unit = self.movement.units.get_mut(entity.slot).unwrap();
                    unit.request = Some(request);
                    deferred.push(request);
                    self.movement.work.zone_build_deferred += 1;
                    continue;
                }
                zone_cells_left -= cold_cells;
            }
            let mut needs_projection = goal_blocked
                || self.movement.zones.needs_projection(
                    &map,
                    start,
                    requested,
                    &profile,
                    &mut zone_work,
                );
            if needs_projection && may_project {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
            }
            if needs_projection && may_project && claims.is_none() {
                claims = Some(initial_claims(self));
            }
            let locomotor = &self.rules.locomotors[locomotor_index];
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: self.rules.pathfinding.corner_mode,
                speed_by_land: &locomotor.speed_by_land,
                nav_clearance: locomotor.nav_clearance,
            };
            // Choose a static candidate before querying structural reachability.
            let mut projected = if needs_projection {
                Err(SearchFailure::NoPath)
            } else {
                Ok(requested)
            };
            if needs_projection && may_project {
                let mut zones = std::mem::take(&mut self.movement.zones);
                projected = zones.target_with_policy(
                    &map,
                    (start, requested),
                    &profile,
                    |cell| {
                        !nonexclusive
                            && projection_blocked(
                                self,
                                claims.as_deref().unwrap_or_default(),
                                cell,
                                entity,
                            )
                    },
                    &mut zone_work,
                    adjacent_only,
                );
                self.movement.zones = zones;
            }
            let unit = self.movement.units.get(entity.slot).unwrap();
            let direct_candidate = !needs_projection
                && unit.replans == 0
                && unit.reserved.is_none()
                && start != requested
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == home_position;
            let probe = direct_candidate.then(|| {
                path_search::probe_direct(
                    self,
                    path_search::PathJob {
                        entity,
                        house,
                        start,
                        requested,
                        target: requested,
                        old_claim,
                        locomotor: locomotor_index,
                        nonexclusive,
                        urgency,
                        direct: true,
                        dynamic_unreachable: false,
                        projected: Ok(requested),
                        remaining: goal_budget,
                        probe: None,
                        diagnose_static: false,
                        surface: None,
                    },
                )
            });
            let long_route = (i64::from(start.x) - i64::from(requested.x))
                .abs()
                .max((i64::from(start.y) - i64::from(requested.y)).abs())
                >= 24;
            let has_structural = !nonexclusive && self.movement.occupancy.has_structural();
            let mut corridor = None;
            let mut dynamic_unreachable = false;
            let mut remaining = probe.map_or(goal_budget, |probe| probe.remaining);
            if !nonexclusive
                && !probe.is_some_and(|probe| probe.clear)
                && start != requested
                && (!needs_projection || (may_project && projected.is_ok()))
                && (has_structural || long_route)
            {
                let conditional = has_structural && !locomotor.crush_tags.is_empty();
                let resume = (has_structural
                    && !conditional
                    && self.frame.saturating_sub(request.0) < u64::from(RETRY_LIMIT))
                .then_some((request.0, entity, self.frame));
                let coarse_allowance = remaining.min(SEARCH_LIMIT / 4);
                let mut coarse_remaining = coarse_allowance;
                let mut zones = std::mem::take(&mut self.movement.zones);
                let query = zones.structural_component(
                    &map,
                    ZoneRequest {
                        start,
                        requested: projected.unwrap_or(requested),
                        resume,
                    },
                    &profile,
                    |cell| has_structural && self.movement.occupancy.is_structural(cell),
                    |cell, budget| {
                        if !conditional {
                            return Ok(true);
                        }
                        self.contact_candidates_fresh(entity, cell, budget)
                            .map(|candidates| {
                                candidates.is_none_or(|candidates| {
                                    candidates.iter().any(|target| {
                                        self.has_attempted_contact(entity, cell, *target)
                                    })
                                })
                            })
                            .map_err(|_| SearchFailure::Budget)
                    },
                    &mut coarse_remaining,
                );
                let coarse_spent = coarse_allowance - coarse_remaining;
                remaining -= coarse_spent;
                self.movement.work.corridor_checks += coarse_spent;
                let mut defer_query = false;
                match query {
                    Ok(ComponentResult::Connected(area)) => {
                        if long_route {
                            corridor = Some(area);
                        }
                    }
                    Ok(ComponentResult::Disconnected(component)) => {
                        self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                        if needs_projection && may_project
                            || !goal_blocked
                                && self.rules.pathfinding.unreachable_goal
                                    == engine_schema::UnreachableGoal::Project
                        {
                            if claims.is_none() {
                                claims = Some(initial_claims(self));
                            }
                            projected = component.target_with_policy(
                                start,
                                requested,
                                |cell| {
                                    !nonexclusive
                                        && projection_blocked(
                                            self,
                                            claims.as_deref().unwrap_or_default(),
                                            cell,
                                            entity,
                                        )
                                },
                                &mut zone_work,
                                adjacent_only,
                            );
                            corridor = long_route.then(|| component.chunk_corridor());
                        } else {
                            // A dynamic seal is not a reason to walk toward
                            // it or report a projected arrival.
                            projected = Err(SearchFailure::NoPath);
                            dynamic_unreachable = !needs_projection;
                            zone_work.rejected += 1;
                        }
                        needs_projection = true;
                    }
                    Err(ZoneQueryError::Budget) if resume.is_some() => {
                        defer_query = true;
                    }
                    Err(ZoneQueryError::Budget | ZoneQueryError::Busy)
                        if needs_projection && has_structural =>
                    {
                        projected = Err(SearchFailure::Budget);
                    }
                    // Conditional blockers may change; unknown falls back to
                    // a full fine search rather than becoming a zone rejection.
                    Err(_) => {}
                }
                self.movement.zones = zones;
                if defer_query {
                    self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                    self.movement.units.get_mut(entity.slot).unwrap().request = Some(request);
                    deferred.push(request);
                    self.movement.work.corridor_deferred += 1;
                    continue;
                }
            }
            self.movement.work.zone_rejects += zone_work.rejected;
            self.movement.work.zone_build_cells += zone_work.built_cells;
            self.movement.work.projection_checks += zone_work.projection_checks;
            let target = projected.unwrap_or(requested);

            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            let can_try_direct = projected.is_ok()
                && probe.is_none()
                && unit.replans == 0
                && unit.reserved.is_none()
                && start != target
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == home_position;
            jobs.push(path_search::PathTask {
                job: path_search::PathJob {
                    entity,
                    house,
                    start,
                    requested,
                    old_claim,
                    target,
                    locomotor: locomotor_index,
                    nonexclusive,
                    urgency,
                    direct: can_try_direct,
                    dynamic_unreachable,
                    projected,
                    remaining,
                    probe,
                    diagnose_static: false,
                    surface: None,
                },
                corridor,
            });
            if needs_projection && may_project {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
            }
        }
        self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
        self.movement.search_jobs = jobs;
        for request in deferred {
            self.movement.requests.insert(request);
        }
        let discovery_work = self.plan_motion();
        let mut contact_budget = contact::CONTACT_WORK_PER_FRAME;
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact {
                targets,
                node,
                via_link,
            } = action
            {
                self.dispatch_contact_node::<TRACE>(
                    entity,
                    targets,
                    (node, via_link),
                    &mut contact_budget,
                    frame_derived,
                    frame_fused,
                );
            }
            if let MotionAction::Blocked(Some(YieldRequest {
                from,
                to,
                blocked,
                lookahead,
            })) = action
                && self.movement.active.contains(entity.slot as usize)
                && self.movement.units.get(entity.slot).is_some_and(|unit| {
                    let Some(waypoint) = unit.path.front_step() else {
                        return false;
                    };
                    if waypoint.via_link
                        || waypoint.node.surface != from.surface
                        || self.movement.anchors[entity.slot as usize]
                            .as_ref()
                            .and_then(|anchor| anchor.placement)
                            .map(|lease| lease.node())
                            != Some(from)
                    {
                        return false;
                    }
                    let mut next = None;
                    let position = self.entities.positions[entity.slot as usize];
                    straight::trace(
                        position,
                        straight::center(waypoint.node.cell),
                        &mut 1,
                        |a, b| {
                            if a == from.cell {
                                next = Some(b);
                            }
                            false
                        },
                    );
                    next == Some(to.cell)
                })
            {
                // Protect the actual crossed cells and both sides of each diagonal.
                let mut forbidden = [from.cell; 13];
                forbidden[1] = to.cell;
                let mut count = 2;
                if from.cell.x != to.cell.x && from.cell.y != to.cell.y {
                    forbidden[count] = CellCoord {
                        x: from.cell.x,
                        y: to.cell.y,
                    };
                    forbidden[count + 1] = CellCoord {
                        x: to.cell.x,
                        y: from.cell.y,
                    };
                    count += 2;
                }
                for cell in lookahead.into_iter().flatten() {
                    forbidden[count] = cell;
                    count += 1;
                }
                forbidden[..count].sort_unstable();
                self.request_directional_yield(entity, from, to, blocked, &forbidden[..count]);
            }
        }
        self.movement.deltas = deltas;
        self.movement.work.contact_discovery_checks = discovery_work;
        self.movement.work.contact_dispatch_checks =
            contact::CONTACT_WORK_PER_FRAME - contact_budget;
        self.movement.work.contact_checks = self.movement.work.contact_discovery_checks
            + self.movement.work.contact_dispatch_checks;
    }
}

#[cfg(test)]
mod zone_claim_tests;
