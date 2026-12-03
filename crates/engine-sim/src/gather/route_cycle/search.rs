// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded selection of resource cells and eligible depot approaches.

use super::{Task, TaskSource};
use crate::{CellCoord, Event, Sim, SlotHandle, SlotTarget};
use engine_schema::FilterId;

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
            || (same_house && self.owner_slot(worker) != self.owner_slot(depot))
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
        let len = self.entities.live.len();
        while task.cursor < len && *work > 0 {
            *work -= 1;
            let i = task.cursor;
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
            let total = offsets.len().max(1) * 4;
            while task.subcursor < total && *work > 0 {
                *work -= 1;
                let index = task.subcursor;
                task.subcursor += 1;
                let (x, y) = if offsets.is_empty() {
                    (0, 0)
                } else {
                    offsets[index / 4]
                };
                let Some(base) = neighbor(pose.position.cell_floor(), x, y) else {
                    continue;
                };
                let (dx, dy) = [(0, -1), (-1, 0), (1, 0), (0, 1)][index % 4];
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
    pub(super) fn choose_resource(&self, task: &mut Task, work: &mut usize) {
        let TaskSource::Resource(resource) = task.source else {
            return;
        };
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let Some(bounds) = map.bounds() else {
            return;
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
                || self
                    .tile_resources
                    .amount(cell, resource)
                    .is_none_or(|amount| amount <= 0)
            {
                continue;
            }
            task.mine = Some(cell);
            return;
        }
        if (task.cursor as u64) > last_ring {
            task.cursor = 0;
            task.subcursor = 0;
            task.excluded = None;
            task.search_origin = task.last_cell;
        }
    }
}
