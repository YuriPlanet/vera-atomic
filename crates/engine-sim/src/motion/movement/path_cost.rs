// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only occupancy costs for one ground path search.
use super::*;
use crate::search::{SearchFailure, SearchProfile};

pub(super) struct PathCostContext<'a> {
    pub mover: SlotHandle,
    pub excluded: &'a [SlotHandle],
    pub profile: &'a SearchProfile<'a>,
    pub nonexclusive: bool,
    pub urgency: usize,
    pub access: GroundAccess,
}

fn scale_cost(cost: u64, step: u32) -> u64 {
    cost.saturating_mul(u64::from(step))
}

fn can_advance(
    locomotor: &engine_schema::LocomotorDef,
    unit: Option<&Unit>,
    moving: bool,
    factor: i64,
) -> bool {
    if moving
        && locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
        && unit.is_some_and(|unit| unit.reserved().is_none())
    {
        factor > 0
    } else {
        (i128::from(locomotor.speed.unwrap_or(0)) * i128::from(factor)) >> 32 > 0
    }
}

fn spend(remaining: &mut usize, checks: &mut usize) -> Result<(), SearchFailure> {
    *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
    *checks += 1;
    Ok(())
}

impl Sim {
    fn allied(&self, a: SlotHandle, b: SlotHandle) -> bool {
        self.house_setup[self.entities.owners[a.slot as usize].0 as usize].alliance
            == self.house_setup[self.entities.owners[b.slot as usize].0 as usize].alliance
    }

