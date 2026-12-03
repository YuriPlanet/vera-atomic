// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Movement order admission, destination assignment and installation.

use super::*;
use crate::search::{FORMATION_LIMIT, formation_candidates};

impl Sim {
    /// Scatter checks four adjacent cells per actor in stable handle order.
    pub(crate) fn issue_scatter(&mut self, house: HouseId, entities: &[SlotHandle]) {
        if self.map.is_none() || house.0 as usize >= self.houses.len() || entities.is_empty() {
            self.reject_move();
            return;
        }
        let mut actors = entities.to_vec();
        actors.sort_unstable();
        if actors.windows(2).any(|pair| pair[0] == pair[1])
            || actors
                .iter()
                .any(|&entity| !self.movement_actor_valid(house, entity))
        {
            self.reject_move();
            return;
        }
        let map = self.map.as_ref().unwrap();
        let Some(bounds) = map.bounds() else { return };
        self.movement.picked.resize(bounds.len(), 0);
        if self.movement.pick_stamp == u32::MAX {
            self.movement.picked.fill(0);
            self.movement.pick_stamp = 0;
        }
        self.movement.pick_stamp += 1;
        let stamp = self.movement.pick_stamp;
        let mut destinations = Vec::with_capacity(actors.len());
        for (index, &actor) in actors.iter().enumerate() {
            let origin = self
                .movement
                .units
                .get(actor.slot)
                .and_then(|unit| unit.reserved)
                .or_else(|| {
                    self.movement.anchors[actor.slot as usize]
                        .as_ref()
                        .and_then(|a| a.cell)
                })
                .expect("validated anchor");
            let directions = [(1_i32, 0_i32), (0, 1), (-1, 0), (0, -1)];
            for offset in 0..directions.len() {
                self.movement.work.candidate_checks += 1;
                let (dx, dy) = directions[(index + offset) % directions.len()];
                let (Some(x), Some(y)) = (origin.x.checked_add(dx), origin.y.checked_add(dy))
                else {
                    continue;
                };
                let cell = CellCoord { x, y };
                let Some(grid_index) = bounds.index(cell) else {
                    continue;
                };
                if map.can_cross(origin, cell)
                    && self.movement.occupancy.owner(cell).is_none()
                    && self.movement.picked[grid_index.as_usize()] != stamp
                {
                    self.movement.picked[grid_index.as_usize()] = stamp;
                    destinations.push((actor, cell));
                    break;
                }
            }
        }
        for (actor, destination) in destinations {
            self.install_movement_order(actor, vec![destination], false, OrderKind::Move);
            self.cancel_gather(&[actor]);
        }
        self.movement.work.orders_accepted += 1;
    }

