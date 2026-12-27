// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded ECA movement destination preflight.
use super::*;

impl Sim {
    /// A terminal approach can enter the destination footprint, never an
    /// unrelated lease. Keep the last free lease for interruption or retreat.
    pub(crate) fn entry_crossing_allowed(
        &self,
        actor: SlotHandle,
        target: SlotHandle,
        from: CellCoord,
        goal: CellCoord,
    ) -> bool {
        if from == goal
            || from.x.abs_diff(goal.x) > 1
            || from.y.abs_diff(goal.y) > 1
            || self.movement.occupant(goal) != Some(target)
        {
            return false;
        }
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let Some(loco) = self
            .effective_ground_locomotor(actor)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        let mobile = match loco.mode {
            Some(engine_schema::LocomotorMode::Teleport) => true,
            Some(engine_schema::LocomotorMode::Ground) => {
                loco.speed_per_tick.is_some_and(|n| n > 0)
            }
            _ => false,
        };
        if !mobile || self.combined_modifier(actor, engine_schema::ModifierKind::MoveSpeed) <= 0 {
            return false;
        }
        straight::open_cross_configured(
            map,
            from,
            goal,
            loco.surfaces.0,
            &loco.speed_by_land,
            (loco.nav_clearance, self.rules.pathfinding.corner_mode),
            |c| c != goal && self.movement.cell_occupied(c),
        )
    }

    pub(crate) fn entry_route_valid(
        &self,
        actor: SlotHandle,
        target: SlotHandle,
        goal: CellCoord,
    ) -> bool {
        let [Some(origin), None] = self.movement.entity_leases(actor) else {
            return false;
        };
        self.movement.units.get(actor.slot).is_some()
            && origin.surface.0 == 0
            && self.entry_crossing_allowed(actor, target, origin.cell, goal)
    }

