// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{SurfaceId, SurfaceNode};

#[cfg(test)]
#[path = "yielding_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "yielding_surface_tests.rs"]
mod surface_tests;

pub(super) const MAX_YIELD_WORK: usize = 65_536;
// A cell has at most five occupants. Leave room for an entire dispatch.
const MAX_NEAR_HISTORY: usize = 32;
const MAX_NEAR_BEFORE_DISPATCH: usize = MAX_NEAR_HISTORY - 5;

pub(super) fn can_yield(unit: &Unit) -> bool {
    unit.orders.is_empty()
        && unit.path.is_empty()
        && unit.request.is_none()
        && unit.reserved().is_none()
}

impl Sim {
    /// Test one same-surface yield edge against the mover's profile and the
    /// destination/diagonal occupancy. This preserves the flat fast path.
    pub(super) fn yield_step_open(
        &self,
        map: &StaticMap,
        actor: SlotHandle,
        from: SurfaceNode,
        to: SurfaceNode,
        locomotor: &engine_schema::LocomotorDef,
        occupied_goal: bool,
    ) -> bool {
        if from.surface != to.surface {
            return false;
        }
        if from.surface.0 == 0 {
            return straight::open_cross_configured(
                map,
                from.cell,
                to.cell,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
                (locomotor.nav_clearance, self.rules.pathfinding.corner_mode),
                |candidate| {
                    if candidate == to.cell {
                        !occupied_goal
                            && self
                                .movement
                                .select_lease_node(to, self.ground_access(actor), Some(actor), None)
                                .is_none()
                    } else {
                        self.movement.cell_occupied(candidate)
                    }
                },
            );
        }
        let profile = crate::search::SearchProfile {
            surfaces: locomotor.surfaces.0,
            speed_by_land: &locomotor.speed_by_land,
            nav_clearance: locomotor.nav_clearance,
            corner_mode: self.rules.pathfinding.corner_mode,
        };
        if !crate::search::can_cross_surface(map, from, to, &profile, &|node| {
            self.surface_enabled(node)
        }) {
            return false;
        }
        if !occupied_goal
            && self
                .movement
                .select_lease_node(to, self.ground_access(actor), Some(actor), None)
                .is_none()
        {
            return false;
        }
        if profile.corner_mode == engine_schema::CornerMode::Strict
            && from.cell.x != to.cell.x
            && from.cell.y != to.cell.y
        {
            for cell in [
                CellCoord {
                    x: from.cell.x,
                    y: to.cell.y,
                },
                CellCoord {
                    x: to.cell.x,
                    y: from.cell.y,
                },
            ] {
                if self
                    .movement
                    .cell_snapshot_node(SurfaceNode {
                        surface: from.surface,
                        cell,
                    })
                    .is_occupied()
                {
                    return false;
                }
            }
        }
        true
    }
    /// Stop adjacent to an idle ally at the goal if it has no legal side exit.
    pub(super) fn should_settle_near_goal(&self, entity: SlotHandle, blocked: SurfaceNode) -> bool {
        if self.rules.pathfinding.blocked_goal != engine_schema::BlockedGoal::Adjacent
            || !self.is_alive_slot(entity)
        {
            return false;
        }
        let Some(unit) = self.movement.units.get(entity.slot) else {
            return false;
        };
        let Some(order) = unit.orders.front() else {
            return false;
        };
        if order.kind != OrderKind::Move
            || order.index + 1 != order.points.len()
            || unit.force_movement
            || unit.chase_destination.is_some()
            || unit.combat_target.is_some()
            || unit.projected_goal.is_some()
            || unit.reserved().is_some()
            || unit.request.is_some()
            || unit.retreat()
        {
            return false;
        }
        let Some(placement) = self.movement.anchors[entity.slot as usize]
            .as_ref()
            .and_then(|anchor| anchor.placement)
        else {
            return false;
        };
        let current = placement.cell;
        let target = order.points[order.index];
        if order
            .surface
            .is_some_and(|surface| surface != placement.surface)
        {
            return false;
        }
        let dx = (i64::from(current.x) - i64::from(target.x)).abs();
        let dy = (i64::from(current.y) - i64::from(target.y)).abs();
        let distance = dx.max(dy);
        let radius = i64::from(self.rules.pathfinding.close_enough_radius.max(1));
        if distance == 0 || distance > radius || blocked.surface != placement.surface {
            return false;
        }
        // A corner-side obstruction cannot stand in for the next route cell.
        if (distance == 1 && blocked.cell != target)
            || (!unit.straight()
                && unit
                    .path
                    .front_step()
                    .is_none_or(|step| step.node != blocked))
        {
            return false;
        }
        let Some(house) = self.owner_slot(entity) else {
            return false;
        };
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let Some(locomotor) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        if !self.yield_step_open(map, entity, placement.node(), blocked, locomotor, true) {
            return false;
        }
        if self.movement.occupancy.is_footprint_node(blocked) {
            return false;
        }
        let stationary_ally = |owner: SlotHandle| {
            let index = owner.slot as usize;
            owner != entity
                && self.house_setup[house.0 as usize].alliance
                    == self.house_setup[self.entities.owners[index].0 as usize].alliance
                && !self.movement.active.contains(index)
                && !self.movement.moved_this_frame.contains(index)
                && self.movement.units.get(owner.slot).is_none_or(can_yield)
                && self.can_relocate_topology(owner)
        };
        if distance > 1 && unit.retries == 0 && unit.replans == 0 {
            // Give the ordinary yield or detour one attempt before settling.
            return false;
        }
        let mut eligible = false;
        for blocker in self
            .actual_ground_occupants_node(blocked)
            .into_iter()
            .flatten()
            .filter(|&owner| stationary_ally(owner))
        {
            let Some(blocker_locomotor) = self
                .effective_ground_locomotor(blocker)
                .ok()
                .flatten()
                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                .filter(|profile| is_ground_mode(profile.mode) && profile.speed.unwrap_or(0) > 0)
            else {
                continue;
            };
            eligible = true;
            if order.near_yielded.len() > MAX_NEAR_BEFORE_DISPATCH {
                continue;
            }
            if distance == 1
                && self.rules.pathfinding.scatter_chain_depth > 0
                && !order.near_yielded.contains(&blocker)
            {
                // Give a previously untried blocker one bounded chain attempt.
                return false;
            }
            if distance > 1 || order.near_yielded.contains(&blocker) {
                continue;
            }
            let heading_x = i64::from(target.x) - i64::from(current.x);
            let heading_y = i64::from(target.y) - i64::from(current.y);
            for (dx, dy) in [
                (1_i32, 0_i32),
                (0, 1),
                (-1, 0),
                (0, -1),
                (1, 1),
                (-1, 1),
                (-1, -1),
                (1, -1),
            ] {
                if i64::from(dx) * heading_y == i64::from(dy) * heading_x {
                    continue;
                }
                let Some((x, y)) = blocked
                    .cell
                    .x
                    .checked_add(dx)
                    .zip(blocked.cell.y.checked_add(dy))
                else {
                    continue;
                };
                let cell = CellCoord { x, y };
                if self.yield_step_open(
                    map,
                    blocker,
                    blocked,
                    SurfaceNode {
                        surface: blocked.surface,
                        cell,
                    },
                    blocker_locomotor,
                    false,
                ) {
                    return false;
                }
            }
        }
        eligible
    }
    /// Schedule an idle ally's one-cell sidestep after the current movement
    /// awards. The source remains occupied until travel completes, while the
    /// destination is reserved immediately. No other blocker is displaced.
    pub(crate) fn request_local_yield(
        &mut self,
        requester: SlotHandle,
        blocked: CellCoord,
        forbidden: &[CellCoord],
    ) -> bool {
        self.request_yield(
            requester,
            SurfaceNode {
                surface: SurfaceId(0),
                cell: blocked,
            },
            forbidden,
            None,
            None,
            (&[], &mut Vec::new()),
        )
    }