    /// Check whether a smoothing candidate contains only advancing, unjammed allies.
    pub(super) fn smoothing_occupancy_allowed(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        for &target in self.nonexclusive.entries(node) {
            if target != context.mover && context.excluded.binary_search(&target).is_err() {
                spend(remaining, checks)?;
                return Ok(false);
            }
        }
        for target in self.movement.occupants_node(node).into_iter().flatten() {
            if target == context.mover || context.excluded.binary_search(&target).is_ok() {
                continue;
            }
            spend(remaining, checks)?;
            if !self.rules.pathfinding.passage_rules.is_empty()
                || !self.is_alive_slot(target)
                || !self.allied(context.mover, target)
                || !self.can_relocate_topology(target)
            {
                return Ok(false);
            }
            let Some(id) = self.effective_ground_locomotor(target).ok().flatten() else {
                return Ok(false);
            };
            let locomotor = &self.rules.locomotors[id.0 as usize];
            let unit = self.movement.units.get(target.slot);
            let moving = self.movement.active.contains(target.slot as usize)
                && unit.is_some_and(|unit| {
                    !unit.surface_paused()
                        && (!unit.combat_paused() || unit.reserved().is_some())
                        && (unit.reserved().is_some()
                            || !unit.path.is_empty()
                            || unit.request.is_some())
                });
            let before = *remaining;
            let factor = self.combined_modifier_bounded(
                target,
                engine_schema::ModifierKind::MoveSpeed,
                remaining,
            );
            *checks += before - *remaining;
            let factor = factor.map_err(|_| SearchFailure::Budget)?;
            if !moving
                || !can_advance(locomotor, unit, moving, factor)
                || self.moving_ally_jammed(context.mover, target, remaining, checks)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn moving_ally_jammed(
        &self,
        mover: SlotHandle,
        first: SlotHandle,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let mut current = first;
        for _ in 0..self.rules.pathfinding.jam_lookahead_hops {
            spend(remaining, checks)?;
            let Some(unit) = self.movement.units.get(current.slot) else {
                return Ok(true);
            };
            if !self.movement.active.contains(current.slot as usize)
                || unit.surface_paused()
                || (unit.combat_paused() && unit.reserved().is_none())
            {
                return Ok(true);
            }
            let position = self.entities.positions[current.slot as usize];
            let actual = position.cell_floor();
            let Some(waypoint) = unit
                .reserved_cell()
                .filter(|cell| *cell != actual)
                .or_else(|| unit.path.iter().copied().find(|cell| *cell != actual))
            else {
                return Ok(unit.request.is_some());
            };
            let mut next = None;
            straight::trace(position, straight::center(waypoint), &mut 1, |_, to| {
                next = Some(to);
                false
            });
            let Some(mut cell) = next else {
                return Ok(true);
            };
            if unit.reserved_cell() == Some(cell) && cell != actual {
                // A moving unit owns both its current cell and its reserved
                // next cell. Follow beyond its own reservation, not itself.
                let Some(after) = unit.path.iter().copied().find(|point| *point != cell) else {
                    return Ok(false);
                };
                spend(remaining, checks)?;
                let mut following = None;
                straight::trace(
                    straight::center(cell),
                    straight::center(after),
                    &mut 1,
                    |_, to| {
                        following = Some(to);
                        false
                    },
                );
                let Some(next) = following else {
                    return Ok(false);
                };
                cell = next;
            }
            let node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(self.entities.surfaces[current.slot as usize]),
                cell,
            };
            if self
                .movement
                .select_lease_node(node, self.ground_access(current), Some(current), None)
                .is_some()
            {
                return Ok(false);
            }
            // This is only a soft jam estimate. Pick the smallest handle
            // deterministically; actual admission checks the entire cell.
            let mut occupants = self.movement.occupants_node(node);
            occupants.sort_unstable();
            let Some(other) = occupants
                .into_iter()
                .flatten()
                .find(|&owner| owner != current)
            else {
                return Ok(true);
            };
            if other == mover
                || other == current
                || !self.is_alive_slot(other)
                || !self.allied(mover, other)
            {
                return Ok(true);
            }
            current = other;
        }
        Ok(true)
    }

    fn occupancy_cost_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        neighbor_only: bool,
        remaining: &mut usize,
        checks: &mut usize,
        premium: Option<&std::cell::Cell<bool>>,
    ) -> Result<Option<u64>, SearchFailure> {
        spend(remaining, checks)?;
        let mut authored_occupants = None;
        let mut authored_cost = 0_u64;
        let mut prospective = [None; 5];
        if !self.rules.pathfinding.passage_rules.is_empty() {
            let occupants = self.movement.occupants_node(node);
            authored_occupants = Some(occupants);
            for &target in self.nonexclusive.entries(node) {
                if target == context.mover
                    || context.excluded.binary_search(&target).is_ok()
                    || !self.is_alive_slot(target)
                {
                    continue;
                }
                spend(remaining, checks)?;
                let before = *remaining;
                let decision = self
                    .resolve_path_passage_slot(context.mover, target, remaining)
                    .map_err(|_| SearchFailure::Budget)?;
                *checks += before - *remaining;
                match decision {
                    Some(engine_schema::PassageDecision::Block) => return Ok(None),
                    Some(
                        engine_schema::PassageDecision::Cost(value)
                        | engine_schema::PassageDecision::Prospective(value),
                    ) => authored_cost = authored_cost.saturating_add(u64::from(value)),
                    None => {}
                }
            }
            for (index, target) in occupants.iter().copied().enumerate() {
                let Some(target) = target else { continue };
                if target == context.mover || context.excluded.binary_search(&target).is_ok() {
                    continue;
                }
                if !self.is_alive_slot(target) {
                    return Ok(None);
                }
                let before = *remaining;
                let decision = self
                    .resolve_path_passage_slot(context.mover, target, remaining)
                    .map_err(|_| SearchFailure::Budget)?;
                *checks += before - *remaining;
                match decision {
                    Some(engine_schema::PassageDecision::Block) => return Ok(None),
                    Some(engine_schema::PassageDecision::Cost(value)) => {
                        authored_cost = authored_cost.saturating_add(u64::from(value))
                    }
                    Some(engine_schema::PassageDecision::Prospective(value)) => {
                        authored_cost = authored_cost.saturating_add(u64::from(value));
                        prospective[index] = Some(target);
                    }
                    None => {}
                }
            }
        }
        // A compatible open sub-slot is a genuinely free destination, even
        // when other actors occupy or reserve the same cell.
        let free = if context.nonexclusive {
            true
        } else if context.excluded.is_empty() {
            self.movement
                .select_lease_node(node, context.access, Some(context.mover), None)
                .is_some()
        } else {
            let mut snapshot = self.movement.cell_snapshot_node(node);
            snapshot.exclude(context.mover);
            for member in self.movement.occupants_node(node).into_iter().flatten() {
                if context.excluded.binary_search(&member).is_ok() {
                    snapshot.exclude(member);
                }
            }
            snapshot.select(context.access, None).is_some()
        };
        if free {
            return Ok(Some(authored_cost));
        }
        let occupants = authored_occupants.unwrap_or_else(|| self.movement.occupants_node(node));
        for target in prospective.iter().copied().flatten() {
            if !self
                .actual_ground_occupants_node(node)
                .contains(&Some(target))
                || self.has_attempted_contact_node(context.mover, node, target)
            {
                return Ok(None);
            }
            let before = *remaining;
            let allowed = self
                .prospective_contact_allowed(context.mover, target, remaining)
                .map_err(|_| SearchFailure::Budget)?;
            *checks += before - *remaining;
            if !allowed {
                return Ok(None);
            }
        }
        let mut cost = 0;
        let mut ordinary_cost = 0;
        let mut has_enemy = false;
        let mut visited = false;
        for target in occupants.into_iter().flatten() {
            if target == context.mover || context.excluded.binary_search(&target).is_ok() {
                continue;
            }
            if prospective.contains(&Some(target)) {
                continue;
            }
            if visited {
                spend(remaining, checks)?;
            }
            visited = true;
            if !self.is_alive_slot(target) {
                return Ok(None);
            }
            if !self.allied(context.mover, target) {
                has_enemy = true;
                continue;
            }
            let Some((target_cost, ordinary_target_cost)) = self.allied_occupancy_cost(
                context,
                node,
                target,
                neighbor_only,
                remaining,
                checks,
            )?
            else {
                return Ok(None);
            };
            cost = cost.max(target_cost);
            ordinary_cost = ordinary_cost.max(ordinary_target_cost);
        }
        if has_enemy {
            // A movable hostile may vacate, but admission still requires a lease.
            for target in occupants.into_iter().flatten().filter(|&target| {
                target != context.mover
                    && context.excluded.binary_search(&target).is_err()
                    && !prospective.contains(&Some(target))
                    && !self.allied(context.mover, target)
            }) {
                let Some(id) = self.effective_ground_locomotor(target).ok().flatten() else {
                    return Ok(None);
                };
                let locomotor = &self.rules.locomotors[id.0 as usize];
                let before = *remaining;
                let factor = self.combined_modifier_bounded(
                    target,
                    engine_schema::ModifierKind::MoveSpeed,
                    remaining,
                );
                *checks += before - *remaining;
                let factor = factor.map_err(|_| SearchFailure::Budget)?;
                let unit = self.movement.units.get(target.slot);
                let moving = self.movement.active.contains(target.slot as usize)
                    && unit.is_some_and(|unit| {
                        !unit.surface_paused()
                            && (unit.reserved().is_some()
                                || !unit.path.is_empty()
                                || unit.request.is_some())
                    });
                if !can_advance(locomotor, unit, moving, factor)
                    || !self.can_relocate_topology(target)
                {
                    return Ok(None);
                }
            }
            cost = cost.max(u64::from(self.rules.pathfinding.enemy_occupied_cost));
            ordinary_cost =
                ordinary_cost.max(u64::from(self.rules.pathfinding.enemy_occupied_cost));
        }
        if cost > ordinary_cost
            && let Some(premium) = premium
        {
            premium.set(true);
        }
        Ok(Some(cost.saturating_add(authored_cost)))
    }

