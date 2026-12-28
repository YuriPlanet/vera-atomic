// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, deterministic preflight for simultaneous topology changes.
use super::lease::LeaseTransaction;
use super::preview::{BlueprintPreview, BlueprintPreviewCell, BlueprintPreviewError};
use super::*;

pub(crate) const MAX_TOPOLOGY_OPS: usize = 4096;
pub(crate) const MAX_TOPOLOGY_WORK: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopologyPreflightError {
    Invalid,
    Budget,
}

type Result<T> = std::result::Result<T, TopologyPreflightError>;

struct ExitPlacement {
    pose: SpatialPose,
    cells: Vec<CellCoord>,
    lease: Option<movement::CellLease>,
}

struct Work<'a> {
    remaining: &'a mut usize,
    spent: usize,
}
impl Work<'_> {
    fn charge(&mut self, amount: usize) -> Result<()> {
        if amount > *self.remaining || amount > MAX_TOPOLOGY_WORK - self.spent {
            return Err(TopologyPreflightError::Budget);
        }
        *self.remaining -= amount;
        self.spent += amount;
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Capacity {
    host: SlotHandle,
    remaining: usize,
    sling_used: usize,
}

const MAX_TOPOLOGY_DEPTH: usize = engine_schema::EntityDef::MAX_CONTAINER_DEPTH as usize;

// Slots are bounded by MAX_ENTITIES; no host list is scanned more than once.
struct Capacities(Vec<Option<Box<[Option<Capacity>; 256]>>>);
impl Capacities {
    fn new(slot_count: usize) -> Self {
        Self((0..slot_count.div_ceil(256)).map(|_| None).collect())
    }
    fn admit(
        &mut self,
        sim: &Sim,
        host: SlotHandle,
        child: SlotHandle,
        work: &mut Work<'_>,
    ) -> Result<()> {
        let slot = host.slot as usize;
        let page = self.0[slot / 256].get_or_insert_with(|| Box::new([None; 256]));
        let entry = &mut page[slot % 256];
        let def = &sim.rules.templates()[sim.entities.templates[slot].0 as usize];
        if entry.is_none() {
            work.charge(sim.container_children(host).len())?;
            let remaining = sim
                .remaining_cargo(host, def)
                .ok_or(TopologyPreflightError::Invalid)?;
            *entry = Some(Capacity {
                host,
                remaining,
                sling_used: sim.attachment_children(host).len(),
            });
        }
        let capacity = entry.as_mut().expect("capacity initialized");
        if capacity.host != host {
            return Err(TopologyPreflightError::Invalid);
        }
        let cost = sim
            .cargo_cost(child, def)
            .ok_or(TopologyPreflightError::Invalid)?;
        capacity.remaining = capacity
            .remaining
            .checked_sub(cost)
            .ok_or(TopologyPreflightError::Invalid)?;
        Ok(())
    }

    fn admit_sling(&mut self, sim: &Sim, host: SlotHandle, work: &mut Work<'_>) -> Result<()> {
        let def = &sim.rules.templates()[sim.entities.templates[host.slot as usize].0 as usize];
        let Some(sling) = &def.sling else {
            return Ok(());
        };
        let slot = host.slot as usize;
        let page = self.0[slot / 256].get_or_insert_with(|| Box::new([None; 256]));
        let entry = &mut page[slot % 256];
        if entry.is_none() {
            work.charge(sim.attachment_children(host).len())?;
            let remaining = sim.remaining_cargo(host, def).unwrap_or(0);
            *entry = Some(Capacity {
                host,
                remaining,
                sling_used: sim.attachment_children(host).len(),
            });
        }
        let capacity = entry.as_mut().expect("capacity initialized");
        if capacity.host != host || capacity.sling_used >= usize::from(sling.capacity) {
            return Err(TopologyPreflightError::Invalid);
        }
        capacity.sling_used += 1;
        Ok(())
    }
}

impl Sim {
    /// Preview a hypothetical anchor without changing the blueprint or world.
    /// Confirmation revalidates against the current authoritative world.
    pub fn preview_blueprint_at(
        &self,
        observer: HouseId,
        entity: EntityId,
        anchor: CellCoord,
    ) -> std::result::Result<BlueprintPreview, BlueprintPreviewError> {
        let mut remaining = MAX_TOPOLOGY_WORK;
        self.preview_blueprint_at_bounded(observer, entity, anchor, &mut remaining)
    }

    pub fn preview_blueprint_at_bounded(
        &self,
        observer: HouseId,
        entity: EntityId,
        anchor: CellCoord,
        remaining: &mut usize,
    ) -> std::result::Result<BlueprintPreview, BlueprintPreviewError> {
        use BlueprintPreviewError as E;
        let entity = self
            .ui_owned(observer, entity)
            .map_err(|error| match error {
                crate::UiObservationError::InvalidHouse => E::InvalidHouse,
                crate::UiObservationError::InvalidEntity => E::InvalidEntity,
                crate::UiObservationError::NotOwner => E::NotOwner,
                _ => E::InvalidEntity,
            })?;
        let state = self.topology_state(entity);
        if !state.blueprint || state.parent.is_some() || self.spatial_pose_slot(entity).is_none() {
            return Err(E::NotBlueprint);
        }
        if self.map.is_none() {
            return Err(E::NoMap);
        }
        let mut work = Work {
            remaining,
            spent: 0,
        };
        // The existing single-operation preflight charges four units first.
        work.charge(4).map_err(|_| E::BudgetExceeded)?;
        let cells = self
            .preflight_footprint(entity, anchor, &mut work)
            .map_err(|_| E::BudgetExceeded)?
            .ok_or(E::CoordinateOverflow)?;
        let within = self
            .placement_reachable(entity, &cells, &mut work)
            .map_err(|_| E::BudgetExceeded)?;
        let adjacent = self
            .placement_adjacent(entity, &cells, &mut work)
            .map_err(|_| E::BudgetExceeded)?;
        let cells: Vec<_> = cells
            .into_iter()
            .map(|cell| BlueprintPreviewCell {
                cell,
                available: within && adjacent && self.preflight_cell_available(entity, cell),
            })
            .collect();
        let valid = cells.iter().all(|cell| cell.available);
        Ok(BlueprintPreview {
            anchor,
            cells,
            valid,
        })
    }

    /// Authority-side check; access policy belongs to the bound effect selector.
    pub(crate) fn check_place_at_bounded(
        &self,
        entity: SlotHandle,
        anchor: CellCoord,
        remaining: &mut usize,
    ) -> Result<Option<Vec<CellCoord>>> {
        if !self.is_alive_slot(entity)
            || !self.topology_state(entity).blueprint
            || self.topology_state(entity).parent.is_some()
            || self.spatial_pose_slot(entity).is_none()
            || self.map.is_none()
        {
            return Err(TopologyPreflightError::Invalid);
        }
        let mut work = Work {
            remaining,
            spent: 0,
        };
        work.charge(4)?;
        let Some(cells) = self.preflight_footprint(entity, anchor, &mut work)? else {
            return Ok(None);
        };
        if self.placement_reachable(entity, &cells, &mut work)?
            && self.placement_adjacent(entity, &cells, &mut work)?
            && cells
                .iter()
                .all(|&cell| self.preflight_cell_available(entity, cell))
        {
            Ok(Some(cells))
        } else {
            Ok(None)
        }
    }

    /// Test helper for a standalone topology bucket.
    #[cfg(test)]
    pub(crate) fn prepare_topology(&self, ops: &[TopologyOp]) -> Option<Vec<PreparedTopology>> {
        let mut work = MAX_TOPOLOGY_WORK;
        self.prepare_topology_bounded(ops, &mut work).ok()
    }

    /// Charges work before each bounded operation, without mutating simulation state.
    #[cfg(test)]
    pub(crate) fn prepare_topology_bounded(
        &self,
        ops: &[TopologyOp],
        remaining: &mut usize,
    ) -> Result<Vec<PreparedTopology>> {
        self.prepare_topology_bounded_with_claims(ops, remaining, &[], &[])
    }

    pub(crate) fn prepare_topology_bounded_with_claims(
        &self,
        ops: &[TopologyOp],
        remaining: &mut usize,
        held: &[(movement::CellLease, movement::GroundAccess)],
        surface_changes: &[(engine_schema::SurfaceSpanId, bool)],
    ) -> Result<Vec<PreparedTopology>> {
        let mut work = Work {
            remaining,
            spent: 0,
        };
        if ops.len() > MAX_TOPOLOGY_OPS {
            return Err(TopologyPreflightError::Budget);
        }
        let log = usize::BITS as usize - (ops.len().max(2) - 1).leading_zeros() as usize;
        work.charge(ops.len() * (2 * log + 2))?;
        let mut sorted = ops.to_vec();
        sorted.sort_unstable_by_key(|op| op.entity());
        if sorted
            .windows(2)
            .any(|pair| pair[0].entity() == pair[1].entity())
        {
            return Err(TopologyPreflightError::Invalid);
        }
        let mut order: Vec<usize> = (0..sorted.len()).collect();
        order.sort_unstable_by_key(|&index| {
            let priority = match sorted[index] {
                TopologyOp::Detach { .. } => 0,
                _ => 1,
            };
            (priority, sorted[index].entity())
        });
        let mut reserved = LeaseTransaction::new(self, &[]);
        work.charge(held.len())?;
        for &(lease, access) in held {
            if !reserved.claim_exact(lease, access) {
                reserved.block_whole(lease.node());
            }
        }
        let mut capacity = Capacities::new(self.entities.live.len());
        let mut out = Vec::with_capacity(sorted.len());
        for &index in &order {
            let op = sorted[index];
            let entity = op.entity();
            if !self.is_alive_slot(entity)
                || self.in_transit(entity)
                || (self.entities.surfaces[entity.slot as usize] != 0
                    && !matches!(
                        op,
                        TopologyOp::Enter { .. }
                            | TopologyOp::Exit { .. }
                            | TopologyOp::Release { .. }
                            | TopologyOp::Detach { .. }
                    ))
                || self
                    .entities
                    .vector_bodies
                    .get(entity.slot)
                    .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
            {
                return Err(TopologyPreflightError::Invalid);
            }
            let state = self.topology_state(entity);
            let (pose, cells, lease) = match op {
                TopologyOp::Enter { host, .. } | TopologyOp::Attach { host, .. } => {
                    let bindable = if matches!(op, TopologyOp::Enter { .. }) {
                        self.can_bind_container_host(entity, host)
                    } else {
                        self.can_bind_attach_host(entity, host)
                    };
                    if !bindable || sorted.binary_search_by_key(&host, |op| op.entity()).is_ok() {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    match op {
                        TopologyOp::Enter { .. } => {
                            capacity.admit(self, host, entity, &mut work)?;
                            (None, Vec::new(), None)
                        }
                        TopologyOp::Attach { .. } => {
                            capacity.admit_sling(self, host, &mut work)?;
                            (
                                Some(
                                    self.attachment_pose(entity, host)
                                        .ok_or(TopologyPreflightError::Invalid)?,
                                ),
                                Vec::new(),
                                None,
                            )
                        }
                        _ => unreachable!(),
                    }
                }
                TopologyOp::Release { offset, .. } => {
                    let Some(Parent::Container(host)) = state.parent else {
                        return Err(TopologyPreflightError::Invalid);
                    };
                    let Some(mut pose) = self
                        .spatial_pose_slot(host)
                        .filter(|p| p.layer == Layer::Air)
                    else {
                        continue;
                    };
                    let Some(body) = self.entities.vector_bodies.get(host.slot) else {
                        continue;
                    };
                    let facing = body.motion.facing;
                    let delta = if self.container_children(host).len().is_multiple_of(2) {
                        -offset
                    } else {
                        offset
                    };
                    let shift = |axis: i64| ((i128::from(axis) * i128::from(delta)) >> 32) as i64;
                    pose.position.x = SimFixed::from_bits(
                        pose.position.x.to_bits().saturating_sub(shift(facing.y)),
                    );
                    pose.position.y = SimFixed::from_bits(
                        pose.position.y.to_bits().saturating_add(shift(facing.x)),
                    );
                    let at = pose.position.cell_floor();
                    if self
                        .landing_cell(entity, at, 0, Some(pose.z), None)
                        .is_none_or(|land| land.pose.z >= pose.z)
                    {
                        continue;
                    }
                    (Some(pose), Vec::new(), None)
                }
                TopologyOp::Exit { stay, .. } | TopologyOp::Detach { stay, .. } => {
                    let host = match (op, state.parent) {
                        (TopologyOp::Exit { .. }, Some(Parent::Container(host)))
                        | (TopologyOp::Detach { .. }, Some(Parent::Attachment(host))) => host,
                        _ => return Err(TopologyPreflightError::Invalid),
                    };
                    let Some(ExitPlacement { pose, cells, lease }) = self.preflight_exit(
                        entity,
                        host,
                        &mut reserved,
                        &mut work,
                        surface_changes,
                    )?
                    else {
                        if stay {
                            continue;
                        }
                        return Err(TopologyPreflightError::Invalid);
                    };
                    (Some(pose), cells, lease)
                }
                TopologyOp::Place { .. } => {
                    if !state.blueprint || state.parent.is_some() {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    let pose = self
                        .spatial_pose_slot(entity)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let (cells, lease) = self
                        .preflight_cells(
                            entity,
                            pose.position.cell_floor(),
                            &mut reserved,
                            &mut work,
                        )?
                        .ok_or(TopologyPreflightError::Invalid)?;
                    (Some(pose), cells, lease)
                }
                TopologyOp::PlaceAt { cell, .. } => {
                    if !state.blueprint || state.parent.is_some() {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    let mut pose = self
                        .spatial_pose_slot(entity)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let (cells, lease) = self
                        .preflight_cells(entity, cell, &mut reserved, &mut work)?
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let position = Position {
                        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
                        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
                    };
                    pose.z = self
                        .terrain_z(position)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    pose.position = position;
                    (Some(pose), cells, lease)
                }
            };
            out.push(PreparedTopology {
                op,
                pose,
                cells,
                lease,
            });
        }
        Ok(out)
    }

    fn preflight_cells(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        reserved: &mut LeaseTransaction<'_>,
        work: &mut Work<'_>,
    ) -> Result<Option<(Vec<CellCoord>, Option<movement::CellLease>)>> {
        let Some(cells) = self.preflight_footprint(entity, center, work)? else {
            return Ok(None);
        };
        let template = self.entities.templates[entity.slot as usize];
        let blueprint = self.topology_state(entity).blueprint;
        if blueprint
            && (!self.placement_reachable(entity, &cells, work)?
                || !self.placement_adjacent(entity, &cells, work)?)
        {
            return Ok(None);
        }
        let nonexclusive = self.nonexclusive_entity(entity);
        if cells
            .iter()
            .all(|&cell| self.template_terrain_cell_allows(template, cell, blueprint))
        {
            let lease = if nonexclusive {
                None
            } else {
                let Some(lease) =
                    reserved.claim_cells(&cells, center, self.ground_access(entity), None)
                else {
                    return Ok(None);
                };
                Some(lease)
            };
            Ok(Some((cells, lease)))
        } else {
            Ok(None)
        }
    }

    // Query actual occupied cells, including offsets of non-rectangular providers.
    fn placement_reachable(
        &self,
        entity: SlotHandle,
        cells: &[CellCoord],
        work: &mut Work<'_>,
    ) -> Result<bool> {
        let i = entity.slot as usize;
        let Some((filter, range)) =
            self.rules.templates()[self.entities.templates[i].0 as usize].placement
        else {
            return Ok(true);
        };
        let Some(&start) = cells.first() else {
            return Ok(false);
        };
        let filter = &self.rules.filters[filter.0 as usize];
        let (mut lo, mut hi) = (start, start);
        for c in cells {
            lo.x = lo.x.min(c.x);
            lo.y = lo.y.min(c.y);
            hi.x = hi.x.max(c.x);
            hi.y = hi.y.max(c.y);
        }
        let radius = i32::from(range);
        for y in lo.y.saturating_sub(radius)..=hi.y.saturating_add(radius) {
            for x in lo.x.saturating_sub(radius)..=hi.x.saturating_add(radius) {
                work.charge(1)?;
                if (lo.x..=hi.x).contains(&x) && (lo.y..=hi.y).contains(&y) {
                    continue;
                }
                if let Some(host) = self.movement.occupant(CellCoord { x, y })
                    && self.is_alive_slot(host)
                    && !self.topology_state(host).blueprint
                    && self.entities.health.get(host.slot).is_none_or(|hp| *hp > 0)
                {
                    let available = (*work.remaining).min(MAX_TOPOLOGY_WORK - work.spent);
                    let mut left = available;
                    let accepted = self.target_filter(
                        Some(filter),
                        crate::Event::pair(entity, self.owner_slot(entity), host),
                        entity,
                        host,
                        None,
                        &mut left,
                    );
                    work.charge(available - left)?;
                    if accepted.map_err(|_| TopologyPreflightError::Budget)? {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Require at least one cell in the eight-neighbour ring outside the
    /// footprint to expose one of the declared adjacent surfaces.
    fn placement_adjacent(
        &self,
        entity: SlotHandle,
        cells: &[CellCoord],
        work: &mut Work<'_>,
    ) -> Result<bool> {
        let template = self.entities.templates[entity.slot as usize];
        let Some(mask) = self.rules.templates()[template.0 as usize].footprint_adjacent else {
            return Ok(true);
        };
        let Some(map) = self.map.as_deref() else {
            return Ok(false);
        };
        // A footprint can be sparse. Visit only its real perimeter, even
        // when two occupied cells are far apart.
        let mut occupied = cells.to_vec();
        occupied.sort_unstable_by_key(|c| (c.y, c.x));
        for origin in cells {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if (dx, dy) == (0, 0) {
                        continue;
                    }
                    work.charge(1)?;
                    let (Some(x), Some(y)) = (origin.x.checked_add(dx), origin.y.checked_add(dy))
                    else {
                        continue;
                    };
                    if occupied
                        .binary_search_by_key(&(y, x), |c| (c.y, c.x))
                        .is_ok()
                    {
                        continue;
                    }
                    let node = engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(0),
                        cell: CellCoord { x, y },
                    };
                    if map
                        .surface_cell(node)
                        .is_some_and(|t| t.allows_surface(mask.0))
                    {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
    fn preflight_footprint(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        work: &mut Work<'_>,
    ) -> Result<Option<Vec<CellCoord>>> {
        let template = self.entities.templates[entity.slot as usize];
        let len = self.rules.templates()[template.0 as usize]
            .footprint
            .len()
            .max(1);
        work.charge(len * 3)?;
        Ok(self.template_cells(template, center))
    }

    fn preflight_cell_available(&self, entity: SlotHandle, cell: CellCoord) -> bool {
        (self.nonexclusive_entity(entity)
            || self.movement.cell_available(self.map.as_deref(), cell))
            && self.template_terrain_cell_allows(
                self.entities.templates[entity.slot as usize],
                cell,
                true,
            )
    }

    pub(crate) fn grounded_pose(&self, entity: SlotHandle) -> Option<SpatialPose> {
        self.spatial_pose_slot(entity).filter(|pose| {
            pose.layer == Layer::Ground
                && self.contact_spatial(entity)
                && self.entities.vector_bodies.get(entity.slot).is_none()
        })
    }

    /// Surface of a grounded host or of a container mounted on a grounded host.
    fn accessible_host_surface(&self, host: SlotHandle) -> Option<u16> {
        if let Some(pose) = self.grounded_pose(host) {
            return Some(pose.surface_id);
        }
        let state = self.topology_state(host);
        let Some(Parent::Attachment(top)) = state.parent else {
            return None;
        };
        let top_pose = self.grounded_pose(top)?;
        let pose = self.spatial_pose_slot(host)?;
        (pose.layer == Layer::Ground
            && pose.surface_id == top_pose.surface_id
            && self.entities.vector_bodies.get(host.slot).is_none())
        .then_some(pose.surface_id)
    }

    fn preflight_exit(
        &self,
        entity: SlotHandle,
        host: SlotHandle,
        reserved: &mut LeaseTransaction<'_>,
        work: &mut Work<'_>,
        surface_changes: &[(engine_schema::SurfaceSpanId, bool)],
    ) -> Result<Option<ExitPlacement>> {
        let effective_enabled = |node: engine_map::SurfaceNode| {
            let mut enabled = self.surface_enabled(node);
            for &(id, value) in surface_changes {
                let section = self.surface_passability.section(id);
                if section.surface == node.surface && section.contains(node.cell) {
                    enabled = value;
                }
            }
            enabled
        };
        let Some(host_pose) = self.grounded_pose(host).or_else(|| {
            let pose = self.spatial_pose_slot(host)?;
            (pose.layer == Layer::Air).then_some(SpatialPose {
                layer: Layer::Ground,
                ..pose
            })
        }) else {
            return Ok(None);
        };
        let origin = host_pose.position.cell_floor();
        let surface = engine_map::SurfaceId(host_pose.surface_id);
        let footprint = &self.rules.templates()
            [self.entities.templates[host.slot as usize].0 as usize]
            .footprint;
        // A multi-cell host visits authored footprint offsets in order; each cell
        // uses the same eight directions as the legacy single-cell search.
        // Duplicate candidates are permitted and each attempt consumes work.
        let offsets = if footprint.len() <= 1 {
            &[(0, 0)][..]
        } else {
            footprint.as_slice()
        };
        for &(fx, fy) in offsets {
            if footprint.len() > 1 {
                work.charge(1)?;
            }
            let (Some(base_x), Some(base_y)) = (origin.x.checked_add(fx), origin.y.checked_add(fy))
            else {
                continue;
            };
            for (dx, dy) in [
                (0, -1),
                (1, 0),
                (0, 1),
                (-1, 0),
                (1, -1),
                (1, 1),
                (-1, 1),
                (-1, -1),
            ] {
                work.charge(1)?;
                let (Some(x), Some(y)) = (base_x.checked_add(dx), base_y.checked_add(dy)) else {
                    continue;
                };
                let cell = CellCoord { x, y };
                let node = engine_map::SurfaceNode { surface, cell };
                let enabled = effective_enabled(node);
                let Some(terrain) = self.landing_terrain_enabled(entity, node, enabled) else {
                    continue;
                };
                let Some(cells) = self.preflight_footprint(entity, cell, work)? else {
                    continue;
                };
                if cells.len() > 1
                    && (surface.0 != 0
                        || cells.iter().any(|&cell| {
                            let node = engine_map::SurfaceNode { surface, cell };
                            let enabled = effective_enabled(node);
                            self.landing_terrain_enabled(entity, node, enabled)
                                .is_none()
                        }))
                {
                    continue;
                }
                let access = self.ground_access(entity);
                let lease = if self.nonexclusive_entity(entity) {
                    None
                } else {
                    let claim = if surface.0 == 0 {
                        reserved.claim_cells(&cells, cell, access, None)
                    } else {
                        reserved.claim_node(node, access, None)
                    };
                    let Some(lease) = claim else { continue };
                    Some(lease)
                };
                let position = lease
                    .and_then(|l| movement::slot_center(l, access.slots))
                    .unwrap_or_else(|| Position::at_cell_center(cell));
                return Ok(Some(ExitPlacement {
                    pose: SpatialPose {
                        position,
                        z: crate::world::entity_view::terrain_height(terrain, position),
                        layer: Layer::Ground,
                        surface_id: surface.0,
                    },
                    cells,
                    lease,
                }));
            }
        }
        Ok(None)
    }
}

mod links;
