// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Installs, advances and settles scheduled route cycles.

use super::{Task, TaskSource};
use crate::movement::ReturnTransfer;
use crate::{CellCoord, EntityId, HouseId, MAX_ENTITIES, Sim, SlotHandle, SlotTarget, TemplateId};
use engine_schema::TileResourceId;

mod entity;
mod observation;
mod search;

const TASKS_PER_FRAME: usize = 256;
const WORK_PER_FRAME: usize = 16_384;
const WORK_PER_TASK: usize = 128;
const STALLED_FRAMES: u64 = 64;

struct RouteSignal {
    entity: SlotHandle,
    endpoint: SlotHandle,
    house: HouseId,
    signal: engine_schema::EventId,
    source: TaskSource,
    returning: bool,
    destination: CellCoord,
    anchor: Option<CellCoord>,
    template: Option<TemplateId>,
    filter: Option<engine_schema::FilterId>,
    filter_work: usize,
}

impl Sim {
    pub(crate) fn mount_route_cycle(&mut self, entity: SlotHandle, template: TemplateId) {
        if self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
            .is_some_and(|route| route.starts.on_spawn)
        {
            self.begin_configured_route(entity, template);
        }
    }

    pub(crate) fn begin_configured_route(&mut self, entity: SlotHandle, template: TemplateId) {
        let cycle = self.rules.templates()[template.0 as usize]
            .route_cycle
            .as_ref()
            .expect("eligible route");
        let source = match &cycle.source {
            engine_schema::RouteCycleSource::TileResources(resources) => {
                let Some(&resource) = resources.first() else {
                    return;
                };
                TaskSource::Resource(resource)
            }
            engine_schema::RouteCycleSource::EntityFilter { .. } => TaskSource::Entity,
        };
        let Some(house) = self.owner_slot(entity) else {
            return;
        };
        self.start_route_cycle(entity, house, source, None);
    }
    pub(crate) fn cancel_gather(&mut self, entities: &[SlotHandle]) {
        for &entity in entities {
            self.gather.remove(entity);
        }
    }
    pub(crate) fn scheduled_pickup(&self, actor: SlotHandle, resource: TileResourceId) -> bool {
        self.template_slot(actor)
            .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
            .is_some_and(|cycle| {
                cycle.load_ticks != 0
                    && matches!(&cycle.source, engine_schema::RouteCycleSource::TileResources(ids) if ids.contains(&resource))
            })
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
    pub(crate) fn issue_gather(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        resource: TileResourceId,
        target: Option<CellCoord>,
    ) {
        if entities.is_empty() || entities.len() > MAX_ENTITIES {
            return;
        }
        if self.fog.is_some()
            && target.is_some_and(|cell| self.fog_at(house, cell) != Some(crate::FogCell::Visible))
        {
            return;
        }
        for &entity in entities {
            if !self.is_alive_slot(entity)
                || self
                    .entities
                    .vector_bodies
                    .get(entity.slot)
                    .is_some_and(|body| {
                        body.phase == crate::vector_body::MotionPhase::Body
                            && matches!(body.guidance, crate::vector_body::VectorGuidance::Inertial)
                    })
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
            let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten() else {
                continue;
            };

            if !matches!(&cycle.source, engine_schema::RouteCycleSource::TileResources(resources) if resources.contains(&resource))
            {
                continue;
            }
            if let Some(anchor) = target
                && let Some(depot) = self.movement.occupant(anchor)
                && self.try_direct_delivery(entity, house, depot, anchor, resource)
            {
                self.note_orders(&[entity]);
                continue;
            }
            let locomotor = self.rules.locomotors.get(locomotor.0 as usize);
            let surfaces = locomotor.map_or(1, |locomotor| locomotor.surfaces.0);
            if target.is_some_and(|cell| {
                self.tile_resources
                    .amount(cell, resource)
                    .is_none_or(|n| n <= 0)
                    || self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(cell))
                        .is_none_or(|terrain| {
                            !terrain.allows_surface(surfaces)
                                || locomotor.is_some_and(|locomotor| {
                                    locomotor.mode == Some(engine_schema::LocomotorMode::Ground)
                                        && locomotor.speed_by_land[usize::from(terrain.land_type)]
                                            == 0
                                })
                        })
            }) {
                continue;
            }
            // Stop clears old move/combat intents while preserving the already
            // reserved half-step; it must precede installation of this task.
            self.note_orders(&[entity]);
            self.issue_stop(house, &[entity]);
            self.start_route_cycle(entity, house, TaskSource::Resource(resource), target);
        }
    }
    fn start_route_cycle(
        &mut self,
        entity: SlotHandle,
        house: HouseId,
        source: TaskSource,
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
                source,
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
                service_since: None,
                last_cell: cell,
                last_progress_position: (
                    position.position.x.to_bits(),
                    position.position.y.to_bits(),
                ),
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
    pub(crate) fn advance_gather<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let mut gather = std::mem::take(&mut self.gather);
        gather.diagnostic = None;
        let mut budget = WORK_PER_FRAME;
        let mut room = Vec::new();
        let mut signals = Vec::new();
        let mut pickups = Vec::new();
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
            if task.source == TaskSource::Entity {
                self.advance_entity_route(&mut gather, task, &mut budget, &mut signals);
                continue;
            }
            let TaskSource::Resource(resource) = task.source else {
                unreachable!()
            };
            let engine_schema::RouteCycleSource::TileResources(resources) = &cycle.source else {
                continue;
            };
            let Some(index) = resources.iter().position(|id| *id == resource) else {
                continue;
            };
            let Some(&counter) = cycle.counters.get(index) else {
                continue;
            };
            let Some(value) = self.counter_slot(SlotTarget::Entity(task.owner), counter) else {
                continue;
            };
            let counter_def = &self.rules.counters()[counter.0 as usize];
            let has_any = self.route_carries_load(task.owner, &cycle.counters);
            let period = cycle.period;
            let depot_filter = Some(cycle.depot.filter);
            let filter_work = depot_filter
                .and_then(|id| gather.filter_costs.get(id.0 as usize))
                .copied()
                .unwrap_or(0);
            let signal = cycle.signal;
            let return_empty = cycle.depot.return_empty;
            let mut recalled = false;
            if return_empty {
                let Some(source) = cycle
                    .depot
                    .link
                    .and_then(|id| self.active_link_source(task.owner, id))
                    .filter(|source| self.owner_slot(*source) == Some(task.house))
                else {
                    // An orphaned assignment never silently becomes a free harvester.
                    continue;
                };
                recalled = cycle
                    .depot
                    .recall_tag
                    .is_some_and(|id| self.has_tag_slot(SlotTarget::Entity(source), id));
            }
            let full = value >= counter_def.max
                || self
                    .route_cargo_space(SlotTarget::Entity(task.owner), counter, None, 1, |_| None)
                    == 0;
            let mut replan = false;
            let mined_out = task.mine.is_some_and(|cell| {
                self.tile_resources
                    .amount(cell, resource)
                    .is_none_or(|n| n <= 0)
            });
            if !task.returning
                && (recalled || full || (mined_out && has_any && cycle.continue_radius == 0))
            {
                task.service_since = None;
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
            let position = self.spatial_pose_slot(task.owner).unwrap().position;
            let current = position.cell_floor();
            let progress_position = (position.x.to_bits(), position.y.to_bits());
            if progress_position != task.last_progress_position {
                task.last_progress_position = progress_position;
                task.progress_frame = self.frame;
            }
            if current != task.last_cell {
                task.service_since = None;
                task.last_cell = current;
            }
            let stalled = self.frame.saturating_sub(task.progress_frame) >= STALLED_FRAMES;
            // One candidate slot plus one footprint cell remain available even
            // when a legal filter consumes its complete atomic allowance.
            let mut work = budget.min(WORK_PER_TASK.max(filter_work.saturating_add(2)));
            let before = work;
            let carrying_or_recalled = has_any || return_empty;
            let at_destination = task.returning
                && carrying_or_recalled
                && task.destination == Some(current)
                && task.depot.is_some_and(|depot| {
                    self.spatial_pose_slot(depot)
                        .is_some_and(|pose| Some(pose.position.cell_floor()) == task.depot_anchor)
                        && self.template_slot(depot) == task.depot_template
                });
            if task.returning
                && has_any
                && !recalled
                && let Ok(at) = gather.retained.binary_search_by_key(&template, |p| p.0)
                && !self.delivery_has_room(task.house, gather.retained[at].1, &mut room)
            {
                // Wait off the docking cell. Release the claim and re-evaluate
                // against the live depot set after capacity becomes available.
                if at_destination && cycle.dock.is_some() {
                    self.clear_route_dock(&task, current);
                }
                task.service_since = None;
                task.depot = None;
                task.destination = None;
                task.issued = None;
                task.best = None;
                task.cursor = 0;
                task.subcursor = 0;
                gather.put(task, self.frame.saturating_add(period));
                continue;
            }
            let depot_valid = if task.returning
                && carrying_or_recalled
                && (!at_destination || cycle.unload_ticks > 0)
            {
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
                if !carrying_or_recalled {
                    task.service_since = None;
                    task.returning = false;
                    task.issued = None;
                    if cycle.starts.rescan_after_unload {
                        task.mine = None;
                        task.excluded = None;
                    }
                    if cycle.dock.is_some() && task.destination == Some(current) {
                        self.clear_route_dock(&task, current);
                    }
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
                    && (cycle.unload_ticks == 0 || depot_valid)
                {
                    let unload_ticks = cycle.unload_ticks;
                    if let Some(vector) = cycle.dock.as_ref().and_then(|dock| dock.reverse)
                        && !self.align_for_service(task.owner, vector)
                    {
                        budget -= before - work;
                        task.service_since = None;
                        gather.put(task, self.frame.saturating_add(1));
                        continue;
                    }
                    let since = *task.service_since.get_or_insert(self.frame);
                    if self.frame.saturating_sub(since) >= unload_ticks
                        && let Some(signal) = signal
                    {
                        let reserve = filter_work.saturating_add(1);
                        if budget.saturating_sub(before - work) >= reserve {
                            budget -= reserve;
                            signals.push(RouteSignal {
                                entity: task.owner,
                                endpoint: depot,
                                house: task.house,
                                signal,
                                source: task.source,
                                returning: true,
                                destination,
                                anchor: task.depot_anchor,
                                template: task.depot_template,
                                filter: depot_filter,
                                filter_work,
                            });
                        } else {
                            gather.diagnostic = Some(self.frame);
                        }
                    }
                } else {
                    task.service_since = None;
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
                    let verified = task.destination.is_some() && depot_valid;
                    if task.destination.is_none() {
                        self.choose_depot(&mut task, depot_filter, filter_work, &mut work);
                    }
                    if let Some(cell) = task.destination
                        && let Some(controller) = cycle.return_motion
                        && current != cell
                        && u64::from(current.x.abs_diff(cell.x))
                            .pow(2)
                            .saturating_add(u64::from(current.y.abs_diff(cell.y)).pow(2))
                            <= u64::from(cycle.transfer_range).pow(2)
                    {
                        // A newly selected depot may have been scored on an earlier frame.
                        if verified {
                            match self.return_transfer(task.owner, cell, controller) {
                                ReturnTransfer::Done | ReturnTransfer::Waiting => {
                                    task.issued = Some(cell);
                                    task.progress_frame = self.frame;
                                }
                                ReturnTransfer::Failed => {
                                    task.destination = None;
                                    task.depot = None;
                                    task.issued = None;
                                }
                            }
                        }
                    } else if let Some(cell) = task.destination
                        && (replan || task.issued != Some(cell))
                    {
                        self.issue_movement(task.house, &[task.owner], &[cell], false, false);
                        task.issued = Some(cell);
                        task.progress_frame = self.frame;
                    }
                }
            } else {
                if mined_out {
                    task.service_since = None;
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
                    let continuing = has_any && cycle.continue_radius != 0;
                    let radius = if continuing {
                        Some(cycle.continue_radius)
                    } else {
                        cycle.starts.search_radius
                    };
                    let alternatives = if cycle.mix_resources {
                        resources.as_slice()
                    } else {
                        &[]
                    };
                    if !self.choose_resource(&mut task, &mut work, radius, alternatives)
                        && (continuing || return_empty)
                    {
                        task.returning = true;
                        task.issued = None;
                        task.service_since = None;
                    }
                }
                if task.mine == Some(current)
                    && cycle.load_ticks > 0
                    && task.source == TaskSource::Resource(resource)
                {
                    let since = *task.service_since.get_or_insert(self.frame);
                    if self.frame.saturating_sub(since) >= cycle.load_ticks
                        && let Some(pulse) = self.rules.tile_resources[resource.0 as usize].pulse
                    {
                        pickups.push((task.owner, task.house, current, resource, pulse));
                        task.service_since = Some(self.frame);
                    }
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
        for (owner, house, cell, resource, pulse) in pickups {
            if *frame_fused {
                break;
            }
            if self.owner_slot(owner) == Some(house)
                && self
                    .gather
                    .tasks
                    .get(owner.slot as usize)
                    .and_then(Option::as_ref)
                    .is_some_and(|task| {
                        task.owner == owner
                            && !task.returning
                            && task.mine == Some(cell)
                            && task.source == TaskSource::Resource(resource)
                    })
                && self.spatial_pose_slot(owner).is_some_and(|pose| {
                    pose.layer == crate::Layer::Ground
                        && pose.surface_id == 0
                        && pose.position.cell_floor() == cell
                })
                && self
                    .tile_resources
                    .amount(cell, resource)
                    .is_some_and(|amount| amount > 0)
            {
                self.dispatch_tile_signal::<TRACE>(
                    owner,
                    None,
                    None,
                    pulse,
                    frame_derived,
                    frame_fused,
                );
            }
        }
        for RouteSignal {
            entity,
            endpoint: depot,
            house,
            signal,
            source,
            returning,
            destination,
            anchor,
            template,
            filter,
            filter_work,
        } in signals
        {
            if *frame_fused {
                break;
            }
            let task_valid = self
                .gather
                .tasks
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .is_some_and(|task| {
                    task.owner == entity
                        && task.house == house
                        && task.source == source
                        && task.returning == returning
                        && task.depot == Some(depot)
                        && task.destination == Some(destination)
                        && task.depot_anchor == anchor
                        && task.depot_template == template
                });
            if !task_valid
                || self
                    .entities
                    .vector_bodies
                    .get(entity.slot)
                    .is_some_and(|body| {
                        body.phase == crate::vector_body::MotionPhase::Body
                            && matches!(body.guidance, crate::vector_body::VectorGuidance::Inertial)
                    })
            {
                continue;
            }
            if source == TaskSource::Entity {
                let eligible = self
                    .template_slot(entity)
                    .and_then(|id| self.rules.templates()[id.0 as usize].route_cycle.as_ref())
                    .and_then(|cycle| cycle.counters.first())
                    .and_then(|&counter| {
                        let def = &self.rules.counters()[counter.0 as usize];
                        self.counter_slot(SlotTarget::Entity(entity), counter)
                            .map(|value| {
                                if returning {
                                    value > def.min
                                } else {
                                    value < def.max
                                }
                            })
                    })
                    .unwrap_or(false);
                if !eligible {
                    continue;
                }
            }
            let position_valid = if source == TaskSource::Entity {
                match self.route_at_destination(entity, destination, &mut budget) {
                    Ok(value) => value,
                    Err(()) => {
                        self.gather.diagnostic = Some(self.frame);
                        continue;
                    }
                }
            } else {
                self.spatial_pose_slot(entity).is_some_and(|pose| {
                    pose.layer == crate::Layer::Ground
                        && pose.surface_id == 0
                        && pose.position.cell_floor() == destination
                })
            };
            if !self.is_alive_slot(entity)
                || self.owner_slot(entity) != Some(house)
                || !position_valid
                || self
                    .spatial_pose_slot(depot)
                    .is_none_or(|pose| Some(pose.position.cell_floor()) != anchor)
                || self.template_slot(depot) != template
            {
                self.invalidate_route_depot(entity, depot, destination);
                continue;
            }
            let mut reserved = filter_work;
            match self.valid_endpoint(
                entity,
                depot,
                filter,
                filter_work,
                &mut reserved,
                source != TaskSource::Entity || returning,
            ) {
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
        task.service_since = None;
        task.depot = None;
        task.depot_anchor = None;
        task.depot_template = None;
        task.destination = None;
        task.cursor = 0;
        task.subcursor = 0;
        task.best = None;
    }
}
