// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Common registration for command-spawned entities and launched projectiles.

use super::{
    Bucket, Event, HouseId, Layer, Position, Sim, SimFixed, SlotHandle, SlotTarget, SpatialPose,
    StepError, TemplateId,
};
use crate::spatial::Membership;

impl Sim {
    /// One geometry path for trusted spawns and products of a committed cast.
    pub(crate) fn spawn_ground_pose(
        &self,
        template: TemplateId,
        house: HouseId,
        position: Position,
        surface_id: u16,
        lease: Option<crate::movement::CellLease>,
    ) -> Result<SpatialPose, StepError> {
        let position = lease
            .and_then(|lease| {
                crate::movement::slot_center(
                    lease,
                    self.ground_access_for_template(template, house).slots,
                )
            })
            .unwrap_or(position);
        Ok(SpatialPose {
            position,
            z: if surface_id == 0 {
                self.terrain_z(position).unwrap_or(SimFixed::from_bits(0))
            } else {
                let node = engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(surface_id),
                    cell: position.cell_floor(),
                };
                crate::world::entity_view::terrain_height(
                    self.map
                        .as_deref()
                        .and_then(|map| map.surface_cell(node))
                        .ok_or(StepError::InvalidPosition)?,
                    position,
                )
            },
            layer: Layer::Ground,
            surface_id,
        })
    }

    pub(crate) fn spawn_root(
        &mut self,
        template: TemplateId,
        house: HouseId,
        position: Position,
        initial: Option<(u16, Option<i64>)>,
        surface_id: u16,
    ) -> Result<Event, StepError> {
        if house.0 as usize >= self.houses.len() {
            return Err(StepError::InvalidHouse(house));
        }
        let Some(def) = self.rules.templates().get(template.0 as usize) else {
            return Err(StepError::InvalidTemplate(template));
        };
        if def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| {
                locomotor.mode == Some(engine_schema::LocomotorMode::Ballistic)
            })
        {
            return Err(StepError::InvalidProjectileTemplate(template));
        }
        let mut leases = crate::topology::lease::LeaseTransaction::new(self, &[]);
        let lease = self
            .plan_spawn_lease_on_surface(
                &mut leases,
                template,
                house,
                (position, engine_map::SurfaceId(surface_id)),
                initial.is_some(),
                None,
            )
            .map_err(|()| StepError::InvalidPosition)?;
        let pose = self.spawn_ground_pose(template, house, position, surface_id, lease)?;
        let position = pose.position;
        let entity = self.register_spawn(template, house, pose)?;
        self.spawn_topology_as_with_lease(entity, template, position, initial.is_some(), lease);
        if let Some((facing, health)) = initial {
            self.movement.set_facing(entity, facing);
            if let Some(body) = self.entities.vector_bodies.get_mut(entity.slot) {
                body.ground_facing = facing;
                body.motion.facing = super::vector_motion::facing_vector(facing);
            }
            if let Some(health) = health {
                self.entities.health.insert(entity.slot, health);
            }
        }
        Ok(Event {
            bucket: Some(Bucket::Spawn),
            subject: SlotTarget::Entity(entity),
            source: None,
            caster_house: Some(house),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        })
    }
    /// Change a ground entity's template without replacing its slot or generation.
    /// Life, ownership, counters, timers and statuses stay attached to the same handle.
    pub(crate) fn replace_template_in_place(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        pose: SpatialPose,
        lease: Option<crate::movement::CellLease>,
        life_ratio: bool,
    ) {
        let slot = entity.slot;
        let house = self.entities.owners[slot as usize];
        let old_template = self.entities.templates[slot as usize];
        let old_def = self.rules.templates()[old_template.0 as usize].clone();
        let new_def = self.rules.templates()[template.0 as usize].clone();
        let old_hp = self.entities.health.get(slot).copied();
        let new_hp = new_def.max_hp.map(|new_max| {
            old_hp
                .map(|old_hp| {
                    if life_ratio {
                        let old_max = old_def.max_hp.expect("validated life ratio");
                        ((i128::from(old_hp) * i128::from(new_max)) / i128::from(old_max))
                            .clamp(1, i128::from(new_max)) as i64
                    } else {
                        old_hp.min(new_max).max(1)
                    }
                })
                .unwrap_or(new_max)
        });
        let old_pose = self.spatial_pose_slot(entity);
        self.entities.retire_visit(entity);
        if old_def.surface_service.is_some() {
            self.invalidate_service_clients(entity);
        }
        let cooldowns = self.detach_ability_cooldowns(entity);
        self.retire_entity_operations(entity, false, &[]);
        self.auto_production.unmount(house, entity);
        if !old_def.blueprint
            && let Some(old_pose) = old_pose
        {
            self.fog_sight(house, old_template, old_pose.position.cell_floor(), false);
        }
        if let Some(old_pose) = old_pose {
            self.watch_sensor_removal(old_template, old_pose);
            let membership = Membership::for_pose(old_pose, old_hp.is_some());
            self.spatial.remove(entity, old_pose.position, membership);
        }
        self.surface_passability.crossings.remove(entity.slot);
        self.weapons.despawn(entity);
        let facing = self.movement.facing(entity);
        self.release_topology_occupancy(entity);
        // Publish the destination pose before re-indexing tags and cells: spatial tag
        // updates and fog contributions read the stored position.
        let index = slot as usize;
        self.entities.positions[index] = pose.position;
        self.entities.heights[index] = pose.z;
        self.entities.layers[index] = pose.layer;
        self.entities.surfaces[index] = pose.surface_id;
        for &tag in &old_def.tags {
            if !new_def.tags.contains(&tag) {
                self.set_entity_tag(entity.slot, tag, false);
            }
        }
        self.entities.templates[slot as usize] = template;
        if old_template != template {
            self.change_product_count(house, old_template, -1);
            self.change_product_count(house, template, 1);
        }
        for &tag in &new_def.tags {
            if !old_def.tags.contains(&tag) {
                self.set_entity_tag(entity.slot, tag, true);
            }
        }
        match new_hp {
            Some(hp) => {
                self.entities.health.insert(slot, hp);
            }
            None => {
                self.entities.health.remove(slot);
            }
        }
        self.mount_template_statuses(entity, template);
        let has_weapon = self.template_has_weapon(template);
        // An in-place form change is not a fresh birth wave.
        self.weapons.spawn(entity, has_weapon, self.frame, 0);
        self.entities.aim_axes.remove(slot);
        if let Some(axis) = crate::weapons::AxisState::mounted(&new_def) {
            self.entities.aim_axes.insert(slot, axis);
        }
        if new_def
            .assistance
            .is_some_and(|a| a.while_charging.is_none())
        {
            self.entities.network.listen(slot);
        }
        let cells = self
            .template_cells(template, pose.position.cell_floor())
            .expect("validated in-place footprint");
        self.occupy_cells(entity, pose.position, &cells, lease);
        self.movement.set_facing(entity, facing);
        self.refresh_suspension(entity);
        self.spatial.insert(
            entity,
            pose.position,
            Membership::for_pose(pose, new_def.max_hp.is_some()),
        );
        if !new_def.blueprint {
            self.fog_sight(house, template, pose.position.cell_floor(), true);
        }
        self.mount_auto_production(entity, template, house);
        self.mount_house_factory(entity, template, house);
        self.mount_route_cycle(entity, template);
        self.attach_ability_cooldowns(entity, cooldowns);
        if self.watches.is_some() {
            self.watch_pose(entity, old_pose, Some(pose), &[]);
        }
        self.event_rules
            .arm_entity(&mut self.timers, entity, template, self.frame);
    }

    pub(crate) fn register_spawn(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
    ) -> Result<SlotHandle, StepError> {
        self.register_spawn_with_service(template, house, pose, None)
    }

    /// Bind a reserved service exit before publishing sight or spatial tags.
    pub(crate) fn register_spawn_with_service(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
        service: Option<crate::air_flight::ServiceLease>,
    ) -> Result<SlotHandle, StepError> {
        self.register_birth(template, house, pose, service, None, false)
    }

    pub(crate) fn register_birth(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
        service: Option<crate::air_flight::ServiceLease>,
        parent: Option<SlotHandle>,
        staged: bool,
    ) -> Result<SlotHandle, StepError> {
        debug_assert!(service.is_none() || parent.is_none());
        let air_profile = self.airborne_spawn_profile(template).filter(|_| !staged);
        let pose = if let Some(lease) = service {
            self.service_pose(lease).ok_or(StepError::InvalidPosition)?
        } else if air_profile.is_some() {
            self.air_spawn_pose(template, pose.position)
                .ok_or(StepError::InvalidPosition)?
        } else {
            pose
        };
        if !self.registry.can_allocate() {
            return Err(StepError::EntityCapacity);
        }
        let entity = self.entities.allocate(template, house, pose)?;
        self.movement.register_entity_slot(entity.slot);
        self.registry.insert(entity).expect("capacity checked");
        self.change_product_count(house, template, 1);
        if let Some(host) = parent {
            self.register_contained(entity, host);
        }
        self.mount_template_statuses(entity, template);
        self.refresh_suspension(entity);

        let def = &self.rules.templates()[template.0 as usize];
        let has_weapon = self.template_has_weapon(template);
        self.weapons.spawn(
            entity,
            has_weapon,
            self.frame,
            self.rules
                .diplomacy
                .map_or(0, |policy| policy.initial_scan_spread),
        );
        if def.assistance.is_some_and(|a| a.while_charging.is_none()) {
            self.entities.network.listen(entity.slot);
        }
        if let Some(axis) = crate::weapons::AxisState::mounted(def) {
            self.entities.aim_axes.insert(entity.slot, axis);
        }
        if let Some(max_hp) = def.max_hp {
            self.entities.health.insert(entity.slot, max_hp);
        }
        let has_hp = def.max_hp.is_some();
        let tag_count = def.tags.len();
        if let Some(profile) = air_profile {
            self.mount_air_flight(entity, profile, pose);
        }
        if let Some(lease) = service {
            let facing = self.service_facing(lease);
            self.entities
                .vector_bodies
                .get_mut(entity.slot)
                .expect("flight service")
                .ground_facing = facing;
            self.entities.bind_service(entity, lease);
        }
        let spatial = self.is_spatial(entity);
        if spatial {
            self.spatial
                .insert(entity, pose.position, Membership::for_pose(pose, has_hp));
        }
        for index in 0..tag_count {
            let tag = self.rules.templates()[template.0 as usize].tags[index];
            self.set_entity_tag(entity.slot, tag, true);
        }
        if spatial && !self.rules.templates()[template.0 as usize].blueprint {
            self.fog_sight(house, template, pose.position.cell_floor(), true);
        }
        self.mount_auto_production(entity, template, house);
        if parent.is_none() {
            self.mount_house_factory(entity, template, house);
            if !staged {
                self.mount_route_cycle(entity, template);
            }
        }
        self.event_rules
            .arm_entity(&mut self.timers, entity, template, self.frame);
        if self.watches.is_some() {
            self.watch_pose(
                entity,
                None,
                (spatial && !self.rules.templates()[template.0 as usize].blueprint).then_some(pose),
                &[],
            );
        }
        Ok(entity)
    }
}
