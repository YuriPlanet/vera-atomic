// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only occupancy costs for one ground path search.
use super::*;
use crate::search::{SearchFailure, SearchProfile};

pub(super) struct PathCostContext<'a> {
    pub mover: SlotHandle,
    pub profile: &'a SearchProfile<'a>,
    pub nonexclusive: bool,
    pub urgency: usize,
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
            if !self.movement.active.contains(current.slot as usize) || unit.surface_paused {
                return Ok(true);
            }
            let position = self.entities.positions[current.slot as usize];
            let actual = position.cell_floor();
            let Some(waypoint) = unit
                .reserved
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
            if self.movement.occupancy.owner(cell) == Some(current) && cell != actual {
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
            let Some(other) = self.movement.occupancy.owner(cell) else {
                return Ok(false);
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

    fn occupancy_cost(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        neighbor_only: bool,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<u64>, SearchFailure> {
        spend(remaining, checks)?;
        if context.nonexclusive {
            return Ok(Some(0));
        }
        let Some(target) = self.movement.occupancy.owner(cell) else {
            return Ok(Some(0));
        };
        if target == context.mover {
            return Ok(Some(0));
        }
        if !self.is_alive_slot(target) {
            return Ok(None);
        }
        let config = &self.rules.pathfinding;
        if self.allied(context.mover, target) {
            let Some(locomotor) = self.effective_ground_locomotor(target).ok().flatten() else {
                return Ok(None);
            };
            let locomotor = &self.rules.locomotors[locomotor.0 as usize];
            let speed = locomotor.speed.unwrap_or(0);
            let unit = self.movement.units.get(target.slot);
            let moving = self.movement.active.contains(target.slot as usize)
                && unit.is_some_and(|unit| {
                    !unit.surface_paused
                        && (unit.reserved.is_some()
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
            let discrete_teleport = moving
                && locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                && unit.is_some_and(|unit| unit.reserved.is_none());
            let can_move = if discrete_teleport {
                factor > 0
            } else {
                (i128::from(speed) * i128::from(factor)) >> 32 > 0
            };
            if !can_move {
                return Ok(None);
            }
            if moving {
                if neighbor_only {
                    return Ok(Some(0));
                }
                let cost = match context.urgency {
                    0 if self.moving_ally_jammed(context.mover, target, remaining, checks)? => {
                        config.jammed_ally_cost
                    }
                    0 => config.moving_ally_cost,
                    1 => config.jammed_ally_cost,
                    _ => config.route_around_ally_cost,
                };
                return Ok(Some(u64::from(cost)));
            }
            let cost = if context.urgency >= 2 {
                config.idle_ally_cost.max(config.route_around_ally_cost)
            } else {
                config.idle_ally_cost
            };
            return Ok((!self.movement.occupancy.is_footprint(cell)
                && self.can_relocate_topology(target))
            .then_some(u64::from(cost)));
        }
        if self
            .movement
            .units
            .get(context.mover.slot)
            .is_some_and(|unit| unit.last_contact == Some((target, cell)))
        {
            return Ok(None);
        }
        let before = *remaining;
        let candidate = self.contact_candidate_fresh(context.mover, cell, remaining);
        *checks += before - *remaining;
        candidate
            .map_err(|_| SearchFailure::Budget)
            .map(|candidate| {
                (candidate == Some(target)).then_some(u64::from(config.crushable_cost))
            })
    }

    pub(super) fn path_cell_cost(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        let Some(cost) = self.occupancy_cost(context, cell, false, remaining, checks)? else {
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
                let Some(other) = self.actual_ground_occupant(neighbor) else {
                    continue;
                };
                let Some(terrain) = map.cell(neighbor) else {
                    continue;
                };
                let terrain_open = map.can_cross_surfaces(cell, neighbor, context.profile.surfaces)
                    && context.profile.speed_by_land[usize::from(terrain.land_type)] > 0;
                if !terrain_open {
                    continue;
                }
                if self
                    .effective_ground_locomotor(other)
                    .ok()
                    .flatten()
                    .is_some()
                    && self
                        .occupancy_cost(context, neighbor, true, remaining, checks)?
                        .is_none()
                {
                    blocked = 1;
                    break;
                }
            }
        }
        Ok(Some((
            cost,
            blocked * u64::from(self.rules.pathfinding.blocked_neighbor_penalty),
        )))
    }
}
