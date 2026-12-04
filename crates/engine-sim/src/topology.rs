// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse, generation-checked relationships and atomic spatial placement.
use super::*;

pub(super) mod preflight;
pub(super) mod preview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parent {
    Container(SlotHandle),
    Attachment(SlotHandle),
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TopologyState {
    parent: Option<Parent>,
    blueprint: bool,
}

pub(super) struct TopologyChildren {
    host: SlotHandle,
    children: Vec<SlotHandle>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum TopologyOp {
    Enter {
        entity: SlotHandle,
        host: SlotHandle,
    },
    Exit {
        entity: SlotHandle,
    },
    Attach {
        entity: SlotHandle,
        host: SlotHandle,
    },
    Detach {
        entity: SlotHandle,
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
    pub(super) fn entity(self) -> SlotHandle {
        match self {
            Self::Enter { entity, .. }
            | Self::Exit { entity }
            | Self::Attach { entity, .. }
            | Self::Detach { entity }
            | Self::Place { entity }
            | Self::PlaceAt { entity, .. } => entity,
        }
    }
}

pub(super) struct PreparedTopology {
    op: TopologyOp,
    pose: Option<SpatialPose>,
    cells: Vec<CellCoord>,
}

impl Sim {
    pub(super) fn prepared_topology_cells(&self, prepared: &[PreparedTopology]) -> Vec<CellCoord> {
        prepared
            .iter()
            .filter(|entry| !self.nonexclusive_entity(entry.op.entity()))
            .flat_map(|entry| entry.cells.iter().copied())
            .collect()
    }

    pub(super) fn topology_ground_destinations(
        &self,
        prepared: &[PreparedTopology],
    ) -> Vec<CellCoord> {
        prepared
            .iter()
            .filter(|entry| {
                matches!(
                    entry.op,
                    TopologyOp::Exit { .. }
                        | TopologyOp::Detach { .. }
                        | TopologyOp::Place { .. }
                        | TopologyOp::PlaceAt { .. }
                )
            })
            .flat_map(|entry| entry.cells.iter().copied())
            .collect()
    }
    pub(super) fn topology_contact_changes(
        &self,
        prepared: &[PreparedTopology],
    ) -> (Vec<SlotHandle>, Vec<(SlotHandle, CellCoord)>) {
        let departures = prepared.iter().map(|entry| entry.op.entity()).collect();
        let arrivals = prepared
            .iter()
            .filter(|entry| {
                matches!(
                    entry.op,
                    TopologyOp::Exit { .. } | TopologyOp::Detach { .. }
                )
            })
            .flat_map(|entry| {
                entry
                    .cells
                    .iter()
                    .copied()
                    .map(move |cell| (entry.op.entity(), cell))
            })
            .collect();
        (departures, arrivals)
    }
    pub(super) fn topology_host(&self, entity: SlotHandle) -> Option<SlotHandle> {
        if !self.is_alive_slot(entity) {
            return None;
        }
        match self.topology_state(entity).parent {
            Some(Parent::Container(host) | Parent::Attachment(host)) => Some(host),
            None => None,
        }
    }
    pub(super) fn topology_participants(&self, ops: &[TopologyOp]) -> Vec<SlotHandle> {
        let mut participants = Vec::with_capacity(ops.len() * 2);
        for &op in ops {
            let entity = op.entity();
            participants.push(entity);
            let parent = match op {
                TopologyOp::Enter { host, .. } | TopologyOp::Attach { host, .. } => Some(host),
                TopologyOp::Exit { .. } | TopologyOp::Detach { .. } => {
                    match self.topology_state(entity).parent {
                        Some(Parent::Container(host) | Parent::Attachment(host)) => Some(host),
                        None => None,
                    }
                }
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
        if state.parent.is_none() && !state.blueprint {
            self.entities.topology.remove(entity.slot);
        } else {
            self.entities.topology.insert(entity.slot, state);
        }
    }
    pub(super) fn is_spatial(&self, entity: SlotHandle) -> bool {
        !self
            .entities
            .topology
            .get(entity.slot)
            .is_some_and(|state| matches!(state.parent, Some(Parent::Container(_))))
    }
    pub(super) fn topology_blueprint_pending(&self, entity: SlotHandle) -> bool {
        self.topology_state(entity).blueprint
    }
    pub(super) fn contact_spatial(&self, entity: SlotHandle) -> bool {
        let state = self.topology_state(entity);
        state.parent.is_none() && !state.blueprint
    }
    pub(super) fn topology_facing(&self, entity: SlotHandle) -> u16 {
        match self.topology_state(entity).parent {
            Some(Parent::Attachment(host)) => self.movement.facing(host),
            _ => self.movement.facing(entity),
        }
    }
    pub(super) fn can_move_topology(&self, entity: SlotHandle) -> bool {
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
    fn footprint_cells(&self, entity: SlotHandle, center: CellCoord) -> Option<Vec<CellCoord>> {
        self.template_cells(self.entities.templates[entity.slot as usize], center)
    }
    pub(super) fn template_cells(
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
    fn template_terrain_allows(&self, template: TemplateId, center: CellCoord) -> bool {
        let Some(map) = self.map.as_ref() else {
            return true;
        };
        let def = &self.rules.templates()[template.0 as usize];
        let locomotor = def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize));
        let surface_neutral = self.nonexclusive_template(template) && locomotor.is_none();
        let center_allowed = map.cell(center).is_some_and(|cell| {
            if surface_neutral {
                !cell.blocked
            } else {
                movement::terrain_allows(locomotor, cell)
            }
        });
        center_allowed
            && def
                .footprint
                .iter()
                .filter(|&&offset| offset != (0, 0))
                .all(|&(x, y)| {
                    center
                        .x
                        .checked_add(x)
                        .zip(center.y.checked_add(y))
                        .is_some_and(|(x, y)| {
                            map.cell(CellCoord { x, y }).is_some_and(|c| {
                                if surface_neutral {
                                    !c.blocked
                                } else {
                                    c.allows_surface(1)
                                }
                            })
                        })
                })
    }
    pub(super) fn can_spawn_topology(&self, template: TemplateId, position: Position) -> bool {
        self.can_spawn_topology_as(template, position, false)
    }
    pub(super) fn can_spawn_topology_as(
        &self,
        template: TemplateId,
        position: Position,
        placed: bool,
    ) -> bool {
        if self.template_air_profile(template).is_some() {
            return self.air_spawn_pose(template, position).is_some();
        }
        if self.map.is_none() {
            return true;
        }
        let def = &self.rules.templates()[template.0 as usize];
        if def.blueprint.unwrap_or(false) && !placed {
            // Blueprints retain a legal anchor without claiming ground.
            return position.x.to_bits() & 0xffff_ffff == 0x8000_0000
                && position.y.to_bits() & 0xffff_ffff == 0x8000_0000
                && self.map.as_ref().is_some_and(|map| {
                    map.cell(position.cell_floor())
                        .is_some_and(|c| c.allows_surface(1))
                });
        }
        if self.nonexclusive_template(template) {
            return movement::ground_spawn_cell_at_center(position).is_some()
                && self.template_terrain_allows(template, position.cell_floor());
        }
        if !self.template_terrain_allows(template, position.cell_floor())
            || !self.movement.can_spawn(self.map.as_deref(), position)
        {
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
    /// A replacement claims a centered anchor in the current cell, even in transit.
    pub(super) fn transform_pose(
        &self,
        entity: SlotHandle,
        template: TemplateId,
    ) -> Option<SpatialPose> {
        let mut pose = self.spatial_pose_slot(entity)?;
        if pose.layer != Layer::Ground
            || pose.surface_id != 0
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Projectile)
            || self.topology_state(entity).parent.is_some()
            || self.has_children(entity)
            || self.rules.templates().get(template.0 as usize).is_none()
        {
            return None;
        }
        if self.map.is_none() {
            return Some(pose);
        }
        let cell = pose.position.cell_floor();
        pose.position = Position {
            x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
        };
        pose.z = self.terrain_z(pose.position)?;
        if !self.template_terrain_allows(template, cell) {
            return None;
        }
        if self.nonexclusive_template(template) {
            return Some(pose);
        }
        self.template_cells(template, cell)?
            .iter()
            .all(|&cell| {
                self.movement
                    .cell_available_to(self.map.as_deref(), cell, entity)
            })
            .then_some(pose)
    }
    pub(super) fn can_transform_topology(&self, entity: SlotHandle, template: TemplateId) -> bool {
        self.transform_pose(entity, template).is_some()
    }
    pub(super) fn spawn_topology(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        position: Position,
    ) {
        self.spawn_topology_as(entity, template, position, false);
    }
    pub(super) fn spawn_topology_as(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        position: Position,
        placed: bool,
    ) {
        if self.template_air_profile(template).is_some() {
            return;
        }
        if self.rules.templates()[template.0 as usize]
            .blueprint
            .unwrap_or(false)
            && !placed
        {
            self.set_topology_state(
                entity,
                TopologyState {
                    blueprint: true,
                    parent: None,
                },
            );
        } else if self.map.is_some() {
            if self.nonexclusive_template(template) {
                self.movement.spawn_with_occupancy(entity, position, false);
                self.add_nonexclusive_at(entity, position.cell_floor());
                return;
            }
            if self.rules.templates()[template.0 as usize].footprint.len() <= 1 {
                self.movement.spawn(entity, position);
                return;
            }
            let cells = self
                .template_cells(template, position.cell_floor())
                .expect("validated footprint");
            self.occupy_cells(entity, position, &cells);
        }
    }
    fn occupy_cells(&mut self, entity: SlotHandle, position: Position, cells: &[CellCoord]) {
        if self.nonexclusive_entity(entity) {
            self.movement.spawn_with_occupancy(entity, position, false);
            self.add_nonexclusive_at(entity, position.cell_floor());
            return;
        }
        self.movement.spawn(entity, position);
        let center = position.cell_floor();
        if cells.len() > 1 {
            self.movement.mark_footprint_anchor(entity, center);
        }
        for &cell in cells.iter().filter(|&&cell| cell != center) {
            self.movement.occupy_extra(entity, cell);
        }
    }
    pub(super) fn release_topology_occupancy(&mut self, entity: SlotHandle) {
        let state = self.topology_state(entity);
        if state.parent.is_none()
            && !state.blueprint
            && let Some(pose) = self.spatial_pose_slot(entity)
            && pose.layer == Layer::Ground
            && pose.surface_id == 0
        {
            self.remove_nonexclusive_at(entity, pose.position.cell_floor());
        }
        if self.map.is_some()
            && state.parent.is_none()
            && !state.blueprint
            && self.movement.has_anchor(entity)
        {
            let template = self.entities.templates[entity.slot as usize];
            if self.rules.templates()[template.0 as usize].footprint.len() > 1 {
                let center = self.entities.positions[entity.slot as usize].cell_floor();
                // Multi-cell structures cannot move, so their anchor remains the stored position.
                let cells = self
                    .footprint_cells(entity, center)
                    .expect("validated footprint");
                for &cell in cells.iter().filter(|&&cell| cell != center) {
                    self.movement.release_extra(entity, cell);
                }
            }
        }
        self.clear_force_attack(entity);
        self.movement.despawn(entity);
        if state.parent.is_some() {
            self.set_topology_state(entity, TopologyState::default());
        }
    }
    pub(super) fn container_children(&self, host: SlotHandle) -> &[SlotHandle] {
        self.entities
            .container_children
            .get(host.slot)
            .filter(|index| index.host == host)
            .map_or(&[], |index| index.children.as_slice())
    }
    pub(super) fn attachment_children(&self, host: SlotHandle) -> &[SlotHandle] {
        self.entities
            .attachment_children
            .get(host.slot)
            .filter(|index| index.host == host)
            .map_or(&[], |index| index.children.as_slice())
    }
    pub(super) fn despawn_topology_children<const TRACE: bool>(
        &mut self,
        host: SlotHandle,
        refund: bool,
        destroyed: bool,
    ) {
        while let Some(child) = self
            .container_children(host)
            .first()
            .into_iter()
            .chain(self.attachment_children(host).first())
            .copied()
            .min()
        {
            if destroyed {
                self.destroy_entity_with_refund::<TRACE>(child, refund);
            } else {
                self.despawn_entity_with_refund::<TRACE>(child, refund);
            }
        }
    }
    fn has_children(&self, host: SlotHandle) -> bool {
        !self.container_children(host).is_empty() || !self.attachment_children(host).is_empty()
    }
    fn remove_spatial_membership(&mut self, entity: SlotHandle) {
        let pose = self.stored_spatial_pose(entity.slot as usize);
        self.spatial.remove(
            entity,
            pose.position,
            spatial::Membership::for_pose(pose, self.entities.health.get(entity.slot).is_some()),
        );
    }
    fn insert_spatial_membership(&mut self, entity: SlotHandle) {
        let pose = self.stored_spatial_pose(entity.slot as usize);
        self.spatial.insert(
            entity,
            pose.position,
            spatial::Membership::for_pose(pose, self.entities.health.get(entity.slot).is_some()),
        );
    }
    fn attachment_pose(&self, entity: SlotHandle, host: SlotHandle) -> Option<SpatialPose> {
        let host_pose = self.spatial_pose_slot(host)?;
        attachment_pose_from(
            &self.rules,
            &self.entities,
            self.map.as_deref(),
            entity,
            host_pose,
            self.movement.facing(host),
        )
    }

    pub(super) fn commit_topology(&mut self, prepared: Vec<PreparedTopology>) {
        for PreparedTopology { op, pose, cells } in prepared {
            let entity = op.entity();
            match op {
                TopologyOp::Enter { host, .. } => {
                    self.suspend_entity_operations(entity);
                    self.remove_spatial_membership(entity);
                    self.release_topology_occupancy(entity);
                    self.set_topology_state(
                        entity,
                        TopologyState {
                            parent: Some(Parent::Container(host)),
                            blueprint: false,
                        },
                    );
                }
                TopologyOp::Attach { host, .. } => {
                    self.release_topology_occupancy(entity);
                    self.set_topology_state(
                        entity,
                        TopologyState {
                            parent: Some(Parent::Attachment(host)),
                            blueprint: false,
                        },
                    );
                    self.commit_spatial_pose(entity, pose.expect("prepared pose"));
                    self.presentation_teleport(entity);
                }
                TopologyOp::Exit { .. } => {
                    self.set_topology_state(entity, TopologyState::default());
                    let pose = pose.expect("prepared pose");
                    let i = entity.slot as usize;
                    self.entities.positions[i] = pose.position;
                    self.entities.heights[i] = pose.z;
                    self.entities.layers[i] = pose.layer;
                    self.entities.surfaces[i] = pose.surface_id;
                    self.insert_spatial_membership(entity);
                    self.occupy_cells(entity, pose.position, &cells);
                    self.resume_entity_operations(entity);
                    self.presentation_teleport(entity);
                }
                TopologyOp::Detach { .. } => {
                    self.set_topology_state(entity, TopologyState::default());
                    let pose = pose.expect("prepared pose");
                    self.commit_spatial_pose(entity, pose);
                    self.occupy_cells(entity, pose.position, &cells);
                    self.presentation_teleport(entity);
                }
                TopologyOp::Place { .. } => {
                    self.set_topology_state(entity, TopologyState::default());
                    let pose = pose.expect("prepared pose");
                    self.occupy_cells(entity, pose.position, &cells);
                    if self.presentation.is_some() {
                        self.record_presentation(crate::PresentationEvent::BlueprintPlaced {
                            entity: self.registry.id(entity).expect("placed entity"),
                            template: self.entities.templates[entity.slot as usize],
                            pose,
                        });
                    }
                }
                TopologyOp::PlaceAt { .. } => {
                    let pose = pose.expect("prepared pose");
                    let moved = self.position_slot(entity) != Some(pose.position);
                    self.set_topology_state(entity, TopologyState::default());
                    self.commit_spatial_pose(entity, pose);
                    self.occupy_cells(entity, pose.position, &cells);
                    if moved {
                        self.presentation_teleport(entity);
                    }
                    if self.presentation.is_some() {
                        self.record_presentation(crate::PresentationEvent::BlueprintPlaced {
                            entity: self.registry.id(entity).expect("placed entity"),
                            template: self.entities.templates[entity.slot as usize],
                            pose,
                        });
                    }
                }
            }
        }
    }
    pub(super) fn refresh_attachments(&mut self) {
        let mut slots = std::mem::take(&mut self.attachment_slots);
        for index in &self.entities.attachment_children.values {
            slots.extend(index.children.iter().map(|child| child.slot));
        }
        slots.sort_unstable();
        for slot in slots.drain(..) {
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            let Some(Parent::Attachment(host)) = self.topology_state(entity).parent else {
                unreachable!("registered attachment");
            };
            let pose = self
                .attachment_pose(entity, host)
                .expect("validated attachment offset");
            self.commit_spatial_pose(entity, pose);
        }
        self.attachment_slots = slots;
    }
    pub(super) fn hash_topology_slot(&self, slot: u32, hash: &mut hash::Fnv) {
        let state = self.topology_state_at(slot);
        hash.u8(u8::from(state.blueprint));
        match state.parent {
            None => hash.u8(0),
            Some(Parent::Container(host)) | Some(Parent::Attachment(host)) => {
                hash.u8(if matches!(state.parent, Some(Parent::Container(_))) {
                    1
                } else {
                    2
                });
                hash.u32(host.slot);
                hash.u32(host.generation);
            }
        }
    }
}

fn attachment_pose_from(
    rules: &Rules,
    entities: &EntityStore,
    _map: Option<&StaticMap>,
    entity: SlotHandle,
    host_pose: SpatialPose,
    facing: u16,
) -> Option<SpatialPose> {
    let (x, y, z) =
        rules.templates()[entities.templates[entity.slot as usize].0 as usize].attachment_offset?;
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
pub(super) fn attachment_positions_representable(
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
                attachment_pose_from(rules, entities, None, child, pose, facing).is_some()
            })
        })
}

pub(super) fn template_unsupported_field(
    def: &engine_schema::EntityDef,
    has_map: bool,
    ballistic: bool,
) -> Option<&'static str> {
    let footprint = &def.footprint;
    if def
        .container_capacity
        .is_some_and(|capacity| !has_map || ballistic || !(1..=256).contains(&capacity))
    {
        return Some("Container.Capacity (requires a mapped ground template)");
    }
    if def.attachment_offset.is_some_and(|(x, y, z)| {
        !has_map
            || ballistic
            || [x, y, z]
                .iter()
                .any(|v| !(-(64_i64 << 32)..=(64_i64 << 32)).contains(v))
    }) {
        return Some("Attachment.Offset (requires a mapped ground template and a bounded offset)");
    }
    if def.blueprint == Some(true) && (!has_map || ballistic || footprint.is_empty()) {
        return Some("Blueprint (requires a mapped ground template with Footprint)");
    }
    if footprint.is_empty() {
        return None;
    }
    if !has_map
        || ballistic
        || footprint.len() > 256
        || (footprint.len() > 1 && def.locomotor.is_some())
    {
        return Some("Footprint (multi-cell footprints require a stationary ground template)");
    }
    let mut sorted = footprint.clone();
    sorted.sort_unstable();
    (!sorted.contains(&(0, 0))
        || sorted
            .iter()
            .any(|&(x, y)| !(-64..=64).contains(&x) || !(-64..=64).contains(&y))
        || sorted.windows(2).any(|pair| pair[0] == pair[1]))
    .then_some("Footprint offsets (expected unique offsets within 64 cells including the anchor)")
}

#[cfg(test)]
mod tests;
