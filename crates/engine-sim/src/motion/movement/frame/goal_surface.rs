// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Target policy for maps whose routing graph contains surface nodes.
use super::*;
use engine_map::SurfaceNode;

impl Sim {
    /// Preserve the flat direct probe while allowing a later bridge fallback.
    pub(super) fn surface_direct_probe(
        &self,
        entity: SlotHandle,
        (start, target): (SurfaceNode, SurfaceNode),
        locomotor: usize,
        remaining: usize,
    ) -> Option<(path_search::PathJob, path_search::DirectProbe)> {
        let unit = self.movement.units.get(entity.slot)?;
        if start.surface.0 != 0
            || target.surface.0 != 0
            || start.cell == target.cell
            || unit.replans != 0
            || unit.reserved().is_some()
            || !unit
                .orders
                .front()
                .is_some_and(|order| order.kind == OrderKind::Move)
        {
            return None;
        }
        let urgency = self
            .rules
            .pathfinding
            .replan_urgency_steps
            .partition_point(|step| *step <= unit.replans)
            .saturating_sub(1)
            .min(2);
        let job = path_search::PathJob {
            entity,
            house: self.entities.owners[entity.slot as usize],
            start: start.cell,
            requested: target.cell,
            target: target.cell,
            old_claim: claimed_destination(unit, self.entities.positions[entity.slot as usize]),
            locomotor,
            nonexclusive: self.movement.anchors[entity.slot as usize]
                .as_ref()
                .is_some_and(|anchor| anchor.nonexclusive),
            urgency,
            direct: true,
            dynamic_unreachable: false,
            projected: Ok(target.cell),
            remaining,
            probe: None,
            diagnose_static: false,
            surface: None,
        };
        Some((job, path_search::probe_direct(self, job)))
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::motion::movement) fn surface_target_with_policy(
        &mut self,
        map: &StaticMap,
        entity: SlotHandle,
        (start, requested): (SurfaceNode, SurfaceNode),
        profile: &SearchProfile<'_>,
        nonexclusive: bool,
        urgency: usize,
        mut remaining: usize,
        tried: &[CellCoord],
        force_projection: bool,
        claim_snapshot: Option<&[(HouseId, CellCoord, u32)]>,
    ) -> (Result<CellCoord, SearchFailure>, usize) {
        let mut checks = 0;
        let context = path_cost::PathCostContext {
            mover: entity,
            excluded: &[],
            profile,
            nonexclusive,
            urgency,
            access: self.ground_access(entity),
        };
        let blocked =
            match self.path_goal_blocked_node(&context, requested, &mut remaining, &mut checks) {
                Ok(value) => value,
                Err(error) => return (Err(error), remaining),
            };
        let mut zones = std::mem::take(&mut self.movement.zones);
        let mut built = 0;
        let mut coarse = remaining.min(SEARCH_LIMIT / 4);
        let before = coarse;
        let reachable = if blocked {
            Ok(false)
        } else {
            zones.surface_reachable(
                map,
                (start, requested),
                profile,
                |node| self.surface_enabled(node),
                &mut coarse,
                &mut built,
            )
        };
        remaining -= before - coarse;
        self.movement.work.zone_build_cells += built * 64;
        self.movement.work.corridor_checks += before - coarse;
        let need_projection = force_projection || blocked || reachable == Ok(false);
        let adjacent =
            blocked && self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Adjacent;
        let may_project = if blocked {
            adjacent
        } else {
            self.rules.pathfinding.unreachable_goal == engine_schema::UnreachableGoal::Project
        };
        let result = if !need_projection {
            // A coarse budget failure is unknown; the fine search decides.
            Ok(requested.cell)
        } else if !may_project {
            self.movement.work.zone_rejects += 1;
            Err(SearchFailure::NoPath)
        } else {
            let owned_claims;
            let claims = if nonexclusive {
                &[][..]
            } else if let Some(claims) = claim_snapshot {
                claims
            } else {
                let count = self.movement.units.slots.len();
                let Some(left) = remaining.checked_sub(count) else {
                    self.movement.zones = zones;
                    return (Err(SearchFailure::Budget), 0);
                };
                remaining = left;
                owned_claims = initial_claims(self);
                &owned_claims
            };
            let mut result = Err(SearchFailure::NoPath);
            {
                // Dynamic admission needs the same fine search as the eventual
                // order; coarse components alone ignore per-actor permissions.
                let verify_candidates = map.has_outside_playable_cells()
                    || !self.rules.pathfinding.passage_rules.is_empty();
                let mut candidate_search = SearchWorkspace::default();
                let mut visit = |cell: CellCoord| {
                    let Some(left) = remaining.checked_sub(1) else {
                        result = Err(SearchFailure::Budget);
                        return false;
                    };
                    remaining = left;
                    self.movement.work.projection_checks += 1;
                    if tried.binary_search(&cell).is_ok() {
                        return true;
                    }
                    let node = SurfaceNode { cell, ..requested };
                    let blocked = match self.path_goal_blocked_node(
                        &context,
                        node,
                        &mut remaining,
                        &mut checks,
                    ) {
                        Ok(value) => value,
                        Err(error) => {
                            result = Err(error);
                            return false;
                        }
                    };
                    if blocked {
                        return true;
                    }
                    if !nonexclusive && node != start {
                        match self.surface_projection_claimed(entity, node, claims, &mut remaining)
                        {
                            Ok(true) => return true,
                            Ok(false) => {}
                            Err(error) => {
                                result = Err(error);
                                return false;
                            }
                        }
                    }
                    let mut built = 0;
                    let reachable = zones.surface_reachable(
                        map,
                        (start, node),
                        profile,
                        |node| self.surface_enabled(node),
                        &mut remaining,
                        &mut built,
                    );
                    self.movement.work.zone_build_cells += built * 64;
                    match reachable {
                        Ok(true) => {
                            if verify_candidates {
                                let Some(locomotor) =
                                    self.effective_ground_locomotor(entity).ok().flatten()
                                else {
                                    return true;
                                };
                                let heading = self
                                    .movement
                                    .units
                                    .get(entity.slot)
                                    .and_then(|unit| unit.entry_heading);
                                let job = path_search::PathJob {
                                    entity,
                                    house: self.entities.owners[entity.slot as usize],
                                    start: start.cell,
                                    requested: cell,
                                    target: cell,
                                    old_claim: None,
                                    locomotor: locomotor.0 as usize,
                                    nonexclusive,
                                    urgency,
                                    direct: false,
                                    dynamic_unreachable: false,
                                    projected: Ok(cell),
                                    remaining,
                                    probe: None,
                                    diagnose_static: false,
                                    surface: Some((start, node, heading)),
                                };
                                let task = path_search::PathTask {
                                    job,
                                    corridor: None,
                                    weighted_graph: None,
                                };
                                let found =
                                    path_search::solve(self, &task, &mut candidate_search, None);
                                remaining = found.remaining;
                                self.movement.work.path_cost_checks += found.cost_checks;
                                self.movement.work.search_pops += found.astar_pops;
                                self.movement.work.surface_link_checks += found.link_checks;
                                match found.result {
                                    Ok(()) => {}
                                    Err(SearchFailure::NoPath) => return true,
                                    Err(SearchFailure::Budget) => {
                                        result = Err(SearchFailure::Budget);
                                        return false;
                                    }
                                }
                            }
                            result = Ok(cell);
                            false
                        }
                        Ok(false) => true,
                        Err(error) => {
                            result = Err(error);
                            false
                        }
                    }
                };
                if adjacent {
                    let mut candidates = Vec::with_capacity(8);
                    for (dx, dy) in crate::search::NEIGHBORS {
                        if let (Some(x), Some(y)) = (
                            requested.cell.x.checked_add(dx),
                            requested.cell.y.checked_add(dy),
                        ) {
                            let cell = CellCoord { x, y };
                            if map
                                .bounds()
                                .is_some_and(|bounds| bounds.index(cell).is_some())
                            {
                                candidates.push(cell);
                            }
                        }
                    }
                    candidates.sort_unstable_by_key(|cell| {
                        let dx = i128::from(cell.x) - i128::from(start.cell.x);
                        let dy = i128::from(cell.y) - i128::from(start.cell.y);
                        (dx * dx + dy * dy, cell.y, cell.x)
                    });
                    for cell in candidates {
                        if !visit(cell) {
                            break;
                        }
                    }
                } else if let Some(bounds) = map.bounds() {
                    crate::search::formation_candidates(bounds, requested.cell, &mut visit);
                }
            }
            result
        };
        self.movement.zones = zones;
        self.movement.work.path_cost_checks += checks;
        (result, remaining)
    }