    fn allied_occupancy_cost(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        target: SlotHandle,
        neighbor_only: bool,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        if !self.is_alive_slot(target) {
            return Ok(None);
        }
        let config = &self.rules.pathfinding;
        let Some(locomotor) = self.effective_ground_locomotor(target).ok().flatten() else {
            return Ok(None);
        };
        let locomotor = &self.rules.locomotors[locomotor.0 as usize];
        let unit = self.movement.units.get(target.slot);
        let moving = self.movement.active.contains(target.slot as usize)
            && unit.is_some_and(|unit| {
                !unit.surface_paused()
                    && (unit.reserved().is_some()
                        || !unit.path.is_empty()
                        || unit.request.is_some())
            });
        let before = *remaining;
        let factor = self.combined_modifier_bounded(
            target,
            engine_schema::ModifierKind::MoveSpeed,
            remaining,
        );
        *checks += before - *remaining;
        let factor = factor.map_err(|_| SearchFailure::Budget)?;
        let can_move = can_advance(locomotor, unit, moving, factor);
        if !can_move {
            return Ok(None);
        }
        if moving {
            if neighbor_only {
                return Ok(Some((0, 0)));
            }
            let cost = match context.urgency {
                0 if self.moving_ally_jammed(context.mover, target, remaining, checks)? => {
                    config.jammed_ally_cost
                }
                0 => config.moving_ally_cost,
                1 => config.jammed_ally_cost,
                _ => config.route_around_ally_cost,
            };
            let ordinary = if context.urgency >= 2 {
                config.jammed_ally_cost
            } else {
                cost
            };
            return Ok(Some((u64::from(cost), u64::from(ordinary))));
        }
        let cost = if context.urgency >= 2 {
            config.idle_ally_cost.max(config.route_around_ally_cost)
        } else {
            config.idle_ally_cost
        };
        Ok(
            ((node.surface.0 != 0 || !self.movement.occupancy.is_footprint(node.cell))
                && self.can_relocate_topology(target))
            .then_some((u64::from(cost), u64::from(config.idle_ally_cost))),
        )
    }

