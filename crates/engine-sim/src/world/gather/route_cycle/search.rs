// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded selection of resource cells and eligible depot approaches.

use super::{Task, TaskSource};
use crate::{CellCoord, Event, Sim, SlotHandle, SlotTarget};
use engine_schema::FilterId;

enum DepotScope {
    Any,
    Bound(SlotHandle),
    Missing,
}

fn distance(a: CellCoord, b: CellCoord) -> u64 {
    u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))
}

fn depot_retry_rank(
    failed: SlotHandle,
    failed_cell: Option<CellCoord>,
    prefer_other: bool,
    candidate: (u64, CellCoord, SlotHandle),
) -> (u8, SlotHandle, CellCoord) {
    let (_, cell, depot) = candidate;
    let after = (depot, cell) > (failed, failed_cell.unwrap_or(cell));
    let phase = if prefer_other && depot != failed {
        0
    } else if after {
        u8::from(prefer_other)
    } else {
        1 + u8::from(prefer_other)
    };
    (phase, depot, cell)
}
fn neighbor(cell: CellCoord, dx: i32, dy: i32) -> Option<CellCoord> {
    Some(CellCoord {
        x: cell.x.checked_add(dx)?,
        y: cell.y.checked_add(dy)?,
    })
}

impl Sim {
    /// Use projected values during transfer arbitration and committed values
    /// during route selection. Counter minima do not consume cargo space.
    pub(crate) fn route_cargo_space(
        &self,
        target: SlotTarget,
        counter: engine_schema::CounterId,
        debited: Option<engine_schema::CounterId>,
        factor: i128,
        projected: impl Fn(engine_schema::CounterId) -> Option<i64>,
    ) -> i128 {
        let SlotTarget::Entity(actor) = target else {
            return i128::MAX;
        };
        let Some(route) = self
            .template_slot(actor)
            .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
        else {
            return i128::MAX;
        };
        let Some(capacity) = route
            .shared_capacity
            .filter(|_| route.counters.contains(&counter))
        else {
            return i128::MAX;
        };
        let used: i128 = route
            .counters
            .iter()
            .map(|&id| {
                let min = self.rules.counters()[id.0 as usize].min;
                let value = projected(id)
                    .or_else(|| self.counter_slot(target, id))
                    .unwrap_or(min);
                i128::from(value) - i128::from(min)
            })
            .sum();
        // A transfer inside one pool only consumes its net increase.
        let net = factor - i128::from(debited.is_some_and(|id| route.counters.contains(&id)));
        (i128::from(capacity) - used)
            .max(0)
            .checked_div(net)
            .unwrap_or(i128::MAX)
    }

    // Vacate a single shared entrance even when the field is exhausted.
    // A subsequent route order supersedes this short move.
    pub(super) fn clear_route_dock(&mut self, task: &Task, current: CellCoord) {
        let Some(anchor) = task.depot_anchor else {
            return;
        };
        let exit = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .filter_map(|(x, y)| neighbor(current, x, y))
            .filter(|&cell| self.ground_route_cell_available(task.owner, cell))
            .max_by_key(|&cell| distance(anchor, cell));
        if let Some(cell) = exit {
            self.issue_movement(task.house, &[task.owner], &[cell], false, false);
        }
    }

    /// Resource selector for an explicit delivery to a friendly fixed dock.
    pub fn delivery_resource(
        &self,
        worker: crate::EntityId,
        depot: crate::EntityId,
    ) -> Option<engine_schema::TileResourceId> {
        let (id, _) =
            self.delivery_target(self.registry.get(worker)?, self.registry.get(depot)?)?;
        Some(id)
    }