    /// Resolve once against existing occupancy and cells claimed by this bucket.
    pub(crate) fn preflight_single_movement(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        claims: &[CellCoord],
        remaining: &mut usize,
    ) -> Result<Option<CellCoord>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(None);
        };
        if !self.is_alive_slot(entity)
            || !self.can_move_topology(entity)
            || !map.cell(target).is_some_and(|cell| !cell.blocked)
        {
            return Ok(None);
        }
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        if template
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_none_or(|locomotor| !is_ground_mode(locomotor.mode))
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(|anchor| anchor.cell)
                .is_none()
        {
            return Ok(None);
        }
        let available = |cell| {
            claims.binary_search(&cell).is_err()
                && map.cell(cell).is_some_and(|c| !c.blocked)
                && self
                    .movement
                    .occupancy
                    .owner(cell)
                    .is_none_or(|owner| owner == entity)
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
            if available(cell) {
                found = Some(cell);
            }
            found.is_none()
        };
        if visit(target) {
            formation_candidates(bounds, target, visit);
        }
        if exhausted { Err(()) } else { Ok(found) }
    }
    pub(crate) fn issue_movement(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        patrol: bool,
    ) -> bool {
        self.issue_movement_kind(
            house,
            entities,
            points,
            append,
            if patrol {
                OrderKind::Patrol
            } else {
                OrderKind::Move
            },
        )
    }

    pub(super) fn movement_actor_valid(&self, house: HouseId, entity: SlotHandle) -> bool {
        if !self.is_alive_slot(entity)
            || self.entities.owners[entity.slot as usize] != house
            || !self.can_move_topology(entity)
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(|anchor| anchor.cell)
                .is_none()
        {
            return false;
        }
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        template
            .locomotor
            .is_some_and(|id| is_ground_mode(self.rules.locomotors[id.0 as usize].mode))
    }

    pub(super) fn issue_movement_kind(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
    ) -> bool {
        let Some(map) = self.map.as_ref() else {
            self.reject_move();
            return false;
        };
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || points
                .iter()
                .any(|&p| !map.cell(p).is_some_and(|c| !c.blocked))
        {
            self.reject_move();
            return false;
        }
        let mut source = entities.to_vec();
        source.sort_unstable();
        if source.windows(2).any(|w| w[0] == w[1])
            || source.iter().any(|&e| {
                if !self.movement_actor_valid(house, e) {
                    return true;
                }
                let queued = self.movement.units.get(e.slot).map_or(0, |unit| {
                    unit.orders
                        .iter()
                        .filter(|o| {
                            matches!(
                                o.kind,
                                OrderKind::Move
                                    | OrderKind::Patrol
                                    | OrderKind::AttackMove
                                    | OrderKind::Guard
                            )
                        })
                        .map(|o| o.points.len())
                        .sum::<usize>()
                });
                append && queued + points.len() > MAX_WAYPOINTS
            })
        {
            self.reject_move();
            return false;
        }
        let members = source.clone();
        source.sort_by_key(|e| {
            let c = self.movement.anchors[e.slot as usize]
                .as_ref()
                .unwrap()
                .cell
                .unwrap();
            (c.y, c.x, *e)
        });
        let cells: Vec<_> = source
            .iter()
            .map(|entity| {
                self.movement.anchors[entity.slot as usize]
                    .as_ref()
                    .unwrap()
                    .cell
                    .unwrap()
            })
            .collect();
        let min_x = cells.iter().map(|c| c.x).min().unwrap();
        let max_x = cells.iter().map(|c| c.x).max().unwrap();
        let min_y = cells.iter().map(|c| c.y).min().unwrap();
        let max_y = cells.iter().map(|c| c.y).max().unwrap();
        let center_x = (i64::from(min_x) + i64::from(max_x)).div_euclid(2);
        let center_y = (i64::from(min_y) + i64::from(max_y)).div_euclid(2);
        let bounds = map
            .bounds()
            .expect("orders have valid points on a nonempty map");
        let occupancy = &self.movement.occupancy;
        let available = |cell: CellCoord| {
            map.cell(cell).is_some_and(|c| !c.blocked)
                && occupancy
                    .owner(cell)
                    .is_none_or(|owner| members.binary_search(&owner).is_ok())
        };
        self.movement.picked.resize(bounds.len(), 0);
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for &target in points {
            if self.movement.pick_stamp == u32::MAX {
                self.movement.picked.fill(0);
                self.movement.pick_stamp = 0;
            }
            self.movement.pick_stamp += 1;
            let stamp = self.movement.pick_stamp;
            let picked = &mut self.movement.picked;
            let mut destinations = vec![None; source.len()];
            let mut needed = source.len();
            let mut checked = 0;
            for (i, cell) in cells.iter().enumerate() {
                let x = i64::from(target.x) + i64::from(cell.x) - center_x;
                let y = i64::from(target.y) + i64::from(cell.y) - center_y;
                if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y))
                    && let Some(index) = bounds.index(CellCoord { x, y })
                {
                    let destination = CellCoord { x, y };
                    checked += 1;
                    if picked[index.as_usize()] != stamp && available(destination) {
                        picked[index.as_usize()] = stamp;
                        destinations[i] = Some(destination);
                        needed -= 1;
                    }
                }
            }
            let mut candidates = Vec::with_capacity(needed);
            let mut exhausted = false;
            if needed > 0 {
                formation_candidates(bounds, target, |cell| {
                    if checked == FORMATION_LIMIT {
                        exhausted = true;
                        return false;
                    }
                    checked += 1;
                    let index = bounds.index(cell).expect("local candidate is inside grid");
                    if picked[index.as_usize()] != stamp && available(cell) {
                        candidates.push(cell);
                    }
                    candidates.len() < needed
                });
            }
            self.movement.work.candidate_checks += checked;
            if candidates.len() < needed {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: None,
                    kind: if exhausted {
                        MovementDiagnosticKind::FormationBudget
                    } else {
                        MovementDiagnosticKind::FormationFull
                    },
                });
                return false;
            }
            let mut candidates = candidates.into_iter();
            for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                assigned.push(destination.unwrap_or_else(|| candidates.next().unwrap()));
            }
        }
        for (entity, destinations) in source.into_iter().zip(assigned) {
            let armed = !self.rules.templates()
                [self.entities.templates[entity.slot as usize].0 as usize]
                .weapon_slots
                .is_empty();
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            self.install_movement_order(entity, destinations, append, entity_kind);
        }
        self.movement.work.orders_accepted += 1;
        true
    }

    pub(crate) fn commit_prepared_movement(&mut self, entity: SlotHandle, destination: CellCoord) {
        self.install_movement_order(entity, vec![destination], false, OrderKind::Move);
        self.movement.work.orders_accepted += 1;
    }

    pub(super) fn install_movement_order(
        &mut self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        append: bool,
        kind: OrderKind,
    ) {
        if !append {
            self.clear_force_attack(entity);
        }
        self.movement.cancel_pending_yield(entity);
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        if !append {
            if let Some(request) = unit.request.take() {
                self.movement.requests.remove(&request);
            }
            if unit.reserved.is_some() {
                unit.path.truncate(1);
            } else {
                unit.path.clear();
            }
            unit.orders.clear();
            unit.combat_target = None;
            unit.chase_destination = None;
            unit.chase_candidate_target = None;
            unit.chase_attempt = 0;
            unit.combat_paused = false;
            unit.force_movement = false;
            unit.guard_retry_at = None;
            unit.retries = 0;
            unit.replans = 0;
        }
        if append
            && unit.force_movement
            && unit
                .orders
                .front()
                .is_some_and(|order| order.kind == OrderKind::ForceHold)
        {
            unit.orders.pop_front();
        }
        unit.orders.push_back(Order {
            points,
            kind,
            index: 0,
        });
        let armed = !self.rules.templates()
            [self.entities.templates[entity.slot as usize].0 as usize]
            .weapon_slots
            .is_empty();
        self.movement.combat.set(
            entity.slot as usize,
            unit.force_movement
                || unit.orders.front().is_some_and(|order| {
                    order.kind == OrderKind::Guard || (armed && order.kind == OrderKind::AttackMove)
                }),
        );
        self.movement.active.set(entity.slot as usize, true);
        if unit.path.is_empty() && unit.request.is_none() {
            let request = (self.frame, entity);
            unit.request = Some(request);
            self.movement.requests.insert(request);
        }
    }
    pub(super) fn reject_move(&mut self) {
        self.movement.diagnostics.push(MovementDiagnostic {
            frame: self.frame,
            entity: None,
            kind: MovementDiagnosticKind::Rejected,
        });
    }
}