    pub(super) fn request_directional_yield(
        &mut self,
        requester: SlotHandle,
        from: SurfaceNode,
        to: SurfaceNode,
        blocked: SurfaceNode,
        forbidden: &[CellCoord],
    ) -> bool {
        if from.surface != to.surface
            || to.surface != blocked.surface
            || self
                .movement
                .anchors
                .get(requester.slot as usize)
                .and_then(Option::as_ref)
                .and_then(|anchor| anchor.placement)
                .map(CellLease::node)
                != Some(from)
        {
            return false;
        }
        let direction = (
            i64::from(to.cell.x) - i64::from(from.cell.x),
            i64::from(to.cell.y) - i64::from(from.cell.y),
        );
        let near = self.movement.units.get(requester.slot).and_then(|unit| {
            let order = unit.orders.front()?;
            if order.kind != OrderKind::Move || unit.force_movement {
                return None;
            }
            let goal = unit.effective_path_goal(order.points[order.index]);
            let dx = (i64::from(from.cell.x) - i64::from(goal.x)).abs();
            let dy = (i64::from(from.cell.y) - i64::from(goal.y)).abs();
            (dx.max(dy) == 1).then(|| order.near_yielded.clone())
        });
        // Bound the per-order history even if other units repeatedly enter the goal.
        if near
            .as_ref()
            .is_some_and(|history| history.len() > MAX_NEAR_BEFORE_DISPATCH)
        {
            return false;
        }
        let forward = self.movement.units.get(requester.slot).and_then(|unit| {
            let order = unit.orders.front()?;
            if order.kind != OrderKind::Move || unit.force_movement || blocked != to {
                return None;
            }
            let (dx, dy) = (
                i32::try_from(direction.0).ok()?,
                i32::try_from(direction.1).ok()?,
            );
            if dx.abs() > 1 || dy.abs() > 1 || (dx == 0 && dy == 0) {
                return None;
            }
            let cell = CellCoord {
                x: blocked.cell.x.checked_add(dx)?,
                y: blocked.cell.y.checked_add(dy)?,
            };
            let goal = unit.effective_path_goal(order.points[order.index]);
            let permitted =
                near.is_none() && !order.forward_yield_used && blocked.cell != goal && cell != goal;
            Some((cell, permitted))
        });
        let mut attempted = Vec::new();
        let awarded = self.request_yield(
            requester,
            blocked,
            forbidden,
            Some(direction),
            forward,
            (near.as_deref().unwrap_or(&[]), &mut attempted),
        );
        if near.is_some() {
            if awarded || self.movement.work.yield_modifier_budget_exhausted {
                attempted.retain(|actor| {
                    self.movement.units.get(actor.slot).is_some_and(|unit| {
                        unit.orders.front().is_some_and(|order| {
                            matches!(
                                order.kind,
                                OrderKind::YieldPending | OrderKind::YieldWaiting
                            )
                        })
                    })
                });
            }
            let order = self
                .movement
                .units
                .get_mut(requester.slot)
                .expect("requester has a move")
                .orders
                .front_mut()
                .expect("requester has an order");
            for actor in attempted {
                if order.near_yielded.len() < MAX_NEAR_HISTORY
                    && !order.near_yielded.contains(&actor)
                {
                    order.near_yielded.push(actor);
                }
            }
        }
        awarded
    }

