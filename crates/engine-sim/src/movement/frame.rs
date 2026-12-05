// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-frame ground movement planning and commit.

use super::*;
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

fn initial_claims(sim: &Sim) -> Vec<(HouseId, CellCoord, u32)> {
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
                speed_by_land: &locomotor.speed_by_land,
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
            if !map.cell(start).is_some_and(|cell| {
                cell.allows_surface(locomotor.surfaces.0)
                    && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
            }) {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.surface_paused = true;
                self.movement.active.set(entity.slot as usize, false);
                continue;
            }
            if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && unit.reserved.is_none()
            {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.path.clear();
                unit.path.push_back(requested);
                unit.straight = false;
                continue;
            }
            if unit.reserved.is_none()
                && self.entities.positions[entity.slot as usize] != home_position
            {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
                let unit = self.movement.units.get_mut(entity.slot).unwrap();
                unit.request = None;
                unit.path.clear();
                unit.path.push_back(start);
                unit.straight = true;
                continue;
            }
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
            };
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
            let mut zone_work = ZoneWork::default();
            let old_claim =
                claimed_destination(unit, self.entities.positions[entity.slot as usize]);
            let mut needs_projection = self.movement.zones.needs_projection(
                &map,
                start,
                requested,
                &profile,
                &mut zone_work,
            );
            if needs_projection {
                self.flush_path_jobs(&mut jobs, &mut claims, &mut deferred);
            }
            if needs_projection && claims.is_none() {
                claims = Some(initial_claims(self));
            }
            let locomotor = &self.rules.locomotors[locomotor_index];
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
            };
            // Select projection candidates only after the structural query:
            // either the exact component or the static fallback owns the
            // single bounded candidate scan.
            let mut projected = if needs_projection {
                Err(SearchFailure::NoPath)
            } else {
                Ok(requested)
            };
            let mut component_projected = false;
            let unit = self.movement.units.get(entity.slot).unwrap();
            let urgency = self
                .rules
                .pathfinding
                .replan_urgency_steps
                .partition_point(|step| *step <= unit.replans)
                .saturating_sub(1)
                .min(2);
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
                        remaining: SEARCH_LIMIT,
                        probe: None,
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
            let mut remaining = probe.map_or(SEARCH_LIMIT, |probe| probe.remaining);
            if !nonexclusive
                && !probe.is_some_and(|probe| probe.clear)
                && start != requested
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
                        requested,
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
                        if needs_projection {
                            if claims.is_none() {
                                claims = Some(initial_claims(self));
                            }
                            projected = component.target(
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
                            );
                            component_projected = true;
                            corridor = long_route.then(|| component.chunk_corridor());
                        } else {
                            // A dynamic seal is not a reason to walk toward
                            // it or report a projected arrival.
                            projected = Err(SearchFailure::NoPath);
                            dynamic_unreachable = true;
                            zone_work.rejected += 1;
                        }
                        needs_projection = true;
                    }
                    Err(ZoneQueryError::Budget) if resume.is_some() => {
                        defer_query = true;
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
            if needs_projection && !component_projected && !dynamic_unreachable {
                let locomotor = &self.rules.locomotors[locomotor_index];
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    speed_by_land: &locomotor.speed_by_land,
                };
                let mut zones = std::mem::take(&mut self.movement.zones);
                projected = zones.target(
                    &map,
                    start,
                    requested,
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
                );
                self.movement.zones = zones;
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
                },
                corridor,
            });
            if needs_projection {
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
            if let MotionAction::Contact { targets, cell } = action {
                self.dispatch_contact::<TRACE>(
                    entity,
                    targets,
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
