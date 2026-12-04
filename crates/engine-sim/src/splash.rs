// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded splash contacts and damage falloff.
use super::events::{Bucket, Event};
use super::*;
use engine_schema::{ActorSelector, WarheadId};

pub(super) enum DamageContacts {
    Direct(Option<(SlotHandle, i64)>),
    Splash(Vec<(SlotHandle, i64)>),
}

impl DamageContacts {
    pub(super) fn into_iter(self) -> impl Iterator<Item = (SlotHandle, i64)> {
        let (direct, splash) = match self {
            Self::Direct(contact) => (contact, Vec::new()),
            Self::Splash(contacts) => (None, contacts),
        };
        direct.into_iter().chain(splash)
    }
}

impl Sim {
    /// Return the real projectile impact only for the original effect binding.
    pub(super) fn projectile_splash_pose(
        &self,
        event: Event,
        actor: ActorSelector,
        warhead: Option<WarheadId>,
        rebound: bool,
    ) -> Option<SpatialPose> {
        if event.bucket != Some(Bucket::ReachTarget)
            || rebound
            || !matches!(actor, ActorSelector::Self_ | ActorSelector::Target)
        {
            return None;
        }
        let SlotTarget::Entity(entity) = event.subject else {
            return None;
        };
        let def = &self.rules.warheads[warhead?.0 as usize];
        if def.cell_spread <= 0
            || (def.splash_shape != engine_schema::SplashShape::Sphere
                && !self.is_swept_projectile_impact(entity))
        {
            return None;
        }
        self.entities
            .vector_bodies
            .get(entity.slot)
            .filter(|body| body.phase == crate::vector_body::MotionPhase::Projectile)?;
        self.spatial_pose_slot(entity)
    }
    /// Expand direct or area damage before merging and reserving writes.
    /// Only area searches spend the shared spatial work budget.
    pub(super) fn damage_contacts(
        &self,
        center: SlotHandle,
        damage: i64,
        warhead: Option<WarheadId>,
        budget: &mut usize,
    ) -> Result<DamageContacts, ()> {
        if let Some(id) = warhead.filter(|id| self.rules.warheads[id.0 as usize].cell_spread > 0) {
            let Some(pose) = self.spatial_pose_slot(center) else {
                return Ok(DamageContacts::Direct(None));
            };
            self.pose_damage_contacts(pose, damage, id, budget)
        } else {
            Ok(DamageContacts::Direct(Some((center, damage))))
        }
    }

    /// Ground targets have no direct entity; only positive-radius splash contacts apply.
    pub(super) fn ground_damage_contacts(
        &self,
        center: Position,
        damage: i64,
        warhead: Option<WarheadId>,
        budget: &mut usize,
    ) -> Result<DamageContacts, ()> {
        let Some(id) = warhead.filter(|id| self.rules.warheads[id.0 as usize].cell_spread > 0)
        else {
            return Ok(DamageContacts::Direct(None));
        };
        let pose = SpatialPose {
            position: center,
            z: self.terrain_z(center).unwrap_or(SimFixed::from_bits(0)),
            layer: Layer::Ground,
            surface_id: 0,
        };
        self.pose_damage_contacts(pose, damage, id, budget)
    }

    pub(super) fn pose_damage_contacts(
        &self,
        pose: SpatialPose,
        damage: i64,
        id: WarheadId,
        budget: &mut usize,
    ) -> Result<DamageContacts, ()> {
        let mut contacts = self.splash_contacts_at(pose, id, budget)?;
        for (_, factor) in &mut contacts {
            *factor = (i128::from(damage) * i128::from(*factor) / (1_i128 << 32)) as i64;
        }
        Ok(DamageContacts::Splash(contacts))
    }

    /// Positive-radius warheads only. Scale is Q32.32, before armor response.
    #[cfg(test)]
    pub(super) fn splash_contacts(
        &self,
        center: Position,
        warhead: WarheadId,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        let pose = SpatialPose {
            position: center,
            z: self.terrain_z(center).unwrap_or(SimFixed::from_bits(0)),
            layer: Layer::Ground,
            surface_id: 0,
        };
        self.splash_contacts_at(pose, warhead, budget)
    }

    fn splash_contacts_at(
        &self,
        center: SpatialPose,
        warhead: WarheadId,
        budget: &mut usize,
    ) -> Result<Vec<(SlotHandle, i64)>, ()> {
        let def = &self.rules.warheads[warhead.0 as usize];
        let area = spatial::SearchArea::world(
            center,
            def.cell_spread,
            engine_schema::AreaShape::Cylinder,
        )?;
        let mut contacts = self.spatial.in_splash(
            area,
            def.splash_shape,
            |slot| self.indexed_pose(slot),
            area_effects::layer(def.splash_layer),
            def.splash_surface_id,
            budget,
        )?;
        if self.movement.has_footprints()
            && area_effects::layer(def.splash_layer) == Layer::Ground
            && def.splash_surface_id == 0
        {
            // A multi-cell footprint is indexed by its anchor in the spatial
            // index; use its actual occupied cells for both discovery and distance.
            contacts.retain(|&(entity, _)| {
                self.spatial_pose_slot(entity)
                    .is_none_or(|pose| !self.has_occupied_multi_cell_footprint(entity, pose))
            });
            if let Some((first, last)) = self
                .map
                .as_ref()
                .and_then(|map| map.bounds())
                .and_then(|bounds| area.clipped_cells(bounds))
            {
                self.movement
                    .visit_footprints(first, last, budget, |cell, entity| {
                        let Some((indexed, pose)) = self.indexed_pose(entity.slot) else {
                            return Ok(());
                        };
                        if indexed != entity || !spatial::is_base_ground(pose) {
                            return Ok(());
                        }
                        let position = Position {
                            x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1_i64 << 31)),
                            y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1_i64 << 31)),
                        };
                        if let Some(distance) = area.splash_pose_distance(
                            SpatialPose { position, ..pose },
                            def.splash_shape,
                        ) {
                            contacts.push((entity, distance));
                        }
                        Ok(())
                    })?;
            }
            contacts.sort_unstable_by_key(|&(entity, distance)| (entity, distance));
            contacts.dedup_by_key(|entry| entry.0);
        }
        let one = 1_i128 << 32;
        for (_, distance) in &mut contacts {
            *distance = (one
                - (one - i128::from(def.percent_at_max)) * i128::from(*distance)
                    / i128::from(def.cell_spread)) as i64;
        }
        Ok(contacts)
    }
}

#[cfg(test)]
mod rebound_tests;
#[cfg(test)]
mod sphere_tests;
#[cfg(test)]
mod tests;