    fn delivery_target(
        &self,
        worker: SlotHandle,
        depot: SlotHandle,
    ) -> Option<(engine_schema::TileResourceId, CellCoord)> {
        let route = self.rules.templates()[self.template_slot(worker)?.0 as usize]
            .route_cycle
            .as_ref()?;
        let (dx, dy) = route.dock.as_ref()?.offset;
        let anchor = self.spatial_pose_slot(depot)?.position.cell_floor();
        let destination = neighbor(anchor, dx, dy)?;
        if !self.ground_route_cell_available(worker, destination) {
            return None;
        }
        let engine_schema::RouteCycleSource::TileResources(ids) = &route.source else {
            return None;
        };
        let &cost = self
            .gather
            .filter_costs
            .get(route.depot.filter.0 as usize)?;
        let mut work = cost;
        if !self
            .valid_depot(worker, depot, Some(route.depot.filter), cost, &mut work)
            .ok()?
        {
            return None;
        }
        let index = route.counters.iter().position(|&id| {
            self.counter_slot(SlotTarget::Entity(worker), id)
                .is_some_and(|v| v > self.rules.counters()[id.0 as usize].min)
        })?;
        Some((*ids.get(index)?, destination))
    }

    pub(super) fn try_direct_delivery(
        &mut self,
        worker: SlotHandle,
        house: crate::HouseId,
        depot: SlotHandle,
        anchor: CellCoord,
        resource: engine_schema::TileResourceId,
    ) -> bool {
        if self
            .spatial_pose_slot(depot)
            .is_none_or(|p| p.position.cell_floor() != anchor)
        {
            return false;
        }
        let Some((id, destination)) = self.delivery_target(worker, depot) else {
            return false;
        };
        if id != resource {
            return false;
        }
        if self
            .gather
            .tasks
            .get(worker.slot as usize)
            .and_then(Option::as_ref)
            .is_some_and(|task| task.owner == worker && task.returning && task.depot == Some(depot))
        {
            return true;
        }
        let template = self.template_slot(depot);
        self.issue_stop(house, &[worker]);
        self.start_route_cycle(worker, house, TaskSource::Resource(resource), None);
        if let Some(task) = self.gather.tasks[worker.slot as usize].as_mut() {
            task.returning = true;
            task.depot = Some(depot);
            task.depot_anchor = Some(anchor);
            task.depot_template = template;
            task.destination = Some(destination);
        }
        true
    }

