// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, generation-checked relationships and atomic spatial placement.
use super::*;

mod commit;
pub(crate) mod lease;
pub(crate) mod preflight;
pub(crate) mod preview;
mod validation;
mod zone;
pub(crate) use validation::template_unsupported_field;

/// Check the anchor's required clearance when placing a ground unit.
/// Other footprint cells are checked separately by the terrain predicate.
pub fn template_clearance_allows_cell(
    rules: &Rules,
    template: TemplateId,
    map: &engine_map::StaticMap,
    cell: CellCoord,
) -> bool {
    let Some(def) = rules.templates().get(template.0 as usize) else {
        return false;
    };
    def.locomotor
        .and_then(|id| rules.locomotors.get(id.0 as usize))
        .is_none_or(|profile| {
            profile.nav_clearance <= 1
                || map.clearance(engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell,
                }) >= profile.nav_clearance
        })
}

/// Static spawn/placement test shared by session setup and runtime preflight.
/// The caller must separately validate occupancy and playable bounds.
pub fn template_terrain_allows_cell(
    rules: &Rules,
    template: TemplateId,
    terrain: engine_map::TerrainCell,
    blueprint: bool,
) -> bool {
    let Some(def) = rules.templates().get(template.0 as usize) else {
        return false;
    };
    let locomotor = (!blueprint)
        .then_some(def.locomotor)
        .flatten()
        .and_then(|id| rules.locomotors.get(id.0 as usize));
    if let Some(profile) = locomotor.filter(|profile| movement::is_ground_mode(profile.mode)) {
        movement::terrain_allows(Some(profile), terrain)
    } else if let Some(surfaces) = def.footprint_surfaces {
        terrain.allows_surface(surfaces.0)
    } else {
        terrain.allows_surface(engine_schema::SurfaceMask::GROUND.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parent {
    Container(SlotHandle),
    Attachment(SlotHandle),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TopologyState {
    parent: Option<Parent>,
    blueprint: bool,
    restore_facing: u16,
}

pub(crate) struct TopologyChildren {
    host: SlotHandle,
    children: Vec<SlotHandle>,
    fire_index: u16,
    fire_after: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TopologyOp {
    Enter {
        entity: SlotHandle,
        host: SlotHandle,
    },
    Release {
        entity: SlotHandle,
        profile: engine_schema::LocomotorId,
        offset: i64,
    },
    Exit {
        entity: SlotHandle,
        stay: bool,
    },
    Attach {
        entity: SlotHandle,
        host: SlotHandle,
    },
    Detach {
        entity: SlotHandle,
        stay: bool,
    },
    Place {
        entity: SlotHandle,
    },
    PlaceAt {
        entity: SlotHandle,
        cell: CellCoord,
    },
}
impl TopologyOp {
    pub(crate) fn entity(self) -> SlotHandle {
        match self {
            Self::Enter { entity, .. }
            | Self::Release { entity, .. }
            | Self::Exit { entity, .. }
            | Self::Attach { entity, .. }
            | Self::Detach { entity, .. }
            | Self::Place { entity }
            | Self::PlaceAt { entity, .. } => entity,
        }
    }
}

pub(crate) struct PreparedTopology {
    pub(crate) op: TopologyOp,
    pose: Option<SpatialPose>,
    cells: Vec<CellCoord>,
    lease: Option<movement::CellLease>,
}

impl Sim {
    pub(crate) fn prepared_topology_cells(&self, prepared: &[PreparedTopology]) -> Vec<CellCoord> {
        prepared
            .iter()
            .filter(|entry| !self.nonexclusive_entity(entry.op.entity()))
            .flat_map(|entry| entry.cells.iter().copied())
            .collect()
    }

    pub(crate) fn prepared_topology_claims(
        &self,
        prepared: &[PreparedTopology],
    ) -> Vec<(movement::CellLease, movement::GroundAccess)> {
        let mut claims = Vec::new();
        for entry in prepared {
            let Some(lease) = entry.lease else { continue };
            let access = self.ground_access(entry.op.entity());
            claims.push((lease, access));
            for &cell in &entry.cells {
                if cell != lease.cell {
                    claims.push((
                        movement::CellLease {
                            surface: engine_map::SurfaceId(0),
                            cell,
                            slot: movement::SubSlot::Whole,
                        },
                        access,
                    ));
                }
            }
        }
        claims
    }

    pub(crate) fn topology_ground_destinations(
        &self,
        prepared: &[PreparedTopology],
    ) -> Vec<CellCoord> {
        prepared
            .iter()
            .filter(|entry| {
                matches!(
                    entry.op,
                    TopologyOp::Release { .. }
                        | TopologyOp::Exit { .. }
                        | TopologyOp::Detach { .. }
                        | TopologyOp::Place { .. }
                        | TopologyOp::PlaceAt { .. }
                )
            })
            .flat_map(|entry| entry.cells.iter().copied())
            .collect()
    }
    pub(crate) fn topology_contact_changes(
        &self,
        prepared: &[PreparedTopology],
    ) -> (Vec<SlotHandle>, Vec<(SlotHandle, engine_map::SurfaceNode)>) {
        let departures = prepared.iter().map(|entry| entry.op.entity()).collect();
        let arrivals = prepared
            .iter()
            .filter(|entry| {
                matches!(
                    entry.op,
                    TopologyOp::Release { .. }
                        | TopologyOp::Exit { .. }
                        | TopologyOp::Detach { .. }
                )
            })
            .flat_map(|entry| {
                entry.cells.iter().copied().map(move |cell| {
                    (
                        entry.op.entity(),
                        engine_map::SurfaceNode {
                            cell,
                            surface: engine_map::SurfaceId(
                                entry.pose.expect("validated exit").surface_id,
                            ),
                        },
                    )
                })
            })
            .collect();
        (departures, arrivals)
    }
    pub(crate) fn fire_port(
        &self,
        entity: SlotHandle,
    ) -> Option<(SlotHandle, engine_schema::FirePorts)> {
        let Parent::Container(host) = self.entities.topology.get(entity.slot)?.parent? else {
            return None;
        };
        let template = self.template_slot(host)?;
        let direct = self.rules.templates()[template.0 as usize].fire_from_host?;
        // A platform's own weapon may depend on its seat. Its passengers
        // still need explicit NestedFire on every outer relationship.
        let entity_def =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        if !direct.platform_fire
            && (self.has_children(entity)
                || entity_def.container_capacity.is_some()
                || entity_def.sling.is_some())
        {
            return None;
        }
        if self.owner_slot(entity) != self.owner_slot(host)
            || self.topology_blueprint_pending(host)
            || self.topology_blueprint_pending(entity)
        {
            return None;
        }
        if direct
            .blocked_by
            .is_some_and(|status| self.active_status(host, status))
        {
            return None;
        }
        // Every outer carrying relationship in the chain must explicitly permit
        // nested fire. Direct carriers opt in with FireFromHost; outer cabins
        // and sling mounts opt in with NestedFire.
        let mut ancestor = host;
        while let Some(parent) = self.topology_state(ancestor).parent {
            let outer = match parent {
                Parent::Container(outer) | Parent::Attachment(outer) => outer,
            };
            let outer_template = self.template_slot(outer)?;
            let outer_def = &self.rules.templates()[outer_template.0 as usize];
            if !outer_def.nested_fire
                || self.owner_slot(entity) != self.owner_slot(outer)
                || self.topology_blueprint_pending(outer)
            {
                return None;
            }
            ancestor = outer;
        }
        Some((host, direct))
    }
    /// Every topology descendant of `root` (including `root`) in stable slot
    /// order. Retrieval, rescue and kill attribution share this single closure.
    pub(crate) fn topology_subtree(&self, root: SlotHandle) -> Vec<SlotHandle> {
        let mut pending = vec![root];
        let mut index = 0;
        while index < pending.len() {
            let current = pending[index];
            index += 1;
            pending.extend_from_slice(self.container_children(current));
            pending.extend_from_slice(self.attachment_children(current));
        }
        pending.sort_unstable();
        pending.dedup();
        pending
    }
    pub(crate) fn topology_root(&self, mut entity: SlotHandle) -> SlotHandle {
        while let Some(parent) = self.topology_state(entity).parent {
            entity = match parent {
                Parent::Container(host) | Parent::Attachment(host) => host,
            };
        }
        entity
    }
    /// The nearest ancestor (or self) that occupies world space. Attachments
    /// keep their own sling-offset pose; container-stowed platforms inherit
    /// the outer spatial host instead of carrying a stale ground pose.
    pub(crate) fn topology_spatial_handle(&self, mut entity: SlotHandle) -> Option<SlotHandle> {
        for _ in 0..8 {
            if self.spatial_pose_slot(entity).is_some() {
                return Some(entity);
            }
            entity = match self.topology_state(entity).parent? {
                Parent::Container(host) | Parent::Attachment(host) => host,
            };
        }
        None
    }
    pub(crate) fn port_ready(&self, shooter: SlotHandle) -> bool {
        self.port_available(shooter, false)
    }

    pub(crate) fn port_available(&self, shooter: SlotHandle, continuing: bool) -> bool {
        let Some((host, ports)) = self.fire_port(shooter) else {
            return false;
        };
        if ports
            .blocked_by
            .is_some_and(|status| self.active_status(host, status))
        {
            return false;
        }
        if continuing || !ports.alternate {
            return true;
        }
        self.entities
            .container_children
            .get(host.slot)
            .is_some_and(|index| {
                index.host == host
                    && self.frame >= index.fire_after
                    && index
                        .children
                        .get(usize::from(index.fire_index) % index.children.len())
                        == Some(&shooter)
            })
    }

    // Advance only on a successful weapon commit. The ordered topology index
    // owns the clock and disappears together with the last passenger.
    pub(crate) fn commit_port(&mut self, shooter: SlotHandle, delay: u64) -> u64 {
        if let Some((host, ports)) = self.fire_port(shooter)
            && ports.alternate
            && let Some(index) = self.entities.container_children.get_mut(host.slot)
        {
            let count = index.children.len();
            index.fire_index = ((usize::from(index.fire_index) + 1) % count) as u16;
            let step = (delay / count as u64).max(1);
            index.fire_after = self.frame.saturating_add(step);
            return step;
        }
        delay
    }
    pub(crate) fn attachment_host(&self, child: SlotHandle) -> Option<SlotHandle> {
        if !self.is_alive_slot(child) {
            return None;
        }
        match self.topology_state(child).parent {
            Some(Parent::Attachment(host)) if self.is_alive_slot(host) => Some(host),
            _ => None,
        }
    }
    pub(crate) fn topology_host(&self, entity: SlotHandle) -> Option<SlotHandle> {
        if !self.is_alive_slot(entity) {
            return None;
        }
        match self.topology_state(entity).parent {
            Some(Parent::Container(host) | Parent::Attachment(host)) => Some(host),
            None => None,
        }
    }
    pub(crate) fn topology_participants(&self, ops: &[TopologyOp]) -> Vec<SlotHandle> {
        let mut participants = Vec::with_capacity(ops.len() * 2);
        for &op in ops {
            let entity = op.entity();
            participants.push(entity);
            let parent = match op {
                TopologyOp::Enter { host, .. } | TopologyOp::Attach { host, .. } => Some(host),
                TopologyOp::Release { .. }
                | TopologyOp::Exit { .. }
                | TopologyOp::Detach { .. } => match self.topology_state(entity).parent {
                    Some(Parent::Container(host) | Parent::Attachment(host)) => Some(host),
                    None => None,
                },
                TopologyOp::Place { .. } | TopologyOp::PlaceAt { .. } => None,
            };
            if let Some(parent) = parent {
                participants.push(parent);
            }
        }
        participants.sort_unstable();
        participants.dedup();
        participants
    }
    fn topology_state(&self, entity: SlotHandle) -> TopologyState {
        self.topology_state_at(entity.slot)
    }
    fn topology_state_at(&self, slot: u32) -> TopologyState {
        self.entities
            .topology
            .get(slot)
            .copied()
            .unwrap_or_default()
    }
    pub(crate) fn register_contained(&mut self, child: SlotHandle, host: SlotHandle) {
        self.set_topology_state(
            child,
            TopologyState {
                parent: Some(Parent::Container(host)),
                ..Default::default()
            },
        );
    }
    fn set_topology_state(&mut self, entity: SlotHandle, state: TopologyState) {
        let previous = self.topology_state(entity).parent;
        if previous != state.parent {
            if let Some(parent) = previous {
                let (host, index) = match parent {
                    Parent::Container(host) => (host, &mut self.entities.container_children),
                    Parent::Attachment(host) => (host, &mut self.entities.attachment_children),
                };
                if let Some(children) = index.get_mut(host.slot)
                    && children.host == host
                {
                    let i = children
                        .children
                        .binary_search(&entity)
                        .expect("indexed child");
                    children.children.remove(i);
                    if children.children.is_empty() {
                        index.remove(host.slot);
                    }
                }
            }
            if let Some(parent) = state.parent {
                let (host, index) = match parent {
                    Parent::Container(host) => (host, &mut self.entities.container_children),
                    Parent::Attachment(host) => (host, &mut self.entities.attachment_children),
                };
                if index.get(host.slot).is_none() {
                    index.insert(
                        host.slot,
                        TopologyChildren {
                            host,
                            children: Vec::new(),
                            fire_after: 0,
                            fire_index: 0,
                        },
                    );
                }
                let children = index.get_mut(host.slot).expect("index inserted");
                assert_eq!(children.host, host, "stale topology host index");
                let i = children
                    .children
                    .binary_search(&entity)
                    .expect_err("duplicate topology child");
                children.children.insert(i, entity);
            }
        }
        if !self.in_transit(entity) && state.parent.is_none() && !state.blueprint {
            self.entities.topology.remove(entity.slot);
        } else {
            self.entities.topology.insert(entity.slot, state);
        }
    }
    pub(crate) fn is_spatial(&self, entity: SlotHandle) -> bool {
        !self.in_transit(entity)
            && !self.is_parked_service_client(entity)
            && !self
                .entities
                .topology
                .get(entity.slot)
                .is_some_and(|state| matches!(state.parent, Some(Parent::Container(_))))
    }
    pub(crate) fn topology_blueprint_pending(&self, entity: SlotHandle) -> bool {
        self.topology_state(entity).blueprint
    }
    pub(crate) fn contact_spatial(&self, entity: SlotHandle) -> bool {
        let state = self.topology_state(entity);
        state.parent.is_none() && !state.blueprint
    }
    pub(crate) fn topology_facing(&self, entity: SlotHandle) -> u16 {
        match self.topology_state(entity).parent {
            Some(Parent::Attachment(host)) => self
                .entities
                .vector_bodies
                .get(host.slot)
                .map_or_else(|| self.topology_facing(host), |body| body.facing()),
            _ => self.movement.facing(entity),
        }
    }
    // Airborne cargo is visible and targetable but has not resumed operation.
    pub(crate) fn awaiting_delivery(&self, entity: SlotHandle) -> bool {
        self.on_exit_track(entity)
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| {
                    body.resume_on_landing || body.waypoints().is_some_and(|w| w.pass.is_some())
                })
    }
    pub(crate) fn can_move_topology(&self, entity: SlotHandle) -> bool {
        if self.in_transit(entity) || self.awaiting_delivery(entity) {
            return false;
        }
        let state = self.topology_state(entity);
        state.parent.is_none()
            && !state.blueprint
            && self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
                .footprint
                .len()
                <= 1
    }
    pub(crate) fn can_relocate_topology(&self, entity: SlotHandle) -> bool {
        self.can_move_topology(entity) && !self.has_children(entity)
    }
    pub(crate) fn is_attachment(&self, entity: SlotHandle) -> bool {
        matches!(
            self.topology_state(entity).parent,
            Some(Parent::Attachment(_))
        )
    }
    pub(crate) fn is_container_child_of(&self, child: SlotHandle, host: SlotHandle) -> bool {
        self.is_alive_slot(child)
            && self.is_alive_slot(host)
            && matches!(
                self.topology_state(child).parent,
                Some(Parent::Container(parent)) if parent == host
            )
    }
    pub(crate) fn can_take_off_with_load(&self, entity: SlotHandle) -> bool {
        self.can_move_topology(entity)
            && (self.attachment_children(entity).is_empty()
                || self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize]
                    .sling
                    .is_some())
    }
    fn footprint_cells(&self, entity: SlotHandle, center: CellCoord) -> Option<Vec<CellCoord>> {
        self.template_cells(self.entities.templates[entity.slot as usize], center)
    }
    pub(crate) fn template_cells(
        &self,
        template: TemplateId,
        center: CellCoord,
    ) -> Option<Vec<CellCoord>> {
        let footprint = &self.rules.templates()[template.0 as usize].footprint;
        if footprint.is_empty() {
            return Some(vec![center]);
        }
        footprint
            .iter()
            .map(|&(x, y)| {
                Some(CellCoord {
                    x: center.x.checked_add(x)?,
                    y: center.y.checked_add(y)?,
                })
            })
            .collect()
    }
    fn template_terrain_cell_allows(
        &self,
        template: TemplateId,
        cell: CellCoord,
        blueprint: bool,
    ) -> bool {
        self.template_terrain_node_allows(
            template,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            blueprint,
        )
    }

    pub(crate) fn template_terrain_node_allows(
        &self,
        template: TemplateId,
        node: engine_map::SurfaceNode,
        blueprint: bool,
    ) -> bool {
        let Some(terrain) = self.map.as_ref().and_then(|map| map.surface_cell(node)) else {
            return false;
        };
        let def = &self.rules.templates()[template.0 as usize];
        if node.surface.0 == 0
            && (blueprint || def.blueprint || def.footprint.len() > 1)
            && self.movement.passage_owner(node.cell).is_some()
        {
            return false;
        }
        template_terrain_allows_cell(&self.rules, template, terrain, blueprint)
    }

    fn template_terrain_allows(&self, template: TemplateId, center: CellCoord) -> bool {
        if self.map.is_none() {
            return true;
        }
        self.template_terrain_cell_allows(template, center, false)
            && self.rules.templates()[template.0 as usize]
                .footprint
                .iter()
                .filter(|&&offset| offset != (0, 0))
                .all(|&(x, y)| {
                    center
                        .x
                        .checked_add(x)
                        .zip(center.y.checked_add(y))
                        .is_some_and(|(x, y)| {
                            self.template_terrain_cell_allows(template, CellCoord { x, y }, false)
                        })
                })
    }
    pub(crate) fn can_spawn_topology(&self, template: TemplateId, position: Position) -> bool {
        self.can_spawn_topology_as(template, position, false)
    }
    pub(crate) fn can_spawn_topology_as(
        &self,
        template: TemplateId,
        position: Position,
        placed: bool,
    ) -> bool {
        if !self.spawn_geometry_valid(template, position, placed) {
            return false;
        }
        let def = &self.rules.templates()[template.0 as usize];
        if self.map.is_none()
            || self.airborne_spawn_profile(template).is_some()
            || def.blueprint && !placed
            || self.nonexclusive_template(template)
        {
            return true;
        }
        if !self.movement.can_spawn(self.map.as_deref(), position) {
            return false;
        }
        let center = position.cell_floor();
        def.footprint
            .iter()
            .filter(|&&offset| offset != (0, 0))
            .all(|&(x, y)| {
                center
                    .x
                    .checked_add(x)
                    .zip(center.y.checked_add(y))
                    .is_some_and(|(x, y)| {
                        let cell = CellCoord { x, y };
                        self.movement.cell_available(self.map.as_deref(), cell)
                    })
            })
    }
}

fn attachment_pose_from(
    rules: &Rules,
    entities: &EntityStore,
    _map: Option<&StaticMap>,
    entity: SlotHandle,
    host: SlotHandle,
    host_pose: SpatialPose,
    facing: u16,
) -> Option<SpatialPose> {
    let host_def = &rules.templates()[entities.templates[host.slot as usize].0 as usize];
    let (x, y, z) = host_def
        .sling
        .as_ref()
        .map(|sling| sling.offset)
        .or_else(|| {
            rules.templates()[entities.templates[entity.slot as usize].0 as usize].attachment_offset
        })?;
    let heading = (u32::from(facing) + 4096) / 8192 % 8;
    const D: i64 = 3_037_000_500;
    let (c, s) = [
        (1_i64 << 32, 0),
        (D, D),
        (0, 1_i64 << 32),
        (-D, D),
        (-1_i64 << 32, 0),
        (-D, -D),
        (0, -1_i64 << 32),
        (D, -D),
    ][heading as usize];
    let rx = (i128::from(x) * i128::from(c) - i128::from(y) * i128::from(s)) >> 32;
    let ry = (i128::from(x) * i128::from(s) + i128::from(y) * i128::from(c)) >> 32;
    let position = Position {
        x: SimFixed::from_bits(
            i64::try_from(i128::from(host_pose.position.x.to_bits()) + rx).ok()?,
        ),
        y: SimFixed::from_bits(
            i64::try_from(i128::from(host_pose.position.y.to_bits()) + ry).ok()?,
        ),
    };
    Some(SpatialPose {
        position,
        z: SimFixed::from_bits(host_pose.z.to_bits().checked_add(z)?),
        ..host_pose
    })
}

// A map edge is not a collision boundary for attachments. Only Q32.32
// arithmetic overflow can prevent an otherwise legal host movement.
pub(crate) fn attachment_positions_representable(
    rules: &Rules,
    entities: &EntityStore,
    host: SlotHandle,
    pose: SpatialPose,
    facing: u16,
) -> bool {
    entities
        .attachment_children
        .get(host.slot)
        .filter(|index| index.host == host)
        .is_none_or(|index| {
            index.children.iter().all(|&child| {
                attachment_pose_from(rules, entities, None, child, host, pose, facing).is_some()
            })
        })
}

#[cfg(test)]
mod tests;
