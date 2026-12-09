// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame ground movement planning and commit.

use super::*;

mod budget;
mod claims;
mod goal_surface;
use crate::search::{
    ComponentResult, SEARCH_LIMIT, SearchFailure, SearchProfile, ZoneQueryError, ZoneRequest,
    ZoneWork,
};
use claims::projection_blocked;
pub(super) use claims::{claimed_destination, initial_claims};

// One maximum-sized map per frame; smaller maps can build multiple profiles.
const ZONE_BUILD_CELLS_PER_FRAME: usize = 512 * 512;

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
    pub(crate) fn advance_movement<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        observer: &mut dyn crate::FrameObserver,
        stats: &crate::FrameStats,
    ) {
        self.update_combat_movement();
        crate::frame_observer::detail::<OBSERVE>(observer, crate::FramePhase::GroundPaths, stats);
        self.movement.zones.expire_structural_query(self.frame);
        let Some(map) = self.map.as_ref().map(std::sync::Arc::clone) else {
            crate::frame_observer::detail::<OBSERVE>(
                observer,
                crate::FramePhase::GroundMotion,
                stats,
            );
            crate::frame_observer::detail::<OBSERVE>(
                observer,
                crate::FramePhase::GroundMotionCommit,
                stats,
            );
            crate::frame_observer::detail::<OBSERVE>(
                observer,
                crate::FramePhase::GroundContacts,
                stats,
            );
            return;
        };
        let mut previous = None;
        let mut zone_cells_left = ZONE_BUILD_CELLS_PER_FRAME;
        let mut deferred = Vec::new();
        let mut claims: Option<Vec<(HouseId, CellCoord, u32)>> = None;
        let mut jobs = std::mem::take(&mut self.movement.search_jobs);
        let mut threat_snapshot = None;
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
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.set_surface_paused(true);
                self.movement.active.set(entity.slot as usize, false);
                continue;
            };
            let access = self.ground_access(entity);
            let threat_enabled = self.movement_threat_avoidance(entity) != 0;
            let trail_enabled = self.rules.pathfinding.following_trail_multiplier > 1
                && self.rules.pathfinding.jam_lookahead_hops > 0;
            let placement = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.placement)
                .expect("validated ground anchor");
            let valid_start = self.ground_node_compatible(entity, placement.node());
            let passage_applies = self.rules.pathfinding.passage_rules.iter().any(|rule| {
                rule.mover_tag
                    .is_none_or(|tag| self.has_tag_slot(SlotTarget::Entity(entity), tag))
            });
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
            let surface_target = unit.orders.front().and_then(|order| order.surface);
            let recenter = unit.reserved().is_none()
                && self.entities.positions[entity.slot as usize] != home_position
                && (requested == start
                    || (unit.replans == 0
                        && locomotor.corner_arc == engine_schema::CornerArc::None));
            // Preserve teleport operations that stay on the current surface.
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && surface_target.is_none_or(|surface| surface == placement.surface)
                && unit.reserved().is_none()
            {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                if valid_start {
                    unit.path.set_single_node(engine_map::SurfaceNode {
                        surface: placement.surface,
                        cell: requested,
                    });
                    unit.set_straight(false);
                } else {
                    unit.set_surface_paused(true);
                    self.movement.active.set(entity.slot as usize, false);
                }
                continue;
            }
            if !valid_start {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.set_surface_paused(true);
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if map.has_topology()
                || map.has_outside_playable_cells()
                || passage_applies
                || placement.surface.0 != 0
                || surface_target.is_some()
            {
                let start_node = placement.node();
                let target_node = engine_map::SurfaceNode {
                    surface: surface_target.unwrap_or(start_node.surface),
                    cell: requested,
                };
                if recenter {
                    self.flush_path_jobs(
                        &mut jobs,
                        &mut claims,
                        &mut deferred,
                        &mut threat_snapshot,
                    );
                    let unit = self.movement.units.get_mut(entity.slot).unwrap();
                    unit.request = None;
                    unit.path.set_single_node(start_node);
                    unit.set_straight(true);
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
                let retry_limit = self.rules.pathfinding.replan_urgency_steps[2].max(RETRY_LIMIT);
                let wait_on_passage = (1..retry_limit).contains(&unit.replans);
                let speed_by_land = locomotor.speed_by_land;
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    corner_mode: self.rules.pathfinding.corner_mode,
                    speed_by_land: &speed_by_land,
                    nav_clearance: locomotor.nav_clearance,
                };
                let mut remaining = SEARCH_LIMIT;
                if !threat_enabled
                    && !trail_enabled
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
                            weighted_graph: None,
                        });
                        continue;
                    }
                    self.movement.work.straight_checks += probe.trace_work;
                    self.movement.work.path_cost_checks += probe.cost_checks;
                }
                // An authored gate may close across an installed route. Retry its
                // original target before projecting the mover to its current cell.
                let dynamic_goal = wait_on_passage
                    && passage_applies
                    && start_node != target_node
                    && self.passage_entry_blocked(entity, target_node, &mut remaining) == Ok(true);
                let (mut projected, mut remaining) = if dynamic_goal {
                    (Err(SearchFailure::NoPath), remaining)
                } else {
                    self.surface_target_with_policy(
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
                    )
                };
                if !dynamic_goal && projected != Ok(requested) && !jobs.is_empty() {
                    self.flush_path_jobs(
                        &mut jobs,
                        &mut claims,
                        &mut deferred,
                        &mut threat_snapshot,
                    );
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
                        dynamic_unreachable: dynamic_goal,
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
                    weighted_graph: None,
                });
                continue;
            }
            if recenter {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.path.set_single_node(engine_map::SurfaceNode {
                    surface: placement.surface,
                    cell: start,
                });
                unit.set_straight(true);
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
                    self.movement.work.path_cost_checks += goal_checks;
                    budget::enqueue_failure(self, &mut jobs, entity, locomotor_index, nonexclusive);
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
                    self.flush_path_jobs(
                        &mut jobs,
                        &mut claims,
                        &mut deferred,
                        &mut threat_snapshot,
                    );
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
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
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
                && unit.reserved().is_none()
                && start != requested
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == home_position;
            let probe = (direct_candidate && !threat_enabled && !trail_enabled).then(|| {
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
                && !passage_applies
                && !map.has_outside_playable_cells()
                && !probe.is_some_and(|probe| probe.clear)
                && start != requested
                && (!needs_projection || (may_project && projected.is_ok()))
                && (has_structural || long_route)
            {
                let resume = (has_structural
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
                    |_, _| Ok(true),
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
                        self.flush_path_jobs(
                            &mut jobs,
                            &mut claims,
                            &mut deferred,
                            &mut threat_snapshot,
                        );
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
                    self.flush_path_jobs(
                        &mut jobs,
                        &mut claims,
                        &mut deferred,
                        &mut threat_snapshot,
                    );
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
                && unit.reserved().is_none()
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
                weighted_graph: None,
            });
            if needs_projection && may_project {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
            }
        }
        self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred, &mut threat_snapshot);
        self.movement.search_jobs = jobs;
        for request in deferred {
            self.movement.requests.insert(request);
        }
        crate::frame_observer::detail::<OBSERVE>(observer, crate::FramePhase::GroundMotion, stats);
        let mut contact_budget = contact::CONTACT_WORK_PER_FRAME;
        let yield_available = super::yielding::MAX_YIELD_WORK.saturating_sub(
            self.movement.work.yield_candidate_checks + self.movement.work.yield_modifier_checks,
        );
        let mut forecast_budget = (contact_budget / 2).min(yield_available / 2);
        let before_forecast = forecast_budget;
        self.movement.work.yield_modifier_checks += before_forecast;
        self.pre_scatter_contacts(&mut forecast_budget);
        self.movement.work.yield_modifier_checks -= forecast_budget;
        contact_budget -= before_forecast - forecast_budget;
        let discovery_work = self.plan_motion();
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        crate::frame_observer::detail::<OBSERVE>(
            observer,
            crate::FramePhase::GroundMotionCommit,
            stats,
        );
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        crate::frame_observer::detail::<OBSERVE>(
            observer,
            crate::FramePhase::GroundContacts,
            stats,
        );
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact {
                targets,
                node,
                via_link,
            } = action
            {
                let yield_available = super::yielding::MAX_YIELD_WORK.saturating_sub(
                    self.movement.work.yield_candidate_checks
                        + self.movement.work.yield_modifier_checks,
                );
                let allowance = forecast_budget.min(contact_budget / 2).min(yield_available);
                let mut remaining = allowance;
                self.movement.work.yield_modifier_checks += allowance;
                let pending = self.pre_scatter_contact_pending(entity, node, &mut remaining);
                self.movement.work.yield_modifier_checks -= remaining;
                let spent = allowance - remaining;
                forecast_budget -= spent;
                contact_budget -= spent;
                if !pending {
                    self.dispatch_contact_node::<TRACE>(
                        entity,
                        targets,
                        (node, via_link),
                        &mut contact_budget,
                        frame_derived,
                        frame_fused,
                    );
                }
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