    fn surface_projection_claimed(
        &self,
        entity: SlotHandle,
        node: SurfaceNode,
        claims: &[(HouseId, CellCoord, u32)],
        remaining: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let house = self.entities.owners[entity.slot as usize];
        let mut snapshot = self.movement.cell_snapshot_node(node);
        let occupants = self.movement.occupants_node(node);
        snapshot.exclude(entity);
        let start = claims.partition_point(|&(owner, cell, _)| (owner, cell) < (house, node.cell));
        for &(_, _, slot) in claims[start..]
            .iter()
            .take_while(|&&(owner, cell, _)| (owner, cell) == (house, node.cell))
        {
            *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
            if slot == entity.slot {
                continue;
            }
            let unit = self.movement.units.get(slot).expect("claimant unit");
            let current_surface = self.entities.surfaces[slot as usize];
            let surface = unit
                .orders
                .front()
                .and_then(|order| order.surface)
                .map_or(current_surface, |surface| surface.0);
            if surface != node.surface.0 {
                continue;
            }
            let claimant = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if occupants.contains(&Some(claimant)) {
                continue;
            }
            let access = self.ground_access(claimant);
            let Some(subslot) = snapshot.select(access, None) else {
                return Ok(true);
            };
            if !snapshot.claim(access, subslot) {
                return Ok(true);
            }
        }
        Ok(snapshot.select(self.ground_access(entity), None).is_none())
    }
}
