// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded per-actor matching for authored targets blocked for some members.
use super::*;
use crate::search::{
    ComponentResult, SearchFailure, SearchProfile, ZoneQueryError, ZoneRequest, ZoneWork,
};

impl Sim {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blocked_formation_destinations(
        &mut self,
        map: &StaticMap,
        source: &[SlotHandle],
        members: &[SlotHandle],
        starts: &[CellCoord],
        accesses: &[GroundAccess],
        layouts: &[usize],
        target: CellCoord,
        blocked: &[bool],
        mut checked: usize,
    ) -> Result<Vec<CellCoord>, MovementDiagnosticKind> {
        let mut candidates = Vec::with_capacity(9);
        candidates.push(target);
        for (dx, dy) in [
            (0_i32, -1_i32),
            (-1, 0),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            if let (Some(x), Some(y)) = (target.x.checked_add(dx), target.y.checked_add(dy)) {
                candidates.push(CellCoord { x, y });
            }
        }
        let mut masks = vec![0_u32; source.len()];
        let mut contact_target = vec![false; source.len()];
        let mut zone_work = ZoneWork::default();
        let mut snapshots = DenseSparseSet::default();
        let bounds = map.bounds().expect("valid target bounds");
        let mut budget_failure = false;
        let mut saw_unknown = false;
        let match_reserve = source
            .len()
            .saturating_mul(16)
            .saturating_add(128)
            .min(FORMATION_LIMIT / 2);
        for (i, &entity) in source.iter().enumerate() {
            let id = self
                .effective_ground_locomotor(entity)
                .ok()
                .flatten()
                .expect("validated actor");
            let locomotor = &self.rules.locomotors[id.0 as usize];
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: self.rules.pathfinding.corner_mode,
                speed_by_land: &locomotor.speed_by_land,
                nav_clearance: locomotor.nav_clearance,
            };
            let mut order: Vec<_> = (0..candidates.len()).collect();
            order.sort_unstable_by_key(|&index| {
                let candidate = candidates[index];
                let dx = i128::from(candidate.x) - i128::from(starts[i].x);
                let dy = i128::from(candidate.y) - i128::from(starts[i].y);
                (dx * dx + dy * dy, index)
            });
            let mut known_structural: Option<Vec<bool>> = None;
            for candidate_index in order {
                let candidate = candidates[candidate_index];
                if candidate_index == 0 && blocked[i] {
                    continue;
                }
                if formation_spend(&mut checked).is_err() {
                    budget_failure = true;
                    break;
                }
                if (map.has_outside_playable_cells()
                    && !self.path_cell_playable(
                        entity,
                        engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(0),
                            cell: candidate,
                        },
                    ))
                    || !crate::search::clearance_ok(map, candidate, profile.nav_clearance)
                    || !map.cell(candidate).is_some_and(|terrain| {
                        terrain.allows_surface(profile.surfaces)
                            && profile
                                .speed_by_land
                                .get(usize::from(terrain.land_type))
                                .is_some_and(|&speed| speed > 0)
                    })
                {
                    continue;
                }
                if bounds.index(candidate).is_none() {
                    continue;
                }
                let unavailable = !self.nonexclusive_entity(entity)
                    && formation_snapshot(self, &mut snapshots, members, candidate)
                        .select(accesses[i], None)
                        .is_none();
                if unavailable {
                    if candidate_index != 0 || blocked[i] {
                        continue;
                    }
                    let allowance = (FORMATION_LIMIT - checked).saturating_sub(match_reserve);
                    let mut remaining = allowance;
                    let result = self.contact_candidates(entity, candidate, &mut remaining);
                    checked += allowance - remaining;
                    match result {
                        Ok(Some(_)) => contact_target[i] = true,
                        Ok(None) => continue,
                        Err(()) => {
                            saw_unknown = true;
                            continue;
                        }
                    }
                }
                let has_structural =
                    !self.nonexclusive_entity(entity) && self.movement.occupancy.has_structural();
                if has_structural {
                    let allowance = (FORMATION_LIMIT - checked)
                        .saturating_sub(match_reserve)
                        .min(FORMATION_LIMIT / 16);
                    let mut remaining = allowance;
                    let clear = straight::trace(
                        straight::center(starts[i]),
                        straight::center(candidate),
                        &mut remaining,
                        |from, to| {
                            straight::open_cross_configured(
                                map,
                                from,
                                to,
                                profile.surfaces,
                                profile.speed_by_land,
                                (profile.nav_clearance, profile.corner_mode),
                                |cell| self.movement.occupancy.is_structural(cell),
                            )
                        },
                    );
                    let spent = allowance - remaining;
                    checked += spent;
                    self.movement.work.straight_checks += spent;
                    if clear {
                        masks[i] |= 1 << (9 * layouts[i] + candidate_index);
                        continue;
                    }
                }
                let allowance = (FORMATION_LIMIT - checked).saturating_sub(match_reserve);
                let mut remaining = allowance;
                let result = self.movement.zones.same_component(
                    map,
                    (starts[i], candidate),
                    &profile,
                    &mut zone_work,
                    &mut remaining,
                );
                checked += allowance - remaining;
                match result {
                    Ok(true) => {
                        let reachable = if !has_structural {
                            true
                        } else if let Some(known) = &known_structural {
                            known[candidate_index]
                        } else {
                            let conditional = !self.rules.pathfinding.passage_rules.is_empty();
                            let available =
                                (FORMATION_LIMIT - checked).saturating_sub(match_reserve);
                            let allowance = available.min(FORMATION_LIMIT / 16);
                            if allowance == 0 {
                                saw_unknown = true;
                                continue;
                            }
                            let mut remaining = allowance;
                            let mut zones = std::mem::take(&mut self.movement.zones);
                            let result = zones.structural_component(
                                map,
                                ZoneRequest {
                                    start: starts[i],
                                    requested: candidate,
                                    resume: None,
                                },
                                &profile,
                                |cell| self.movement.occupancy.is_structural(cell),
                                |cell, budget| {
                                    if !conditional {
                                        return Ok(true);
                                    }
                                    self.contact_candidates(entity, cell, budget)
                                        .map(|candidates| {
                                            candidates.is_none_or(|targets| {
                                                targets.iter().any(|target| {
                                                    self.has_attempted_contact(
                                                        entity, cell, *target,
                                                    )
                                                })
                                            })
                                        })
                                        .map_err(|_| SearchFailure::Budget)
                                },
                                &mut remaining,
                            );
                            let reachable = match result {
                                Ok(ComponentResult::Connected(_)) => Ok(true),
                                Ok(ComponentResult::Disconnected(component)) => {
                                    let known: Vec<_> = candidates
                                        .iter()
                                        .map(|&cell| component.contains(cell))
                                        .collect();
                                    let reachable = known[candidate_index];
                                    known_structural = Some(known);
                                    Ok(reachable)
                                }
                                Err(ZoneQueryError::NoPath) => Ok(false),
                                Err(ZoneQueryError::Budget | ZoneQueryError::Busy) => Err(()),
                            };
                            self.movement.zones = zones;
                            let spent = allowance - remaining;
                            checked += spent;
                            self.movement.work.corridor_checks += spent;
                            match reachable {
                                Ok(value) => value,
                                Err(()) => {
                                    saw_unknown = true;
                                    false
                                }
                            }
                        };
                        if reachable {
                            masks[i] |= 1 << (9 * layouts[i] + candidate_index);
                        }
                    }
                    Ok(false) => {}
                    Err(_) => {
                        saw_unknown = true;
                        break;
                    }
                }
            }
            if budget_failure {
                break;
            }
        }
        self.movement.work.zone_build_cells += zone_work.built_cells;
        if budget_failure {
            self.movement.work.candidate_checks += checked;
            return Err(MovementDiagnosticKind::FormationBudget);
        }
        let mut destinations = vec![None; source.len()];
        let contact_actor = (0..source.len()).find(|&actor| {
            contact_target[actor] && masks[actor] & (1 << (layouts[actor] * 9)) != 0
        });
        if let Some(actor) = contact_actor {
            destinations[actor] = Some(target);
        }
        let exclusive: Vec<_> = source
            .iter()
            .enumerate()
            .filter_map(|(index, &entity)| {
                (!self.nonexclusive_entity(entity) && Some(index) != contact_actor).then_some(index)
            })
            .collect();
        let exclusive_layouts: Vec<_> = exclusive.iter().map(|&actor| layouts[actor]).collect();
        let exclusive_clearances: Vec<_> = exclusive
            .iter()
            .map(|&actor| {
                let id = self
                    .effective_ground_locomotor(source[actor])
                    .ok()
                    .flatten()
                    .expect("validated actor");
                self.rules.locomotors[id.0 as usize].nav_clearance
            })
            .collect();
        let exclusive_masks: Vec<_> = exclusive
            .iter()
            .map(|&actor| {
                if contact_actor.is_some() {
                    masks[actor] & !(1 << (layouts[actor] * 9))
                } else {
                    masks[actor]
                }
            })
            .collect();
        let combined_mask = exclusive_masks
            .iter()
            .fold(0_u32, |combined, mask| combined | mask);
        let mut layout_access = [None; 3];
        for &actor in &exclusive {
            layout_access[layouts[actor]].get_or_insert(accesses[actor]);
        }
        let mut matcher = FormationMatcher::new(
            &exclusive_masks,
            &exclusive_layouts,
            &exclusive_clearances,
            vec![None; exclusive.len()],
            map,
        );
        // First preserve the authored target for an eligible actor, favoring
        // the normal centroid order and filling compatible sub-slots.
        for (matched_actor, &actor) in exclusive.iter().enumerate() {
            let class = layouts[actor] * 9;
            if exclusive_masks[matched_actor] & (1 << class) == 0 {
                continue;
            }
            if formation_spend(&mut checked).is_err() {
                self.movement.work.candidate_checks += checked;
                return Err(MovementDiagnosticKind::FormationBudget);
            }
            let snapshot = formation_snapshot(self, &mut snapshots, members, target);
            if claim_formation_slot(snapshot, accesses[actor]) {
                matcher.preassign(
                    matched_actor,
                    matcher.class(map, target, class),
                    target,
                    exclusive_masks[matched_actor],
                    layouts[actor],
                );
            }
        }
        // Retain the ordinary formation's relative-offset preferences only
        // after proving that each actor can reach that particular candidate.
        let anchor = starts[0];
        for (matched_actor, &actor) in exclusive.iter().enumerate() {
            let start = starts[actor];
            if matcher.destinations[matched_actor].is_some() {
                continue;
            }
            let dx = i64::from(start.x) - i64::from(anchor.x);
            let dy = i64::from(start.y) - i64::from(anchor.y);
            for (ox, oy) in [(dx, dy), (dx.signum(), dy.signum())] {
                let Some(candidate_index) = candidates.iter().position(|candidate| {
                    i64::from(candidate.x) == i64::from(target.x) + ox
                        && i64::from(candidate.y) == i64::from(target.y) + oy
                }) else {
                    continue;
                };
                let class = layouts[actor] * 9 + candidate_index;
                if exclusive_masks[matched_actor] & (1 << class) == 0 {
                    continue;
                }
                if formation_spend(&mut checked).is_err() {
                    self.movement.work.candidate_checks += checked;
                    return Err(MovementDiagnosticKind::FormationBudget);
                }
                let candidate = candidates[candidate_index];
                let snapshot = formation_snapshot(self, &mut snapshots, members, candidate);
                if claim_formation_slot(snapshot, accesses[actor]) {
                    matcher.preassign(
                        matched_actor,
                        matcher.class(map, candidate, class),
                        candidate,
                        exclusive_masks[matched_actor],
                        layouts[actor],
                    );
                    break;
                }
            }
        }
        for (candidate_index, &candidate) in candidates.iter().enumerate() {
            if bounds.index(candidate).is_none() {
                continue;
            }
            for (layout, &access) in layout_access.iter().enumerate() {
                let class = layout * 9 + candidate_index;
                if matcher.remaining_by_layout[layout] == 0 || combined_mask & (1 << class) == 0 {
                    continue;
                }
                let Some(access) = access else {
                    continue;
                };
                let snapshot = formation_snapshot(self, &mut snapshots, members, candidate);
                let class = matcher.class(map, candidate, class);
                if !matcher.accepts(class) {
                    continue;
                }
                while claim_formation_slot(snapshot, access) {
                    if formation_spend(&mut checked).is_err()
                        || matcher.offer(candidate, class, &mut checked).is_err()
                    {
                        self.movement.work.candidate_checks += checked;
                        return Err(MovementDiagnosticKind::FormationBudget);
                    }
                    if matcher.remaining == 0 {
                        break;
                    }
                }
            }
            if matcher.remaining == 0 {
                break;
            }
        }
        for (&actor, destination) in exclusive.iter().zip(matcher.destinations) {
            destinations[actor] = destination;
        }
        let mut claimed = [false; 9];
        claimed[0] = contact_actor.is_some();
        for &actor in &exclusive {
            if let Some(cell) = destinations[actor]
                && let Some(index) = candidates.iter().position(|&candidate| candidate == cell)
            {
                claimed[index] = true;
            }
        }
        // Shared actors do not consume leases. Prefer a cell not assigned to
        // an exclusive actor, but allow overlap when no such choice exists.
        for (actor, &entity) in source.iter().enumerate() {
            if !self.nonexclusive_entity(entity) || Some(actor) == contact_actor {
                continue;
            }
            if formation_spend(&mut checked).is_err() {
                self.movement.work.candidate_checks += checked;
                return Err(MovementDiagnosticKind::FormationBudget);
            }
            let viable = |index: &usize| masks[actor] & (1 << (layouts[actor] * 9 + index)) != 0;
            let index = (0..candidates.len())
                .find(|index| viable(index) && !claimed[*index])
                .or_else(|| (0..candidates.len()).find(viable));
            if let Some(index) = index {
                destinations[actor] = Some(candidates[index]);
            }
        }
        self.movement.work.candidate_checks += checked;
        destinations
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or(if saw_unknown {
                MovementDiagnosticKind::FormationBudget
            } else {
                MovementDiagnosticKind::FormationFull
            })
    }
}