    pub(crate) fn entry_in_progress(&self, actor: SlotHandle) -> bool {
        self.movement.units.get(actor.slot).is_some_and(|unit| {
            unit.straight()
                && unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::Stopping)
        })
    }
    /// Cast approaches require a reachable cell, not merely a free endpoint.
    /// Probe in caller-sorted order with one budget for all alternatives.
    pub(crate) fn approach_destination(
        &mut self,
        actor: SlotHandle,
        start: CellCoord,
        candidates: Vec<(u64, i32, i32)>,
    ) -> Result<Option<CellCoord>, ()> {
        self.approach_on_surface(
            actor,
            start,
            engine_map::SurfaceId(self.entities.surfaces[actor.slot as usize]),
            candidates,
        )
    }

    pub(crate) fn approach_on_surface(
        &mut self,
        actor: SlotHandle,
        start: CellCoord,
        destination: engine_map::SurfaceId,
        candidates: Vec<(u64, i32, i32)>,
    ) -> Result<Option<CellCoord>, ()> {
        use crate::search::{SearchFailure, SearchProfile, SearchWorkspace};
        let Some(loco) = self
            .effective_ground_locomotor(actor)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return Ok(None);
        };
        let profile = SearchProfile {
            surfaces: loco.surfaces.0,
            corner_mode: self.rules.pathfinding.corner_mode,
            speed_by_land: &loco.speed_by_land,
            nav_clearance: loco.nav_clearance,
        };
        let surface = engine_map::SurfaceId(self.entities.surfaces[actor.slot as usize]);
        let origin = engine_map::SurfaceNode {
            cell: start,
            surface,
        };
        let mut budget = self.area_work_remaining;
        let mut search = SearchWorkspace::default();
        let mut checks = 0;
        let mut scratch = std::collections::VecDeque::new();
        let result = (|| {
            for (_, x, y) in candidates {
                let cell = CellCoord { x, y };
                let mut claims = crate::topology::lease::LeaseTransaction::new(self, &[actor]);
                let goal = engine_map::SurfaceNode {
                    cell,
                    surface: destination,
                };
                if self
                    .preflight_on_surface(actor, goal, &mut claims, &mut budget, false)?
                    .is_none()
                {
                    continue;
                }
                match super::super::path_search::static_surface_reachable(
                    self,
                    &mut search,
                    actor,
                    (origin, goal, None),
                    &profile,
                    (&mut budget, &mut checks, &mut scratch),
                ) {
                    Ok(true) => return Ok(Some(cell)),
                    Ok(false) | Err(SearchFailure::NoPath) => {}
                    Err(_) => return Err(()),
                }
            }
            Ok(None)
        })();
        self.area_work_remaining = budget;
        self.movement.work.path_cost_checks += checks;
        result
    }

    pub(crate) fn approach_destination_air(
        &self,
        actor: SlotHandle,
        footprint: &[CellCoord],
        candidates: Vec<(u64, i32, i32)>,
    ) -> Option<CellCoord> {
        let map = self.map.as_ref()?;
        for (_, x, y) in candidates {
            let cell = CellCoord { x, y };
            if footprint.contains(&cell)
                || self.preflight_air_movement(actor, cell).is_none()
                || !self.movement.cell_available(Some(map), cell)
            {
                continue;
            }
            return Some(cell);
        }
        None
    }

    /// Resolve once against existing occupancy and cells claimed by this bucket.
    pub(crate) fn preflight_single_movement(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        claims: &mut crate::topology::lease::LeaseTransaction<'_>,
        remaining: &mut usize,
    ) -> Result<Option<(CellCoord, Option<CellLease>)>, ()> {
        self.preflight_destination(entity, target, claims, remaining, true)
    }
    pub(crate) fn preflight_destination(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        claims: &mut crate::topology::lease::LeaseTransaction<'_>,
        remaining: &mut usize,
        expand: bool,
    ) -> Result<Option<(CellCoord, Option<CellLease>)>, ()> {
        if !self.is_alive_slot(entity) {
            return Ok(None);
        }
        let target_node = engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]),
            cell: target,
        };
        self.preflight_on_surface(entity, target_node, claims, remaining, expand)
    }

    fn preflight_on_surface(
        &self,
        entity: SlotHandle,
        target_node: engine_map::SurfaceNode,
        claims: &mut crate::topology::lease::LeaseTransaction<'_>,
        remaining: &mut usize,
        expand: bool,
    ) -> Result<Option<(CellCoord, Option<CellLease>)>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(None);
        };
        if !self.is_alive_slot(entity)
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
            || !self.can_move_topology(entity)
        {
            return Ok(None);
        }
        let surface = target_node.surface;
        let target = target_node.cell;
        if (map.has_outside_playable_cells() && !self.path_cell_playable(entity, target_node))
            || !self.surface_enabled(target_node)
            || !map
                .surface_cell(target_node)
                .is_some_and(|cell| !cell.blocked)
        {
            return Ok(None);
        }
        let locomotor_id = self.effective_ground_locomotor(entity).ok().flatten();
        if locomotor_id
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_none_or(|locomotor| !is_ground_mode(locomotor.mode))
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(Anchor::cell)
                .is_none()
        {
            return Ok(None);
        }
        let locomotor = &self.rules.locomotors[locomotor_id.unwrap().0 as usize];
        let nonexclusive = self.nonexclusive_entity(entity);
        let mut available = |cell| {
            let node = engine_map::SurfaceNode { surface, cell };
            if (map.has_outside_playable_cells() && !self.path_cell_playable(entity, node))
                || !self.surface_enabled(node)
                || (locomotor.nav_clearance > 1 && map.clearance(node) < locomotor.nav_clearance)
                || !map.surface_cell(node).is_some_and(|c| {
                    c.allows_surface(locomotor.surfaces.0)
                        && locomotor
                            .speed_by_land
                            .get(c.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                })
            {
                return None;
            }
            if nonexclusive {
                Some((cell, None))
            } else {
                let lease = if surface.0 == 0 {
                    claims.claim(cell, self.ground_access(entity), None)
                } else {
                    claims.claim_node(node, self.ground_access(entity), None)
                };
                lease.map(|lease| (cell, Some(lease)))
            }
        };
        let Some(bounds) = map.bounds() else {
            return Ok(None);
        };
        let mut found = None;
        let mut checked = 0;
        let mut exhausted = false;
        let mut visit = |cell| {
            if *remaining == 0 || checked == FORMATION_LIMIT {
                exhausted = true;
                return false;
            }
            *remaining -= 1;
            checked += 1;
            found = available(cell);
            found.is_none()
        };
        if visit(target) && expand {
            formation_candidates(bounds, target, visit);
        }
        if exhausted { Err(()) } else { Ok(found) }
    }
}
