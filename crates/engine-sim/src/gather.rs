// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, bounded route-cycle tasks. Cargo and settlement remain event effects.
use super::*;
use crate::slot_deadline::{SlotDeadline, SlotDeadlineHeap};
use engine_schema::{FilterId, TileResourceId};

const TASKS_PER_FRAME: usize = 256;
const WORK_PER_FRAME: usize = 16_384;
const WORK_PER_TASK: usize = 128;
const STALLED_FRAMES: u64 = 64;
const MAX_FILTER_WORK: usize = 8192;

fn filter_cost(
    rules: &Rules,
    id: FilterId,
    conditions: &mut conditions::UiConditions,
) -> Option<usize> {
    let filter = rules.filters.get(id.0 as usize)?;
    if !target_filter::supported(rules, id) {
        return None;
    }
    let base = filter
        .allow_relation
        .len()
        .checked_add(filter.require_tags.len())?
        .checked_add(filter.forbid_tags.len())?;
    let mut budget = MAX_FILTER_WORK.checked_sub(base)?;
    let profile = conditions.button(rules, [&filter.conditions, &[]], |op| {
        target_filter::condition_supported(rules, op)
    });
    let condition_cost = profile.charge(rules, conditions, &mut budget).ok()?;
    base.checked_add(condition_cost).map(|n| n.max(1))
}