    fn request_yield(
        &mut self,
        requester: SlotHandle,
        blocked: SurfaceNode,
        forbidden: &[CellCoord],
        direction: Option<(i64, i64)>,
        forward: Option<(CellCoord, bool)>,
        history: (&[SlotHandle], &mut Vec<SlotHandle>),
    ) -> bool {
        let (excluded, attempted) = history;
        self.movement.work.yield_requests += 1;
        let mut awarded = false;
        for entity in self
            .actual_ground_occupants_node(blocked)
            .into_iter()
            .flatten()
        {
            if excluded.contains(&entity) {
                continue;
            }
            if self.yield_actor_eligible(requester, entity, blocked, false) {
                attempted.push(entity);
            }
            if self.try_yield_actor(
                requester, entity, blocked, forbidden, direction, forward, false,
            ) {
                awarded = true;
                if !self.rules.pathfinding.scatter_all_subcells {
                    break;
                }
            }
        }
        if awarded && !self.rules.pathfinding.scatter_all_subcells {
            return true;
        }
        while self.scatter_chain(requester, blocked, forbidden, direction, excluded) {
            awarded = true;
            if !self.rules.pathfinding.scatter_all_subcells {
                break;
            }
        }
        awarded
    }

    pub(super) fn yield_actor_eligible(
        &self,
        requester: SlotHandle,
        entity: SlotHandle,
        blocked: SurfaceNode,
        allow_enemy: bool,
    ) -> bool {
        let Some(house) = self.owner_slot(requester) else {
            return false;
        };
        let i = entity.slot as usize;
        entity != requester
            && self.is_alive_slot(entity)
            && (allow_enemy
                || self.house_setup[house.0 as usize].alliance
                    == self.house_setup[self.entities.owners[i].0 as usize].alliance)
            && !self.movement.active.contains(i)
            && !self.movement.moved_this_frame.contains(i)
            && self.movement.units.get(entity.slot).is_none_or(can_yield)
            && self.can_relocate_topology(entity)
            && self
                .movement
                .anchors
                .get(i)
                .and_then(Option::as_ref)
                .and_then(|anchor| anchor.placement)
                .map(CellLease::node)
                == Some(blocked)
            && self.spatial_pose_slot(entity).is_some_and(|pose| {
                pose.layer == Layer::Ground && pose.surface_id == blocked.surface.0
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_yield_actor(
        &mut self,
        requester: SlotHandle,
        entity: SlotHandle,
        blocked: SurfaceNode,
        forbidden: &[CellCoord],
        direction: Option<(i64, i64)>,
        forward: Option<(CellCoord, bool)>,
        allow_enemy: bool,
    ) -> bool {
        self.try_yield_actor_to(
            requester,
            entity,
            blocked,
            forbidden,
            direction,
            forward,
            allow_enemy,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_yield_actor_to(
        &mut self,
        requester: SlotHandle,
        entity: SlotHandle,
        blocked: SurfaceNode,
        forbidden: &[CellCoord],
        direction: Option<(i64, i64)>,
        forward: Option<(CellCoord, bool)>,
        allow_enemy: bool,
        exact: Option<CellCoord>,
    ) -> bool {
        if !self.yield_actor_eligible(requester, entity, blocked, allow_enemy) {
            return false;
        }
        let i = entity.slot as usize;
        let Some(locomotor) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .map(|id| self.rules.locomotors[id.0 as usize].clone())
        else {
            return false;
        };
        if !is_ground_mode(locomotor.mode) {
            return false;
        }
        let speed = locomotor.speed.unwrap_or(0);
        let Some(map) = self.map.as_ref().cloned() else {
            return false;
        };
        let mut destination = None;
        // Keep the original cardinal tie order for requests without a route.
        let mut directions = [
            (1_i32, 0_i32),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
            (1, -1),
        ];
        if let Some((forward_x, forward_y)) = direction {
            directions.sort_by_key(|&(dx, dy)| {
                let dot =
                    i128::from(dx) * i128::from(forward_x) + i128::from(dy) * i128::from(forward_y);
                // Comparing cos² avoids floating point. Diagonals have length² 2.
                dot * dot * if dx == 0 || dy == 0 { 2 } else { 1 }
            });
        }
        for (dx, dy) in directions {
            if allow_enemy
                && direction.is_some_and(|(forward_x, forward_y)| {
                    i64::from(dx) * forward_x + i64::from(dy) * forward_y < 0
                })
            {
                continue;
            }
            if self.movement.work.yield_candidate_checks + self.movement.work.yield_modifier_checks
                >= MAX_YIELD_WORK
            {
                self.movement.work.yield_modifier_budget_exhausted = true;
                return false;
            }
            self.movement.work.yield_candidate_checks += 1;
            let Some((x, y)) = blocked
                .cell
                .x
                .checked_add(dx)
                .zip(blocked.cell.y.checked_add(dy))
            else {
                continue;
            };
            let cell = CellCoord { x, y };
            if exact.is_some_and(|destination| destination != cell) {
                continue;
            }
            if forward.is_some_and(|(forward, _)| cell == forward) {
                continue;
            }
            if forbidden.binary_search(&cell).is_err()
                && self.yield_step_open(
                    &map,
                    entity,
                    blocked,
                    SurfaceNode {
                        surface: blocked.surface,
                        cell,
                    },
                    &locomotor,
                    false,
                )
                && self.scatter_passage_open(
                    entity,
                    blocked,
                    SurfaceNode {
                        surface: blocked.surface,
                        cell,
                    },
                )
            {
                destination = Some(cell);
                break;
            }
        }
        let mut used_forward = false;
        if destination.is_none()
            && let Some((cell, true)) = forward
        {
            if self.movement.work.yield_candidate_checks + self.movement.work.yield_modifier_checks
                >= MAX_YIELD_WORK
            {
                self.movement.work.yield_modifier_budget_exhausted = true;
                return false;
            }
            self.movement.work.yield_candidate_checks += 1;
            if self.yield_step_open(
                &map,
                entity,
                blocked,
                SurfaceNode {
                    surface: blocked.surface,
                    cell,
                },
                &locomotor,
                false,
            ) && self.scatter_passage_open(
                entity,
                blocked,
                SurfaceNode {
                    surface: blocked.surface,
                    cell,
                },
            ) {
                destination = Some(cell);
                used_forward = true;
            }
        }
        let Some(destination) = destination else {
            return false;
        };
        let available = MAX_YIELD_WORK.saturating_sub(
            self.movement.work.yield_modifier_checks + self.movement.work.yield_candidate_checks,
        );
        let mut remaining = available;
        let factor = self.combined_modifier_bounded(
            entity,
            engine_schema::ModifierKind::MoveSpeed,
            &mut remaining,
        );
        self.movement.work.yield_modifier_checks += available - remaining;
        let Ok(factor) = factor else {
            self.movement.work.yield_modifier_budget_exhausted = true;
            return false;
        };
        if (i128::from(speed) * i128::from(factor)) >> 32 <= 0 {
            return false;
        }
        let access = self.ground_access(entity);
        let Some(lease) = self.movement.select_lease_node(
            SurfaceNode {
                surface: blocked.surface,
                cell: destination,
            },
            access,
            Some(entity),
            None,
        ) else {
            return false;
        };
        if !self.movement.occupy_lease(entity, access, lease) {
            return false;
        }
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        debug_assert!(can_yield(unit));
        unit.path.set_single_node(lease.node());
        unit.orders.push_back(Order {
            threat_avoidance: None,
            surface: (blocked.surface.0 != 0).then_some(blocked.surface),
            points: vec![destination],
            kind: OrderKind::YieldPending,
            index: 0,
            forward_yield_used: false,
            near_yielded: Vec::new(),
        });
        unit.set_reserved(Some(lease));
        self.movement.active.set(i, true);
        self.movement.work.yields_awarded += 1;
        if used_forward {
            self.movement
                .units
                .get_mut(requester.slot)
                .expect("requester has a move")
                .orders
                .front_mut()
                .expect("requester has an order")
                .forward_yield_used = true;
        }
        true
    }
}

impl Movement {
    /// Release an unstarted synthetic movement without disturbing a unit that
    /// has already begun travelling between its two reserved cells.
    pub(super) fn cancel_pending_yield(&mut self, entity: SlotHandle) -> bool {
        let Some(unit) = self.units.get_mut(entity.slot) else {
            return false;
        };
        if unit
            .orders
            .front()
            .is_some_and(|order| order.kind == OrderKind::YieldWaiting)
        {
            unit.orders.pop_front();
            return true;
        }
        if !unit
            .orders
            .front()
            .is_some_and(|order| order.kind == OrderKind::YieldPending)
        {
            return false;
        }
        let destination = unit
            .take_reserved()
            .expect("pending yield has a reservation");
        unit.path.clear();
        unit.set_straight(false);
        unit.projected_goal = None;
        unit.orders.pop_front();
        debug_assert!(unit.orders.is_empty() && unit.request.is_none());
        assert!(self.release_lease(entity, destination));
        self.active.set(entity.slot as usize, false);
        true
    }
}
