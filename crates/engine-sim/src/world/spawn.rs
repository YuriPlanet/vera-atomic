// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Common registration for command-spawned entities and launched projectiles.

use super::{
    Bucket, Event, HouseId, Layer, Position, Sim, SimFixed, SlotHandle, SlotTarget, SpatialPose,
    StepError, TemplateId, spatial::Membership,
};

impl Sim {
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
        let position = lease
            .and_then(|lease| {
                crate::movement::slot_center(
                    lease,
                    self.ground_access_for_template(template, house).slots,
                )
            })
            .unwrap_or(position);
        let pose = SpatialPose {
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
        };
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
    pub(crate) fn register_spawn(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
    ) -> Result<SlotHandle, StepError> {
        let air_profile = self.airborne_spawn_profile(template);
        let pose = if air_profile.is_some() {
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
        self.mount_template_statuses(entity, template);
        self.refresh_suspension(entity);

        let def = &self.rules.templates()[template.0 as usize];
        let has_weapon = self.template_has_weapon(template);
        self.weapons.spawn(entity, usize::from(has_weapon));
        if def.assistance.is_some_and(|a| a.while_charging.is_none()) {
            self.entities.network.listen(entity.slot);
        }
        if def.aim.is_some() {
            self.entities
                .aim_axes
                .insert(entity.slot, Default::default());
        }
        if let Some(max_hp) = def.max_hp {
            self.entities.health.insert(entity.slot, max_hp);
        }
        self.spatial.insert(
            entity,
            pose.position,
            Membership::for_pose(pose, def.max_hp.is_some()),
        );

        for index in 0..def.tags.len() {
            let tag = self.rules.templates()[template.0 as usize].tags[index];
            self.set_entity_tag(entity.slot, tag, true);
        }
        if !self.rules.templates()[template.0 as usize].blueprint {
            self.fog_sight(house, template, pose.position.cell_floor(), true);
        }
        if let Some(profile) = air_profile {
            self.mount_air_flight(entity, profile, pose);
        }
        self.mount_auto_production(entity, template, house);
        self.mount_house_factory(entity, template, house);
        self.mount_route_cycle(entity, template);
        self.event_rules
            .arm_entity(&mut self.timers, entity, template, self.frame);
        Ok(entity)
    }
}