    /// Classify the authored goal using the same terrain, lease and contact
    /// rules as path search. Unknown is returned as a budget error.
    pub(super) fn path_goal_blocked(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        self.path_goal_blocked_node(
            context,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            remaining,
            checks,
        )
    }

    pub(super) fn path_goal_blocked_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let map = self.map.as_ref().expect("ground path has a map");
        if map.has_outside_playable_cells() && !self.path_cell_playable(context.mover, node) {
            return Ok(true);
        }
        if !self.surface_enabled(node)
            || (context.profile.nav_clearance > 1
                && map.clearance(node) < context.profile.nav_clearance)
            || !map.surface_cell(node).is_some_and(|terrain| {
                terrain.allows_surface(context.profile.surfaces)
                    && context.profile.speed_by_land[usize::from(terrain.land_type)] > 0
            })
        {
            return Ok(true);
        }
        if self.rules.pathfinding.passage_rules.is_empty()
            && (context.nonexclusive
                || self
                    .movement
                    .select_lease_node(node, context.access, Some(context.mover), None)
                    .is_some())
        {
            return Ok(false);
        }
        Ok(self
            .occupancy_cost_node(context, node, true, remaining, checks, None)?
            .is_none())
    }

    pub(super) fn path_cell_cost(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        self.path_cell_cost_node(
            context,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            remaining,
            checks,
        )
    }

    pub(super) fn path_cell_cost_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        self.path_cell_cost_node_with_premium(context, node, remaining, checks, None)
    }

    pub(super) fn path_cell_cost_node_with_premium(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
        premium: Option<&std::cell::Cell<bool>>,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        if self
            .map
            .as_ref()
            .is_some_and(|map| map.has_outside_playable_cells())
            && !self.path_cell_playable(context.mover, node)
        {
            return Ok(None);
        }
        let cell = node.cell;
        let Some(cost) =
            self.occupancy_cost_node(context, node, false, remaining, checks, premium)?
        else {
            return Ok(None);
        };
        let mut blocked = 0_u64;
        if self.rules.pathfinding.blocked_neighbor_penalty != 0 {
            let map = self.map.as_ref().expect("ground path has a map");
            for (dx, dy) in crate::search::NEIGHBORS {
                let Some((x, y)) = cell.x.checked_add(dx).zip(cell.y.checked_add(dy)) else {
                    continue;
                };
                let neighbor = CellCoord { x, y };
                spend(remaining, checks)?;
                let neighbor_node = engine_map::SurfaceNode {
                    surface: node.surface,
                    cell: neighbor,
                };
                let occupants = self.actual_ground_occupants_node(neighbor_node);
                if occupants.iter().all(Option::is_none) {
                    continue;
                }
                let Some(terrain) = map.surface_cell(neighbor_node) else {
                    continue;
                };
                let terrain_open = if node.surface.0 == 0 && !map.has_topology() {
                    crate::search::clearance_ok(map, neighbor, context.profile.nav_clearance)
                        && map.can_cross_surfaces(cell, neighbor, context.profile.surfaces)
                        && context.profile.speed_by_land[usize::from(terrain.land_type)] > 0
                } else {
                    crate::search::can_cross_surface(
                        map,
                        node,
                        neighbor_node,
                        context.profile,
                        &|node| self.surface_enabled(node),
                    )
                };
                if !terrain_open {
                    continue;
                }
                let mut has_mobile = false;
                for (index, other) in occupants.into_iter().flatten().enumerate() {
                    if index > 0 {
                        spend(remaining, checks)?;
                    }
                    has_mobile |= self
                        .effective_ground_locomotor(other)
                        .ok()
                        .flatten()
                        .is_some();
                }
                if has_mobile
                    && self
                        .occupancy_cost_node(context, neighbor_node, true, remaining, checks, None)?
                        .is_none()
                {
                    blocked = 1;
                    break;
                }
            }
        }
        Ok(Some((
            scale_cost(cost, self.rules.pathfinding.orthogonal_step_cost),
            scale_cost(
                blocked * u64::from(self.rules.pathfinding.blocked_neighbor_penalty),
                self.rules.pathfinding.orthogonal_step_cost,
            ),
        )))
    }
}

#[cfg(test)]
#[path = "path_cost_surface_tests.rs"]
mod surface_tests;

#[cfg(test)]
#[path = "path_cost_tests.rs"]
mod tests;