fn validate(
    rules: &Rules,
    has_map: bool,
    errors: &mut InitError,
    costs: &mut [usize],
    conditions: &mut conditions::UiConditions,
) {
    for (index, entity) in rules.templates().iter().enumerate() {
        let Some(cycle) = &entity.route_cycle else {
            continue;
        };
        let ground = entity
            .locomotor
            .and_then(|id| rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| {
                matches!(
                    locomotor.mode,
                    Some(
                        engine_schema::LocomotorMode::GroundTrack
                            | engine_schema::LocomotorMode::GroundWheel
                            | engine_schema::LocomotorMode::Infantry
                    )
                )
            });
        let counters = cycle.counters.iter().all(|id| {
            entity.counters.contains(id)
                && rules.counters().get(id.0 as usize).is_some_and(|counter| {
                    counter.scope == Scope::Entity && counter.min < counter.max
                })
        });
        let resources = !cycle.resources.is_empty()
            && cycle.resources.len() <= 16
            && cycle.resources.len() == cycle.counters.len()
            && cycle
                .resources
                .iter()
                .all(|id| rules.tile_resources.get(id.0 as usize).is_some());
        let filter = cycle.depot_filter.is_some_and(|id| {
            let Some(cost) = costs.get_mut(id.0 as usize) else {
                return false;
            };
            if *cost == usize::MAX {
                *cost = filter_cost(rules, id, conditions).unwrap_or(0);
            }
            *cost != 0
        });
        let signal = cycle.signal.is_some_and(|id| {
            entity.events.contains(&id)
                && rules.rules().get(id.0 as usize).is_some_and(
                    |event| matches!(event.event, EventKind::CustomSignal(signal) if signal == id),
                )
        });
        if !filter {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field(
                    "route cycle depot filter unsupported or exceeds 8192 work",
                ),
            );
        }
        if !has_map
            || !ground
            || !counters
            || !resources
            || !signal
            || !(1..=1_000_000).contains(&cycle.period)
        {
            errors.reject(
                RuntimeUnsupported::Entity(TemplateId(index as u32)),
                None,
                RuntimeUnsupportedReason::Field("route cycle configuration or map"),
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Deadline {
    due: u64,
    owner: SlotHandle,
}
impl SlotDeadline for Deadline {
    fn owner(self) -> SlotHandle {
        self.owner
    }
    fn frame(self) -> u64 {
        self.due
    }
}

#[derive(Clone, Copy)]
struct Task {
    owner: SlotHandle,
    house: HouseId,
    resource: TileResourceId,
    mine: Option<CellCoord>,
    excluded: Option<CellCoord>,
    depot: Option<SlotHandle>,
    depot_anchor: Option<CellCoord>,
    depot_template: Option<TemplateId>,
    failed_depot: Option<SlotHandle>,
    failed_destination: Option<CellCoord>,
    prefer_other_depot: bool,
    destination: Option<CellCoord>,
    issued: Option<CellCoord>,
    returning: bool,
    last_cell: CellCoord,
    progress_frame: u64,
    search_origin: CellCoord,
    cursor: usize,
    subcursor: usize,
    best: Option<(u64, CellCoord, SlotHandle)>,
    best_anchor: Option<CellCoord>,
    best_template: Option<TemplateId>,
}

#[derive(Default)]
pub(super) struct Gather {
    tasks: Vec<Option<Task>>,
    deadlines: SlotDeadlineHeap<Deadline>,
    diagnostic: Option<u64>,
    filter_costs: Vec<usize>,
}
impl Gather {
    pub(super) fn new(rules: &Rules, has_map: bool, errors: &mut InitError) -> Self {
        if !rules
            .templates()
            .iter()
            .any(|entity| entity.route_cycle.is_some())
        {
            return Self::default();
        }
        let mut costs = vec![usize::MAX; rules.filters.len()];
        let mut conditions = conditions::UiConditions::new(rules.conditions.len());
        validate(rules, has_map, errors, &mut costs, &mut conditions);
        Self {
            filter_costs: costs,
            ..Self::default()
        }
    }
    fn put(&mut self, task: Task, due: u64) {
        let i = task.owner.slot as usize;
        if self.tasks.len() <= i {
            self.tasks.resize(i + 1, None);
        }
        self.deadlines.set(Deadline {
            due,
            owner: task.owner,
        });
        self.tasks[i] = Some(task);
    }
    fn remove(&mut self, owner: SlotHandle) {
        if self
            .tasks
            .get(owner.slot as usize)
            .and_then(Option::as_ref)
            .is_some_and(|t| t.owner == owner)
        {
            self.tasks[owner.slot as usize] = None;
            self.deadlines.remove(owner);
        }
    }
    pub(super) fn hash(&self, hash: &mut crate::hash::Fnv) {
        let count = self.tasks.iter().flatten().count();
        hash.u64(count as u64);
        for task in self.tasks.iter().flatten() {
            hash.u32(task.owner.slot);
            hash.u32(task.owner.generation);
            hash.u32(task.house.0);
            hash.u32(task.resource.0);
            hash.u8(u8::from(task.returning));
            hash_cell(hash, task.mine);
            hash_cell(hash, task.excluded);
            if let Some(depot) = task.depot {
                hash.u8(1);
                hash.u32(depot.slot);
                hash.u32(depot.generation);
            } else {
                hash.u8(0);
            }
            hash_cell(hash, task.destination);
            hash_cell(hash, task.issued);
            hash_cell(hash, task.depot_anchor);
            if let Some(template) = task.depot_template {
                hash.u8(1);
                hash.u32(template.0);
            } else {
                hash.u8(0);
            }
            if let Some(depot) = task.failed_depot {
                hash.u8(1);
                hash.u32(depot.slot);
                hash.u32(depot.generation);
            } else {
                hash.u8(0);
            }
            hash_cell(hash, task.failed_destination);
            hash.u8(u8::from(task.prefer_other_depot));
            hash_cell(hash, Some(task.last_cell));
            hash.u64(task.progress_frame);
            hash_cell(hash, Some(task.search_origin));
            hash.u64(task.cursor as u64);
            hash.u64(task.subcursor as u64);
            if let Some((dist, cell, owner)) = task.best {
                hash.u8(1);
                hash.u64(dist);
                hash_cell(hash, Some(cell));
                hash.u32(owner.slot);
                hash.u32(owner.generation);
                hash_cell(hash, task.best_anchor);
                if let Some(template) = task.best_template {
                    hash.u8(1);
                    hash.u32(template.0);
                } else {
                    hash.u8(0);
                }
            } else {
                hash.u8(0);
            }
            hash.u64(self.deadlines.get(task.owner).expect("task deadline").due);
        }
    }
}
fn hash_cell(hash: &mut crate::hash::Fnv, cell: Option<CellCoord>) {
    if let Some(cell) = cell {
        hash.u8(1);
        hash.u32(cell.x as u32);
        hash.u32(cell.y as u32);
    } else {
        hash.u8(0);
    }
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
    pub(super) fn mount_route_cycle(&mut self, entity: SlotHandle, template: TemplateId) {
        let Some(cycle) = self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
        else {
            return;
        };
        if !cycle.auto_start {
            return;
        }
        let Some(&resource) = cycle.resources.first() else {
            return;
        };
        let Some(house) = self.owner_slot(entity) else {
            return;
        };
        self.start_route_cycle(entity, house, resource, None);
    }
    pub(super) fn cancel_gather(&mut self, entities: &[SlotHandle]) {
        for &entity in entities {
            self.gather.remove(entity);
        }
    }
    pub fn gather_resource(&self, entity: EntityId) -> Option<TileResourceId> {
        let handle = self.registry.get(entity)?;
        self.gather
            .tasks
            .get(handle.slot as usize)?
            .as_ref()
            .filter(|t| t.owner == handle)
            .map(|t| t.resource)
    }
    /// Whether an autonomous controller can change a route without discarding cargo work.
    pub fn gather_can_retarget(&self, entity: EntityId) -> bool {
        let Some(owner) = self.registry.get(entity) else {
            return false;
        };
        let Some(template) = self.template_slot(owner) else {
            return false;
        };
        let Some(cycle) = self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
        else {
            return false;
        };
        cycle.counters.iter().all(|&counter| {
            self.counter_slot(SlotTarget::Entity(owner), counter)
                .is_some_and(|value| value <= self.rules.counters()[counter.0 as usize].min)
        })
    }
    /// Frame at which due route work was deferred, if any.
    pub fn gather_diagnostic(&self) -> Option<u64> {
        self.gather.diagnostic
    }
    pub(super) fn issue_gather(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        resource: TileResourceId,
        target: Option<CellCoord>,
    ) {
        if entities.is_empty() || entities.len() > MAX_ENTITIES {
            return;
        }
        for &entity in entities {
            if !self.is_alive_slot(entity)
                || self.owner_slot(entity) != Some(house)
                || !self.can_move_topology(entity)
                || self.spatial_pose_slot(entity).is_none()
            {
                continue;
            }
            let Some(template) = self.template_slot(entity) else {
                continue;
            };
            let Some(cycle) = self.rules.templates()[template.0 as usize]
                .route_cycle
                .as_ref()
            else {
                continue;
            };
            if !cycle.resources.contains(&resource) {
                continue;
            }
            if target.is_some_and(|cell| {
                self.tile_resources
                    .amount(cell, resource)
                    .is_none_or(|n| n <= 0)
                    || self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(cell))
                        .is_none_or(|terrain| terrain.blocked)
            }) {
                continue;
            }
            // Stop clears old move/combat intents while preserving the already
            // reserved half-step; it must precede installation of this task.
            self.issue_stop(house, &[entity]);
            self.start_route_cycle(entity, house, resource, target);
        }
    }
    fn start_route_cycle(
        &mut self,
        entity: SlotHandle,
        house: HouseId,
        resource: TileResourceId,
        target: Option<CellCoord>,
    ) {
        let Some(position) = self.spatial_pose_slot(entity) else {
            return;
        };
        let cell = position.position.cell_floor();
        self.gather.put(
            Task {
                owner: entity,
                house,
                resource,
                mine: target,
                excluded: None,
                depot: None,
                depot_anchor: None,
                depot_template: None,
                failed_depot: None,
                failed_destination: None,
                prefer_other_depot: false,
                destination: None,
                issued: None,
                returning: false,
                last_cell: cell,
                progress_frame: self.frame,
                search_origin: cell,
                cursor: 0,
                subcursor: 0,
                best: None,
                best_anchor: None,
                best_template: None,
            },
            self.frame.saturating_add(1),
        );
    }
    pub(super) fn advance_gather<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let mut gather = std::mem::take(&mut self.gather);
        gather.diagnostic = None;
        let mut budget = WORK_PER_FRAME;
        let mut signals = Vec::new();
        for _ in 0..TASKS_PER_FRAME {
            if budget == 0 {
                break;
            }
            let Some(deadline) = gather.deadlines.pop_due(self.frame) else {
                break;
            };
            let Some(mut task) = gather
                .tasks
                .get_mut(deadline.owner.slot as usize)
                .and_then(Option::take)
            else {
                continue;
            };
            if task.owner != deadline.owner
                || !self.is_alive_slot(task.owner)
                || self.owner_slot(task.owner) != Some(task.house)
                || self.spatial_pose_slot(task.owner).is_none()
            {
                continue;
            }
            let Some(template) = self.template_slot(task.owner) else {
                continue;
            };
            let Some(cycle) = self.rules.templates()[template.0 as usize]
                .route_cycle
                .as_ref()
            else {
                continue;
            };
            let Some(index) = cycle.resources.iter().position(|id| *id == task.resource) else {
                continue;
            };
            let Some(&counter) = cycle.counters.get(index) else {
                continue;
            };
            let Some(value) = self.counter_slot(SlotTarget::Entity(task.owner), counter) else {
                continue;
            };
            let counter_def = &self.rules.counters()[counter.0 as usize];
            let has_any = cycle.counters.iter().any(|&id| {
                self.counter_slot(SlotTarget::Entity(task.owner), id)
                    .is_some_and(|v| v > self.rules.counters()[id.0 as usize].min)
            });
            let period = cycle.period;
            let depot_filter = cycle.depot_filter;
            let filter_work = depot_filter
                .and_then(|id| gather.filter_costs.get(id.0 as usize))
                .copied()
                .unwrap_or(0);
            let signal = cycle.signal;
            let full = value >= counter_def.max;
            let mut replan = false;
            let mined_out = task.mine.is_some_and(|cell| {
                self.tile_resources
                    .amount(cell, task.resource)
                    .is_none_or(|n| n <= 0)
            });
            if !task.returning && (full || (mined_out && has_any)) {
                task.returning = true;
                task.destination = None;
                task.depot = None;
                task.depot_anchor = None;
                task.depot_template = None;
                task.cursor = 0;
                task.subcursor = 0;
                task.best = None;
                replan = true;
            }
            let current = self
                .spatial_pose_slot(task.owner)
                .unwrap()
                .position
                .cell_floor();
            if current != task.last_cell {
                task.last_cell = current;
                task.progress_frame = self.frame;
            }
            let stalled = self.frame.saturating_sub(task.progress_frame) >= STALLED_FRAMES;
            // One candidate slot plus one footprint cell remain available even
            // when a legal filter consumes its complete atomic allowance.
            let mut work = budget.min(WORK_PER_TASK.max(filter_work.saturating_add(2)));
            let before = work;
            let at_destination = task.returning
                && has_any
                && task.destination == Some(current)
                && task.depot.is_some_and(|depot| {
                    self.spatial_pose_slot(depot)
                        .is_some_and(|pose| Some(pose.position.cell_floor()) == task.depot_anchor)
                        && self.template_slot(depot) == task.depot_template
                });
            let depot_valid = if task.returning && has_any && !at_destination {
                if let Some(depot) = task.depot {
                    match self.valid_depot(task.owner, depot, depot_filter, filter_work, &mut work)
                    {
                        Ok(valid) => valid,
                        Err(()) => {
                            budget -= before - work;
                            gather.diagnostic = Some(self.frame);
                            gather.put(task, self.frame.saturating_add(1));
                            continue;
                        }
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if task.returning {
                if !has_any {
                    task.returning = false;
                    task.search_origin = current;
                    task.failed_depot = None;
                    task.failed_destination = None;
                    task.prefer_other_depot = false;
                    task.depot = None;
                    task.depot_anchor = None;
                    task.depot_template = None;
                    task.destination = None;
                    task.cursor = 0;
                    task.subcursor = 0;
                    task.best = None;
                } else if let (Some(depot), Some(destination)) = (task.depot, task.destination)
                    && at_destination
                {
                    if let Some(signal) = signal {
                        let reserve = filter_work.saturating_add(1);
                        if budget.saturating_sub(before - work) >= reserve {
                            budget -= reserve;
                            signals.push((
                                task.owner,
                                depot,
                                task.house,
                                signal,
                                destination,
                                task.depot_anchor,
                                task.depot_template,
                                depot_filter,
                                filter_work,
                            ));
                        } else {
                            gather.diagnostic = Some(self.frame);
                        }
                    }
                } else {
                    if task.depot.is_some_and(|depot| {
                        !depot_valid
                            || self.spatial_pose_slot(depot).is_none_or(|pose| {
                                Some(pose.position.cell_floor()) != task.depot_anchor
                            })
                            || self.template_slot(depot) != task.depot_template
                    }) {
                        task.destination = None;
                        task.depot = None;
                        task.depot_anchor = None;
                        task.depot_template = None;
                        task.cursor = 0;
                        task.subcursor = 0;
                        task.best = None;
                        replan = true;
                    }
                    if stalled && task.depot.is_some() && task.destination.is_some() {
                        if let (Some(depot), Some(destination)) = (task.depot, task.destination) {
                            task.prefer_other_depot = task.failed_depot.is_none();
                            task.failed_depot = Some(depot);
                            task.failed_destination = Some(destination);
                        }
                        task.destination = None;
                        task.depot = None;
                        task.depot_anchor = None;
                        task.depot_template = None;
                        task.cursor = 0;
                        task.subcursor = 0;
                        task.best = None;
                        task.progress_frame = self.frame;
                        replan = true;
                    }
                    if task.destination.is_none() {
                        self.choose_depot(&mut task, depot_filter, filter_work, &mut work);
                    }
                    if let Some(cell) = task.destination
                        && (replan || task.issued != Some(cell))
                    {
                        self.issue_movement(task.house, &[task.owner], &[cell], false, false);
                        task.issued = Some(cell);
                        task.progress_frame = self.frame;
                    }
                }
            } else {
                if mined_out {
                    task.excluded = task.mine;
                    task.mine = None;
                    task.search_origin = current;
                    task.cursor = 0;
                    task.subcursor = 0;
                    task.best = None;
                    task.progress_frame = self.frame;
                    replan = true;
                } else if stalled && current != task.mine.unwrap_or(current) {
                    // Explicit targets have not advanced the ring yet. For a
                    // discovered target, resume just after it instead of
                    // alternating forever between two unreachable cells.
                    if task.cursor == 0 && task.subcursor == 0 {
                        task.excluded = task.mine;
                        task.search_origin = current;
                    }
                    task.mine = None;
                    task.best = None;
                    task.progress_frame = self.frame;
                    replan = true;
                }
                if task.mine.is_none() {
                    self.choose_resource(&mut task, &mut work);
                }
                if let Some(cell) = task.mine
                    && current != cell
                    && (replan || task.issued != Some(cell))
                {
                    self.issue_movement(task.house, &[task.owner], &[cell], false, false);
                    task.issued = Some(cell);
                    task.progress_frame = self.frame;
                }
            }
            budget -= before - work;
            gather.put(task, self.frame.saturating_add(period));
        }
        if gather
            .deadlines
            .head()
            .is_some_and(|deadline| deadline.due <= self.frame)
        {
            gather.diagnostic = Some(self.frame);
        }
        self.gather = gather;
        for (entity, depot, house, signal, destination, anchor, template, filter, filter_work) in
            signals
        {
            if *frame_fused {
                break;
            }
            if !self.is_alive_slot(entity)
                || self.owner_slot(entity) != Some(house)
                || self
                    .spatial_pose_slot(entity)
                    .is_none_or(|pose| pose.position.cell_floor() != destination)
                || self
                    .spatial_pose_slot(depot)
                    .is_none_or(|pose| Some(pose.position.cell_floor()) != anchor)
                || self.template_slot(depot) != template
            {
                self.invalidate_route_depot(entity, depot, destination);
                continue;
            }
            let mut reserved = filter_work;
            match self.valid_depot(entity, depot, filter, filter_work, &mut reserved) {
                Ok(true) => {}
                Ok(false) => {
                    self.invalidate_route_depot(entity, depot, destination);
                    continue;
                }
                Err(()) => {
                    self.gather.diagnostic = Some(self.frame);
                    continue;
                }
            }
            self.dispatch_tile_signal::<TRACE>(
                entity,
                Some(depot),
                Some(house),
                signal,
                frame_derived,
                frame_fused,
            );
        }
    }
    fn invalidate_route_depot(
        &mut self,
        owner: SlotHandle,
        depot: SlotHandle,
        destination: CellCoord,
    ) {
        let Some(task) = self
            .gather
            .tasks
            .get_mut(owner.slot as usize)
            .and_then(Option::as_mut)
        else {
            return;
        };
        if task.owner != owner || task.depot != Some(depot) || task.destination != Some(destination)
        {
            return;
        }
        task.depot = None;
        task.depot_anchor = None;
        task.depot_template = None;
        task.destination = None;
        task.cursor = 0;
        task.subcursor = 0;
        task.best = None;
    }
    fn valid_depot(
        &self,
        worker: SlotHandle,
        depot: SlotHandle,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
    ) -> Result<bool, ()> {
        if !self.is_alive_slot(depot)
            || self.owner_slot(worker) != self.owner_slot(depot)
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
    fn choose_depot(
        &self,
        task: &mut Task,
        filter: Option<FilterId>,
        cost: usize,
        work: &mut usize,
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
            match self.valid_depot(task.owner, depot, filter, cost, work) {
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
                if !self
                    .movement
                    .cell_available_to(self.map.as_deref(), cell, task.owner)
                {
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
    fn choose_resource(&self, task: &mut Task, work: &mut usize) {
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
                || !self.movement.cell_available_to(Some(map), cell, task.owner)
                || self
                    .tile_resources
                    .amount(cell, task.resource)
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
