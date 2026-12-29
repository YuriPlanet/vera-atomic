// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// A replacement claims a centered anchor at the configured cell offset.
    pub(crate) fn transform_pose(
        &self,
        entity: SlotHandle,
        template: TemplateId,
        offset: (i32, i32),
        inherit: engine_schema::TransformInherit,
    ) -> Option<SpatialPose> {
        let pose = self.transform_geometry_pose(entity, template, offset, inherit)?;
        let mut leases = lease::LeaseTransaction::new(self, &[entity]);
        let house = self.owner_slot(entity)?;
        let placed = self.rules.templates()[template.0 as usize].blueprint;
        let preferred = self.movement.entity_leases(entity)[0].map(|lease| lease.slot);
        self.plan_spawn_lease_on_surface(
            &mut leases,
            template,
            house,
            (pose.position, engine_map::SurfaceId(pose.surface_id)),
            placed,
            preferred,
        )
        .ok()?;
        Some(pose)
    }

    pub(super) fn transform_geometry_pose(
        &self,
        entity: SlotHandle,
        template: TemplateId,
        offset: (i32, i32),
        inherit: engine_schema::TransformInherit,
    ) -> Option<SpatialPose> {
        let mut pose = self.spatial_pose_slot(entity)?;
        if pose.layer != Layer::Ground
            || self.on_exit_track(entity)
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Projectile)
            || self.topology_state(entity).parent.is_some()
            || !self.attachment_children(entity).is_empty()
        {
            return None;
        }
        let target = self.rules.templates().get(template.0 as usize)?;
        if !self.container_children(entity).is_empty()
            && (!inherit.contains(engine_schema::TransformInherit::CONTENTS)
                || self.remaining_cargo(entity, target).is_none())
        {
            return None;
        }
        if self.map.is_none() {
            return Some(pose);
        }
        let source = pose.position.cell_floor();
        let cell = CellCoord {
            x: source.x.checked_add(offset.0)?,
            y: source.y.checked_add(offset.1)?,
        };
        pose.position = Position {
            x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
        };
        if pose.surface_id != 0 {
            let node = engine_map::SurfaceNode {
                cell,
                surface: engine_map::SurfaceId(pose.surface_id),
            };
            if !self.surface_enabled(node)
                || !self.template_terrain_node_allows(template, node, false)
            {
                return None;
            }
            return self.surface_target_pose(crate::SurfaceTarget {
                node,
                position: pose.position,
            });
        }
        pose.z = self.terrain_z(pose.position)?;
        if !self.template_terrain_allows(template, cell) {
            return None;
        }
        let cells = self.template_cells(template, cell)?;
        // A replacement has its own tags; the source entity's movement permission
        // cannot authorize the new entity's footprint outside playable terrain.
        if offset != (0, 0)
            && self.map.as_ref().is_some_and(|map| {
                cells
                    .iter()
                    .any(|&cell| map.is_playable(cell) != Some(true))
            })
        {
            return None;
        }
        Some(pose)
    }
    pub(crate) fn spawn_topology_as_with_lease(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        position: Position,
        placed: bool,
        lease: Option<movement::CellLease>,
    ) {
        if self.airborne_spawn_profile(template).is_some() {
            return;
        }
        if self.rules.templates()[template.0 as usize].blueprint && placed {
            self.activate_plan(entity, position);
        }
        if self.rules.templates()[template.0 as usize].blueprint && !placed {
            self.set_topology_state(
                entity,
                TopologyState {
                    blueprint: true,
                    parent: None,
                    restore_facing: 0,
                },
            );
        } else if self.map.is_some() {
            if self.nonexclusive_template(template) {
                self.movement.spawn_nonexclusive_surface(
                    entity,
                    position,
                    engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]),
                );
                self.add_nonexclusive_at(entity, position.cell_floor());
                return;
            }
            if self.rules.templates()[template.0 as usize].footprint.len() <= 1 {
                if let Some(lease) = lease {
                    let access = self.ground_access(entity);
                    assert!(
                        self.movement.spawn_with_lease(entity, access, lease),
                        "preflighted spawn lease"
                    );
                } else {
                    self.movement.spawn(entity, position);
                }
                self.refresh_zone_structure(entity);
                return;
            }
            let cells = self
                .template_cells(template, position.cell_floor())
                .expect("validated footprint");
            self.occupy_cells(entity, position, &cells, lease);
        }
    }
    pub(crate) fn occupy_cells(
        &mut self,
        entity: SlotHandle,
        position: Position,
        cells: &[CellCoord],
        lease: Option<movement::CellLease>,
    ) {
        if self.nonexclusive_entity(entity) {
            self.movement.spawn_nonexclusive_surface(
                entity,
                position,
                engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]),
            );
            self.add_nonexclusive_at(entity, position.cell_floor());
            return;
        }
        if let Some(lease) = lease {
            let access = self.ground_access(entity);
            assert!(
                self.movement.spawn_with_lease(entity, access, lease),
                "preflighted topology lease"
            );
        } else {
            self.movement.spawn(entity, position);
        }
        let center = position.cell_floor();
        if cells.len() > 1 {
            self.movement.mark_footprint_anchor(entity, center);
        }
        let template = self.entities.templates[entity.slot as usize];
        let openings = &self.rules.templates()[template.0 as usize].footprint_passable;
        for &cell in cells.iter().filter(|&&cell| cell != center) {
            let passable = openings.contains(&(cell.x - center.x, cell.y - center.y));
            self.movement.occupy_extra(entity, cell, passable);
        }
        self.refresh_zone_structure(entity);
    }
    pub(crate) fn release_topology_occupancy(&mut self, entity: SlotHandle) {
        let state = self.topology_state(entity);
        if state.parent.is_none()
            && !state.blueprint
            && let Some(pose) = self.spatial_pose_slot(entity)
            && pose.layer == Layer::Ground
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
    /// Transfer the existing reverse index in place. Passengers remain suspended:
    /// a host replacement is neither a boarding event nor a spatial transition.
    pub(crate) fn adopt_passengers(&mut self, host: SlotHandle, mut index: TopologyChildren) {
        for &passenger in &index.children {
            let state = self
                .entities
                .topology
                .get_mut(passenger.slot)
                .expect("contained passenger");
            debug_assert_eq!(state.parent, Some(Parent::Container(index.host)));
            state.parent = Some(Parent::Container(host));
        }
        index.host = host;
        self.entities.container_children.insert(host.slot, index);
    }

    // Admission and replacement both validate the entire retained load.
    pub(super) fn remaining_cargo(
        &self,
        host: SlotHandle,
        def: &engine_schema::EntityDef,
    ) -> Option<usize> {
        let mut free = usize::from(def.container_capacity?);
        for &child in self.container_children(host) {
            free = free.checked_sub(self.cargo_cost(child, def)?)?;
        }
        Some(free)
    }

    pub(super) fn cargo_cost(
        &self,
        child: SlotHandle,
        def: &engine_schema::EntityDef,
    ) -> Option<usize> {
        let cost = self.rules.templates()[self.template_slot(child)?.0 as usize].cargo_size;
        (cost <= def.container_size_limit.unwrap_or(u16::MAX)).then_some(def.slot_cost(cost))
    }

    pub(crate) fn container_children(&self, host: SlotHandle) -> &[SlotHandle] {
        self.entities
            .container_children
            .get(host.slot)
            .filter(|index| index.host == host)
            .map_or(&[], |index| index.children.as_slice())
    }
    pub(crate) fn attachment_children(&self, host: SlotHandle) -> &[SlotHandle] {
        self.entities
            .attachment_children
            .get(host.slot)
            .filter(|index| index.host == host)
            .map_or(&[], |index| index.children.as_slice())
    }
    pub(crate) fn despawn_topology_children<const TRACE: bool>(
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
    pub(super) fn has_children(&self, host: SlotHandle) -> bool {
        !self.container_children(host).is_empty() || !self.attachment_children(host).is_empty()
    }
    pub(crate) fn remove_spatial_membership(&mut self, entity: SlotHandle) {
        let pose = self.stored_spatial_pose(entity.slot as usize);
        if self.watches.is_some() {
            self.watch_pose(entity, Some(pose), None, &[]);
        }
        let i = entity.slot as usize;
        self.fog_sight(
            self.entities.owners[i],
            self.entities.templates[i],
            pose.position.cell_floor(),
            false,
        );
        self.spatial.remove(
            entity,
            pose.position,
            spatial::Membership::for_pose(pose, self.entities.health.get(entity.slot).is_some()),
        );
    }
    pub(crate) fn insert_spatial_membership(&mut self, entity: SlotHandle) {
        let pose = self.stored_spatial_pose(entity.slot as usize);
        if self.watches.is_some() {
            self.watch_pose(entity, None, Some(pose), &[]);
        }
        let i = entity.slot as usize;
        self.fog_sight(
            self.entities.owners[i],
            self.entities.templates[i],
            pose.position.cell_floor(),
            true,
        );
        self.spatial.insert(
            entity,
            pose.position,
            spatial::Membership::for_pose(pose, self.entities.health.get(entity.slot).is_some()),
        );
    }
    pub(super) fn attachment_pose(
        &self,
        entity: SlotHandle,
        host: SlotHandle,
    ) -> Option<SpatialPose> {
        let host_pose = self.spatial_pose_slot(host)?;
        attachment_pose_from(
            &self.rules,
            &self.entities,
            self.map.as_deref(),
            entity,
            host,
            host_pose,
            self.facing_slot(host).unwrap_or(0),
        )
    }

    fn activate_plan(&mut self, entity: SlotHandle, position: Position) {
        let i = entity.slot as usize;
        if self.watches.is_some() {
            self.watch_pose(entity, None, Some(self.stored_spatial_pose(i)), &[]);
        }
        self.set_topology_state(entity, TopologyState::default());
        if self.rules.templates()[self.entities.templates[i].0 as usize]
            .production_requires_placement
        {
            self.auto_production.wake_local(entity);
        }
        self.fog_sight(
            self.entities.owners[i],
            self.entities.templates[i],
            position.cell_floor(),
            true,
        );
    }
    pub(crate) fn commit_topology(&mut self, prepared: Vec<PreparedTopology>) {
        for PreparedTopology {
            op,
            pose,
            cells,
            lease,
        } in prepared
        {
            let entity = op.entity();
            match op {
                TopologyOp::Enter { host, .. } => {
                    self.entities.network.disconnect(entity);
                    self.suspend_entity_operations(entity);
                    self.remove_spatial_membership(entity);
                    self.release_topology_occupancy(entity);
                    self.set_topology_state(
                        entity,
                        TopologyState {
                            parent: Some(Parent::Container(host)),
                            blueprint: false,
                            restore_facing: 0,
                        },
                    );
                }
                TopologyOp::Attach { host, .. } => {
                    let restore_facing = self.facing_slot(entity).unwrap_or(0);
                    if self
                        .template_slot(host)
                        .is_some_and(|t| self.rules.templates()[t.0 as usize].sling.is_some())
                    {
                        self.entities.network.disconnect(entity);
                        self.suspend_entity_operations(entity);
                    }
                    self.release_topology_occupancy(entity);
                    self.set_topology_state(
                        entity,
                        TopologyState {
                            parent: Some(Parent::Attachment(host)),
                            blueprint: false,
                            restore_facing,
                        },
                    );
                    self.commit_spatial_pose(entity, pose.expect("prepared pose"));
                    self.presentation_teleport(entity);
                }
                TopologyOp::Release { .. } | TopologyOp::Exit { .. } => {
                    if matches!(op, TopologyOp::Release { .. })
                        && let Some(Parent::Container(host)) = self.topology_state(entity).parent
                    {
                        self.record_airborne_exit(host, entity);
                        if let Some(pass) = self
                            .entities
                            .vector_bodies
                            .get_mut(host.slot)
                            .and_then(|body| body.waypoints_mut()?.pass.as_mut())
                        {
                            pass.remaining = pass.limit + 1;
                        }
                    }
                    self.set_topology_state(entity, TopologyState::default());
                    let pose = pose.expect("prepared pose");
                    let i = entity.slot as usize;
                    self.entities.positions[i] = pose.position;
                    self.entities.heights[i] = pose.z;
                    self.entities.layers[i] = pose.layer;
                    self.entities.surfaces[i] = pose.surface_id;
                    self.insert_spatial_membership(entity);
                    if let TopologyOp::Release { profile, .. } = op {
                        let rate = self.rules.locomotors[profile.0 as usize]
                            .speed_per_tick
                            .expect("validated speed");
                        self.apply_impulse(entity, (0, 0, -i128::from(rate)), profile, true);
                        self.entities
                            .vector_bodies
                            .get_mut(entity.slot)
                            .expect("airborne")
                            .resume_on_landing = true;
                    } else {
                        self.occupy_cells(entity, pose.position, &cells, lease);
                        self.resume_entity_operations(entity);
                    }
                    self.presentation_teleport(entity);
                }
                TopologyOp::Detach { .. } => {
                    let was_sling = match self.topology_state(entity).parent {
                        Some(Parent::Attachment(host)) => self
                            .template_slot(host)
                            .is_some_and(|t| self.rules.templates()[t.0 as usize].sling.is_some()),
                        _ => false,
                    };
                    let restore_facing = self.topology_state(entity).restore_facing;
                    self.set_topology_state(entity, TopologyState::default());
                    let pose = pose.expect("prepared pose");
                    self.commit_spatial_pose(entity, pose);
                    self.occupy_cells(entity, pose.position, &cells, lease);
                    self.movement.set_facing(entity, restore_facing);
                    if was_sling {
                        self.resume_entity_operations(entity);
                    }
                    self.presentation_teleport(entity);
                }
                TopologyOp::Place { .. } => {
                    let pose = pose.expect("prepared pose");
                    self.activate_plan(entity, pose.position);
                    self.occupy_cells(entity, pose.position, &cells, lease);
                    self.presentation_placed(entity, pose);
                }
                TopologyOp::PlaceAt { .. } => {
                    let pose = pose.expect("prepared pose");
                    let moved = self.position_slot(entity) != Some(pose.position);
                    self.commit_spatial_pose(entity, pose);
                    self.activate_plan(entity, pose.position);
                    self.occupy_cells(entity, pose.position, &cells, lease);
                    if moved {
                        self.presentation_teleport(entity);
                    }
                    self.presentation_placed(entity, pose);
                }
            }
        }
    }
    pub(crate) fn refresh_attachments(&mut self) {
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
    pub(crate) fn hash_topology_slot(&self, slot: u32, hash: &mut hash::Fnv) {
        let state = self.topology_state_at(slot);
        if let Some(index) = self.entities.container_children.get(slot)
            && index.fire_after != 0
        {
            hash.u8(3);
            hash.u32(u32::from(index.fire_index));
            hash.u64(index.fire_after);
        }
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
                if matches!(state.parent, Some(Parent::Attachment(_))) {
                    hash.u16(state.restore_facing);
                }
            }
        }
    }
}
