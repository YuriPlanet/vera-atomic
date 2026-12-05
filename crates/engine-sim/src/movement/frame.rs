// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame ground movement planning and commit.

use super::*;
use crate::search::{SEARCH_LIMIT, SearchFailure, SearchProfile, ZoneWork, smooth_path};

// One maximum-sized map per frame; smaller maps can build multiple profiles.
const ZONE_BUILD_CELLS_PER_FRAME: usize = 512 * 512;

fn claimed_destination(unit: &Unit, position: Position) -> Option<CellCoord> {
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

fn claimed_by_other(
    claims: &[(HouseId, CellCoord, u32)],
    house: HouseId,
    cell: CellCoord,
    slot: u32,
) -> bool {
    let start = claims.partition_point(|&(owner, claimed, _)| (owner, claimed) < (house, cell));
    claims[start..]
        .iter()
        .take_while(|&&(owner, claimed, _)| (owner, claimed) == (house, cell))
        .any(|&(_, _, owner)| owner != slot)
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
                speed_by_land: &locomotor.speed_by_land,
            };
            if !self.search.zones.prewarm(map, &profile) {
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
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let mut previous = None;
        let mut zone_cells_left = ZONE_BUILD_CELLS_PER_FRAME;
        let mut deferred = [None; PATHS_PER_FRAME];
        let mut deferred_count = 0;
        let mut claims: Option<Vec<(HouseId, CellCoord, u32)>> = None;
        for _ in 0..PATHS_PER_FRAME {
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
            self.movement.work.requests_out_of_order |= previous.is_some_and(|key| request < key);
            previous = Some(request);
            self.movement.work.requests += 1;
            let entity = request.1;
            let house = self.entities.owners[entity.slot as usize];
            let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten() else {
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            };
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            unit.request = None;
            let requested = unit.chase_destination.unwrap_or_else(|| {
                unit.orders.front().unwrap().points[unit.orders.front().unwrap().index]
            });
            let start = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            let nonexclusive = self.movement.anchors[entity.slot as usize]
                .as_ref()
                .is_some_and(|anchor| anchor.nonexclusive);
            let occupancy = &self.movement.occupancy;
            let locomotor = &self.rules.locomotors[locomotor.0 as usize];
            if !map.cell(start).is_some_and(|cell| {
                cell.allows_surface(locomotor.surfaces.0)
                    && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
            }) {
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && unit.reserved.is_none()
            {
                unit.path.clear();
                unit.path.push_back(requested);
                unit.straight = false;
                continue;
            }
            if unit.reserved.is_none()
                && self.entities.positions[entity.slot as usize] != straight::center(start)
            {
                unit.path.clear();
                unit.path.push_back(start);
                unit.straight = true;
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
            };
            let cold_cells = self.movement.search.zones.cold_build_cells(map, &profile);
            if cold_cells > zone_cells_left {
                unit.request = Some(request);
                deferred[deferred_count] = Some(request);
                deferred_count += 1;
                self.movement.work.zone_build_deferred += 1;
                continue;
            }
            zone_cells_left -= cold_cells;
            let mut zone_work = ZoneWork::default();
            let old_claim =
                claimed_destination(unit, self.entities.positions[entity.slot as usize]);
            let needs_projection = self.movement.search.zones.needs_projection(
                map,
                start,
                requested,
                &profile,
                &mut zone_work,
            );
            if needs_projection && claims.is_none() {
                let mut current: Vec<_> = self
                    .movement
                    .units
                    .slots
                    .iter()
                    .copied()
                    .zip(&self.movement.units.values)
                    .filter(|(slot, _)| {
                        self.entities
                            .live
                            .get(*slot as usize)
                            .copied()
                            .unwrap_or(false)
                            && self.movement.active.contains(*slot as usize)
                            && self.movement.anchors[*slot as usize]
                                .as_ref()
                                .is_some_and(|anchor| !anchor.nonexclusive)
                    })
                    .filter_map(|(slot, unit)| {
                        let i = slot as usize;
                        claimed_destination(unit, self.entities.positions[i])
                            .map(|cell| (self.entities.owners[i], cell, slot))
                    })
                    .collect();
                current.sort_unstable();
                claims = Some(current);
            }
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            let projected = self.movement.search.zones.target(
                map,
                start,
                requested,
                &profile,
                |cell| {
                    !nonexclusive
                        && (occupancy.owner(cell).is_some()
                            || claims.as_ref().is_some_and(|claims| {
                                claimed_by_other(claims, house, cell, entity.slot)
                            }))
                },
                &mut zone_work,
            );
            self.movement.work.zone_rejects += zone_work.rejected;
            self.movement.work.zone_build_cells += zone_work.built_cells;
            self.movement.work.projection_checks += zone_work.projection_checks;
            let target = projected.unwrap_or(requested);
            let mut remaining = SEARCH_LIMIT;
            let urgency = self
                .rules
                .pathfinding
                .replan_urgency_steps
                .partition_point(|step| *step <= unit.replans)
                .saturating_sub(1)
                .min(2);
            let can_try_direct = projected.is_ok()
                && unit.replans == 0
                && unit.reserved.is_none()
                && start != target
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Move)
                && self.entities.positions[entity.slot as usize] == straight::center(start);
            let mut route = std::mem::take(&mut unit.path);
            let mut search = std::mem::take(&mut self.movement.search);
            let cost_context = path_cost::PathCostContext {
                mover: entity,
                profile: &profile,
                nonexclusive,
                urgency,
            };
            let mut cost_checks = 0;
            let dynamic_blocked = std::cell::Cell::new(false);
            let budget = std::cell::Cell::new(remaining);
            let checks = std::cell::Cell::new(0);
            let mut trace_remaining = remaining;
            let direct = can_try_direct
                && straight::trace(
                    straight::center(start),
                    straight::center(target),
                    &mut trace_remaining,
                    |from, to| {
                        let Some(left) = budget.get().checked_sub(1) else {
                            return false;
                        };
                        budget.set(left);
                        if kinematics::slope_factor(map, locomotor, from, to) != 1_i64 << 32
                            || !straight::open_cross(
                                map,
                                from,
                                to,
                                profile.surfaces,
                                profile.speed_by_land,
                                |cell| !nonexclusive && occupancy.owner(cell).is_some(),
                            )
                        {
                            return false;
                        }
                        let mut left = budget.get();
                        let mut count = checks.get();
                        let cost = self.path_cell_cost(&cost_context, to, &mut left, &mut count);
                        budget.set(left);
                        checks.set(count);
                        matches!(cost, Ok(Some((0, 0))))
                    },
                );
            let trace_work = remaining - trace_remaining;
            cost_checks += checks.get();
            remaining = budget.get();
            let ran_astar = projected.is_ok() && !direct;
            let astar_budget = remaining;
            let astar_cost_checks = cost_checks;
            let path = if direct {
                route.clear();
                route.push_back(target);
                Ok(())
            } else if projected.is_ok() {
                search.find_weighted_path(
                    map,
                    (start, target),
                    &profile,
                    |cell, side, budget| {
                        if side {
                            *budget = budget.checked_sub(1).ok_or(SearchFailure::Budget)?;
                            cost_checks += 1;
                            let blocked = !nonexclusive && occupancy.owner(cell).is_some();
                            if blocked {
                                dynamic_blocked.set(true);
                            }
                            return Ok((!blocked).then_some((0, 0)));
                        }
                        let cost =
                            self.path_cell_cost(&cost_context, cell, budget, &mut cost_checks);
                        if matches!(cost, Ok(None)) {
                            dynamic_blocked.set(true);
                        }
                        cost
                    },
                    &mut remaining,
                    &mut route,
                )
            } else {
                projected.map(|_| ())
            };
            let astar_pops =
                (astar_budget - remaining).saturating_sub(cost_checks - astar_cost_checks);
            let mut smooth_checks = 0;
            if path.is_ok() && !direct {
                let budget = std::cell::Cell::new(remaining);
                let checks = std::cell::Cell::new(cost_checks);
                smooth_checks = smooth_path(
                    map,
                    start,
                    &profile,
                    |cell| {
                        if !nonexclusive && occupancy.owner(cell).is_some() {
                            return true;
                        }
                        let mut left = budget.get();
                        let mut count = checks.get();
                        let cost = self.path_cell_cost(&cost_context, cell, &mut left, &mut count);
                        budget.set(left);
                        checks.set(count);
                        !matches!(cost, Ok(Some((0, 0))))
                    },
                    |from, to| kinematics::slope_factor(map, locomotor, from, to) == 1_i64 << 32,
                    &mut route,
                );
                cost_checks = checks.get();
            }
            self.movement.search = search;
            self.movement.work.searches_by_urgency[urgency] += usize::from(ran_astar);
            self.movement.work.path_cost_checks += cost_checks;
            self.movement.work.straight_checks += trace_work;
            self.movement.work.smooth_checks += smooth_checks;
            self.movement.work.search_pops += astar_pops;
            let unit = self.movement.units.get_mut(entity.slot).unwrap();
            unit.path = route;
            unit.straight = direct
                || unit.path.front().is_some_and(|next| {
                    (i64::from(next.x) - i64::from(start.x)).abs() > 1
                        || (i64::from(next.y) - i64::from(start.y)).abs() > 1
                });
            match path {
                Ok(()) => {
                    unit.projected_goal = (target != requested).then_some(ProjectedGoal {
                        requested,
                        effective: target,
                    });
                }
                Err(SearchFailure::Budget) if unit.retries < RETRY_LIMIT - 1 => {
                    unit.retries = unit.retries.saturating_add(1).min(RETRY_LIMIT);
                    let delay = 1_u64 << unit.retries.min(3);
                    let request = (self.frame.saturating_add(delay), entity);
                    unit.request = Some(request);
                    deferred[deferred_count] = Some(request);
                    deferred_count += 1;
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::SearchBudget,
                    });
                }
                Err(SearchFailure::NoPath)
                    if dynamic_blocked.get()
                        && unit.replans
                            < self.rules.pathfinding.replan_urgency_steps[2].max(RETRY_LIMIT) =>
                {
                    unit.replans = unit.replans.saturating_add(1);
                    let request = (self.frame.saturating_add(u64::from(RETRY_LIMIT)), entity);
                    unit.request = Some(request);
                    deferred[deferred_count] = Some(request);
                    deferred_count += 1;
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::Congested,
                    });
                }
                Err(error) => {
                    let persistent = unit.force_movement
                        || unit
                            .orders
                            .front()
                            .is_some_and(|order| order.kind == OrderKind::Guard);
                    if persistent {
                        unit.guard_retry_at =
                            Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
                        if unit.chase_destination.is_some() {
                            unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                        }
                    } else {
                        unit.orders.pop_front();
                        unit.projected_goal = None;
                        unit.combat_target = None;
                        unit.combat_paused = false;
                        unit.chase_destination = None;
                        unit.chase_candidate_target = None;
                        unit.chase_attempt = 0;
                    }
                    unit.retries = 0;
                    unit.replans = 0;
                    if persistent || unit.orders.is_empty() {
                        self.movement.active.set(entity.slot as usize, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        self.movement.requests.insert(request);
                    }
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: match error {
                            SearchFailure::NoPath => MovementDiagnosticKind::NoPath,
                            SearchFailure::Budget => MovementDiagnosticKind::SearchBudget,
                        },
                    });
                    let armed = !self.rules.templates()
                        [self.entities.templates[entity.slot as usize].0 as usize]
                        .weapon_slots
                        .is_empty();
                    self.movement.combat.set(
                        entity.slot as usize,
                        unit.force_movement
                            || unit.orders.front().is_some_and(|order| {
                                order.kind == OrderKind::Guard
                                    || (armed && order.kind == OrderKind::AttackMove)
                            }),
                    );
                }
            }
            if let Some(claims) = &mut claims {
                if let Some(cell) = old_claim
                    && let Ok(index) = claims.binary_search(&(house, cell, entity.slot))
                {
                    claims.remove(index);
                }
                if !nonexclusive
                    && self.movement.active.contains(entity.slot as usize)
                    && let Some(cell) =
                        claimed_destination(unit, self.entities.positions[entity.slot as usize])
                {
                    let claim = (house, cell, entity.slot);
                    let index = claims.binary_search(&claim).unwrap_or_else(|index| index);
                    claims.insert(index, claim);
                }
            }
        }
        for request in deferred.into_iter().flatten() {
            self.movement.requests.insert(request);
        }
        let discovery_work = self.plan_motion();
        let mut contact_budget = contact::CONTACT_WORK_PER_FRAME;
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact { target, cell } = action {
                self.dispatch_contact::<TRACE>(
                    entity,
                    target,
                    cell,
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
                    let Some(&waypoint) = unit.path.front() else {
                        return false;
                    };
                    let mut next = None;
                    let position = self.entities.positions[entity.slot as usize];
                    straight::trace(position, straight::center(waypoint), &mut 1, |a, b| {
                        if a == from {
                            next = Some(b);
                        }
                        false
                    });
                    next == Some(to)
                })
            {
                // Protect the actual crossed cells and both sides of each diagonal.
                let mut forbidden = [from; 13];
                forbidden[1] = to;
                let mut count = 2;
                if from.x != to.x && from.y != to.y {
                    forbidden[count] = CellCoord { x: from.x, y: to.y };
                    forbidden[count + 1] = CellCoord { x: to.x, y: from.y };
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
mod zone_claim_tests {
    use super::*;
    use engine_map::TerrainCell;
    use std::sync::Arc;

    #[test]
    fn projected_destinations_are_distinct_before_either_unit_arrives() {
        let rules = engine_schema::compile_ini(
            "zone-claims.ini",
            "\
[Locomotor:L]\nMode=GroundTrack\nSpeed=0.5\nTurnRate=32768\n\
[Entity:U]\nLocomotor=L\nComponents=Transform,CommandQueue\n",
        )
        .unwrap();
        let map = StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..11).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                height: 0,
                                blocked: x == 5,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            rules.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        let template = rules.symbols.template("U").unwrap();
        let spawn = [2, 4].map(|y| Command::Spawn {
            template,
            house: HouseId(0),
            position: straight::center(CellCoord { x: 1, y }),
        });
        sim.step(&spawn).unwrap();
        let units: Vec<_> = sim.entities().collect();
        let orders = [
            (units[0], CellCoord { x: 9, y: 3 }),
            (units[1], CellCoord { x: 10, y: 3 }),
        ]
        .map(|(entity, target)| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target,
            append: false,
        });
        sim.step(&orders).unwrap();
        for (index, expected) in [(4, 3), (4, 2)].into_iter().enumerate() {
            let slot = sim.registry.get(units[index]).unwrap().slot;
            let goal = sim
                .movement
                .units
                .get(slot)
                .unwrap()
                .projected_goal
                .unwrap();
            assert_eq!(
                goal.effective,
                CellCoord {
                    x: expected.0,
                    y: expected.1
                }
            );
            assert_ne!(
                sim.position(units[index]),
                Some(straight::center(goal.effective))
            );
        }
    }

    #[test]
    fn projection_respects_same_house_move_target_without_leaking_other_houses() {
        for other_house in [HouseId(0), HouseId(1)] {
            let rules = engine_schema::compile_ini(
                "zone-move-claim.ini",
                "\
[Locomotor:L]\nMode=GroundTrack\nSpeed=0.5\nTurnRate=32768\n\
[Entity:U]\nLocomotor=L\nComponents=Transform,CommandQueue\n",
            )
            .unwrap();
            let map = StaticMap::from_cells(
                (0..3)
                    .flat_map(|y| {
                        (0..5).map(move |x| {
                            (
                                CellCoord { x, y },
                                TerrainCell {
                                    height: 0,
                                    blocked: x == 3,
                                    edges: 15,
                                    land_type: 0,
                                },
                            )
                        })
                    })
                    .collect(),
            )
            .unwrap();
            let houses = vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ];
            let mut sim = Sim::try_new_on_map(rules.rules, houses, Arc::new(map)).unwrap();
            let template = rules.symbols.template("U").unwrap();
            let spawn = [(HouseId(0), 0), (other_house, 1)].map(|(house, x)| Command::Spawn {
                template,
                house,
                position: straight::center(CellCoord { x, y: 1 }),
            });
            sim.step(&spawn).unwrap();
            let units: Vec<_> = sim.entities().collect();
            let orders = [
                Command::Move {
                    house: HouseId(0),
                    entities: vec![units[0]],
                    target: CellCoord { x: 2, y: 1 },
                    append: false,
                },
                Command::Move {
                    house: other_house,
                    entities: vec![units[1]],
                    target: CellCoord { x: 4, y: 1 },
                    append: false,
                },
            ];
            sim.step(&orders).unwrap();
            let slot = sim.registry.get(units[1]).unwrap().slot;
            let goal = sim
                .movement
                .units
                .get(slot)
                .unwrap()
                .projected_goal
                .unwrap();
            let expected = if other_house == HouseId(0) {
                CellCoord { x: 2, y: 0 }
            } else {
                CellCoord { x: 2, y: 1 }
            };
            assert_eq!(goal.effective, expected);
            if other_house == HouseId(0) {
                for _ in 0..120 {
                    if units
                        .iter()
                        .all(|&id| sim.movement_status(id).unwrap().ready)
                    {
                        break;
                    }
                    sim.step(&[]).unwrap();
                }
                assert_eq!(
                    sim.position(units[0]),
                    Some(straight::center(CellCoord { x: 2, y: 1 }))
                );
                assert_eq!(sim.position(units[1]), Some(straight::center(expected)));
                assert!(
                    units
                        .iter()
                        .all(|&id| sim.movement_status(id).unwrap().ready)
                );
            }
        }
    }
}
