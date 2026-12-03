// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Common registration for command-spawned entities and launched projectiles.

use super::{HouseId, Sim, SlotHandle, SpatialPose, StepError, TemplateId, spatial::Membership};

impl Sim {
    pub(super) fn register_spawn(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
    ) -> Result<SlotHandle, StepError> {
        let air_profile = self.template_air_profile(template);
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
        self.mount_template_statuses(entity, template);

        let def = &self.rules.templates()[template.0 as usize];
        self.weapons.spawn(entity, def.weapon_slots.len());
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