    fn ground_route_cell_available(&self, entity: SlotHandle, cell: CellCoord) -> bool {
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let template = self.entities.templates[entity.slot as usize];
        let flight = self.rules.templates()[template.0 as usize]
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| locomotor.mode == Some(engine_schema::LocomotorMode::Flight));
        if flight {
            return map.cell(cell).is_some();
        }
        let Ok(Some(profile)) = self.effective_ground_locomotor(entity) else {
            return false;
        };
        map.cell(cell).is_some_and(|terrain| {
            crate::movement::terrain_allows(self.rules.locomotors.get(profile.0 as usize), terrain)
        }) && self.movement.cell_available_to(Some(map), cell, entity)
    }
    // A bound return has at most one candidate. A missing source must never
    // silently widen the search to the other depots of the same owner.
    fn depot_scope(&self, worker: SlotHandle) -> DepotScope {
        let link = self
            .template_slot(worker)
            .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
            .and_then(|cycle| cycle.depot.link);
        match link {
            None => DepotScope::Any,
            Some(id) => self
                .active_link_source(worker, id)
                .map_or(DepotScope::Missing, DepotScope::Bound),
        }
    }

    pub(super) fn permitted_depot(&self, worker: SlotHandle, depot: SlotHandle) -> bool {
        self.owner_slot(worker) == self.owner_slot(depot)
            && match self.depot_scope(worker) {
                DepotScope::Any => true,
                DepotScope::Bound(source) => depot == source,
                DepotScope::Missing => false,
            }
    }

    pub(super) fn valid_depot(
        &self,
        worker: SlotHandle,
        depot: SlotHandle,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
    ) -> Result<bool, ()> {
        self.valid_endpoint(worker, depot, filter, cost, work, true)
    }

    pub(super) fn valid_endpoint(
        &self,
        worker: SlotHandle,
        depot: SlotHandle,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
        same_house: bool,
    ) -> Result<bool, ()> {
        if !self.is_alive_slot(depot)
            || (same_house && !self.permitted_depot(worker, depot))
            || worker == depot
            || self.spatial_pose_slot(depot).is_none()
            || self.topology_blueprint_pending(depot)
        {
            return Ok(false);
        }
        if cost == 0 || *work < cost {
            return Err(());
        }
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(worker),
            source: Some(worker),
            caster_house: self.owner_slot(worker),
            target: Some(depot),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        self.target_filter(
            filter.and_then(|id| self.rules.filters.get(id.0 as usize)),
            event,
            worker,
            depot,
            None,
            work,
        )
    }
    pub(super) fn choose_depot(
        &self,
        task: &mut Task,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
    ) {
        self.choose_endpoint(task, filter, cost, work, true);
    }

    pub(super) fn choose_endpoint(
        &self,
        task: &mut Task,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
        same_house: bool,
    ) {
        let dock = self
            .template_slot(task.owner)
            .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
            .and_then(|c| c.dock.as_ref().map(|dock| dock.offset));
        let scope = if same_house {
            self.depot_scope(task.owner)
        } else {
            DepotScope::Any
        };
        let len = match scope {
            DepotScope::Any => self.entities.live.len(),
            DepotScope::Bound(_) => 1,
            DepotScope::Missing => {
                *work = work.saturating_sub(1);
                task.cursor = 0;
                task.subcursor = 0;
                task.best = None;
                task.best_anchor = None;
                task.best_template = None;
                return;
            }
        };
        while task.cursor < len && *work > 0 {
            *work -= 1;
            let i = match scope {
                DepotScope::Bound(source) => source.slot as usize,
                _ => task.cursor,
            };
            if !self.entities.live[i] {
                task.cursor += 1;
                task.subcursor = 0;
                continue;
            }
            let depot = SlotHandle {
                slot: i as u32,
                generation: self.entities.generations[i],
            };
            match self.valid_endpoint(task.owner, depot, filter, cost, work, same_house) {
                Ok(true) => {}
                Ok(false) => {
                    task.cursor += 1;
                    task.subcursor = 0;
                    continue;
                }
                Err(()) => return,
            }
            let Some(pose) = self.spatial_pose_slot(depot) else {
                task.cursor += 1;
                task.subcursor = 0;
                continue;
            };
            let Some(template) = self.template_slot(depot) else {
                task.cursor += 1;
                task.subcursor = 0;
                continue;
            };
            let offsets = &self.rules.templates()[template.0 as usize].footprint;
            let total = if dock.is_some() {
                1
            } else {
                offsets.len().max(1) * 4
            };
            while task.subcursor < total && *work > 0 {
                *work -= 1;
                let index = task.subcursor;
                task.subcursor += 1;
                let (x, y) = if let Some(offset) = dock {
                    offset
                } else if offsets.is_empty() {
                    (0, 0)
                } else {
                    offsets[index / 4]
                };
                let Some(base) = neighbor(pose.position.cell_floor(), x, y) else {
                    continue;
                };
                let (dx, dy) = if dock.is_some() {
                    (0, 0)
                } else {
                    [(0, -1), (-1, 0), (1, 0), (0, 1)][index % 4]
                };
                let Some(cell) = neighbor(base, dx, dy) else {
                    continue;
                };
                if !self.ground_route_cell_available(task.owner, cell) {
                    continue;
                }
                let candidate = (distance(task.last_cell, cell), cell, depot);
                if task.best.is_none_or(|old| {
                    task.failed_depot.map_or(candidate < old, |failed| {
                        depot_retry_rank(
                            failed,
                            task.failed_destination,
                            task.prefer_other_depot,
                            candidate,
                        ) < depot_retry_rank(
                            failed,
                            task.failed_destination,
                            task.prefer_other_depot,
                            old,
                        )
                    })
                }) {
                    task.best = Some(candidate);
                    task.best_anchor = Some(pose.position.cell_floor());
                    task.best_template = Some(template);
                }
            }
            if task.subcursor < total {
                return;
            }
            task.cursor += 1;
            task.subcursor = 0;
        }
        if task.cursor == len {
            if let Some((_, cell, depot)) = task.best.take()
                && (!same_house || self.permitted_depot(task.owner, depot))
                && self
                    .spatial_pose_slot(depot)
                    .is_some_and(|pose| Some(pose.position.cell_floor()) == task.best_anchor)
                && self.template_slot(depot) == task.best_template
            {
                task.depot = Some(depot);
                task.destination = Some(cell);
                task.depot_anchor = task.best_anchor;
                task.depot_template = task.best_template;
            }
            task.best_anchor = None;
            task.best_template = None;
            task.cursor = 0;
        }
    }
    /// False means the entire bounded search was exhausted. A budget yield
    /// retains the cursor and must not send a partially loaded worker home.
    pub(super) fn choose_resource(
        &self,
        task: &mut Task,
        work: &mut usize,
        radius: Option<u16>,
        alternatives: &[engine_schema::TileResourceId],
    ) -> bool {
        let TaskSource::Resource(resource) = task.source else {
            return false;
        };
        let Some(bounds) = self.map.as_ref().and_then(|map| map.bounds()) else {
            return false;
        };
        let min = bounds.min();
        let max = CellCoord {
            x: (i64::from(min.x) + bounds.width() as i64 - 1) as i32,
            y: (i64::from(min.y) + bounds.height() as i64 - 1) as i32,
        };
        let last_ring = [
            min,
            max,
            CellCoord { x: min.x, y: max.y },
            CellCoord { x: max.x, y: min.y },
        ]
        .into_iter()
        .map(|cell| distance(task.search_origin, cell))
        .max()
        .unwrap_or(0);
        let last_ring = radius.map_or(last_ring, |limit| last_ring.min(u64::from(limit)));
        // cursor is the Manhattan distance; subcursor walks that ring in (y, x)
        // order. Both survive budget yields, and the origin cannot drift mid-pass.
        while (task.cursor as u64) <= last_ring && *work > 0 {
            let radius = task.cursor as i64;
            let index = task.subcursor as i64;
            let (dx, dy) = if radius == 0 {
                (0, 0)
            } else if index == 0 {
                (0, -radius)
            } else if index == 4 * radius - 1 {
                (0, radius)
            } else {
                let row = (index - 1) / 2 + 1;
                let magnitude = row.min(2 * radius - row);
                (
                    if (index - 1) % 2 == 0 {
                        -magnitude
                    } else {
                        magnitude
                    },
                    -radius + row,
                )
            };
            task.subcursor += 1;
            if task.subcursor == if radius == 0 { 1 } else { 4 * radius as usize } {
                task.cursor += 1;
                task.subcursor = 0;
            }
            *work -= 1;
            let (Ok(x), Ok(y)) = (
                i32::try_from(i64::from(task.search_origin.x) + dx),
                i32::try_from(i64::from(task.search_origin.y) + dy),
            ) else {
                continue;
            };
            let cell = CellCoord { x, y };
            if Some(cell) == task.excluded
                || bounds.index(cell).is_none()
                || !self.ground_route_cell_available(task.owner, cell)
            {
                continue;
            }
            let Some(id) = std::iter::once(resource)
                .chain(alternatives.iter().copied())
                .find(|&id| self.tile_resources.amount(cell, id).is_some_and(|n| n > 0))
            else {
                continue;
            };
            task.source = TaskSource::Resource(id);
            task.mine = Some(cell);
            return true;
        }
        if (task.cursor as u64) > last_ring {
            task.cursor = 0;
            task.subcursor = 0;
            task.excluded = None;
            task.search_origin = task.last_cell;
            return false;
        }
        true
    }
}
