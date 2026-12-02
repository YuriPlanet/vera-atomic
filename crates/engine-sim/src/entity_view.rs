// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.slot_handles()
            .map(|handle| self.registry.id(handle).expect("registered live entity"))
    }
    pub fn is_alive(&self, id: EntityId) -> bool {
        self.registry.get(id).is_some_and(|e| self.is_alive_slot(e))
    }
    pub fn position(&self, id: EntityId) -> Option<Position> {
        self.position_slot(self.registry.get(id)?)
    }
    pub fn spatial_pose(&self, id: EntityId) -> Option<SpatialPose> {
        self.spatial_pose_slot(self.registry.get(id)?)
    }
    pub fn owner(&self, id: EntityId) -> Option<HouseId> {
        self.owner_slot(self.registry.get(id)?)
    }
    pub fn template(&self, id: EntityId) -> Option<TemplateId> {
        self.template_slot(self.registry.get(id)?)
    }
    /// Whether this live entity is a blueprint awaiting placement.
    pub fn is_blueprint_pending(&self, id: EntityId) -> Option<bool> {
        let entity = self.registry.get(id)?;
        if !self.is_alive_slot(entity) {
            return None;
        }
        Some(self.topology_blueprint_pending(entity))
    }
    pub fn facing(&self, id: EntityId) -> Option<u16> {
        self.facing_slot(self.registry.get(id)?)
    }
    pub fn has_tag(&self, target: ScopeTarget, tag: TagId) -> bool {
        self.resolve_target(target)
            .is_some_and(|t| self.has_tag_slot(t, tag))
    }
    pub fn counter(&self, target: ScopeTarget, id: CounterId) -> Option<i64> {
        self.counter_slot(self.resolve_target(target)?, id)
    }
    pub(super) fn resolve_target(&self, target: ScopeTarget) -> Option<SlotTarget> {
        Some(match target {
            ScopeTarget::Entity(e) => SlotTarget::Entity(self.registry.get(e)?),
            ScopeTarget::House(h) => SlotTarget::House(h),
            ScopeTarget::Ally(a) => SlotTarget::Ally(a),
            ScopeTarget::Side(s) => SlotTarget::Side(s),
            ScopeTarget::Global => SlotTarget::Global,
        })
    }
    pub(super) fn movement_entities(&self, entities: &[EntityId]) -> Vec<SlotHandle> {
        let invalid = SlotHandle {
            slot: MAX_ENTITIES as u32,
            generation: 0,
        };
        entities
            .iter()
            .map(|&id| self.registry.get(id).unwrap_or(invalid))
            .collect()
    }
    pub(super) fn slot_handles(&self) -> impl Iterator<Item = SlotHandle> + '_ {
        self.entities
            .live
            .iter()
            .enumerate()
            .filter(|(_, live)| **live)
            .map(|(slot, _)| SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            })
    }
    pub(super) fn is_alive_slot(&self, entity: SlotHandle) -> bool {
        self.entities
            .live
            .get(entity.slot as usize)
            .copied()
            .unwrap_or(false)
            && self.entities.generations[entity.slot as usize] == entity.generation
    }
    pub(super) fn position_slot(&self, entity: SlotHandle) -> Option<Position> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.entities.positions[entity.slot as usize])
    }
    pub(super) fn spatial_pose_slot(&self, entity: SlotHandle) -> Option<SpatialPose> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.stored_spatial_pose(entity.slot as usize))
    }
    pub(super) fn stored_spatial_pose(&self, i: usize) -> SpatialPose {
        SpatialPose {
            position: self.entities.positions[i],
            z: self.entities.heights[i],
            layer: self.entities.layers[i],
            surface_id: self.entities.surfaces[i],
        }
    }
    pub(super) fn indexed_pose(&self, slot: u32) -> Option<(SlotHandle, SpatialPose)> {
        let entity = SlotHandle {
            slot,
            generation: *self.entities.generations.get(slot as usize)?,
        };
        Some((entity, self.spatial_pose_slot(entity)?))
    }
    pub(super) fn terrain_z(&self, position: Position) -> Option<SimFixed> {
        let cell = self.map.as_ref()?.cell(position.cell_floor())?;
        Some(engine_math::terrain_level_z(cell.height))
    }
    pub(super) fn commit_spatial_pose(&mut self, entity: SlotHandle, pose: SpatialPose) {
        let old = self.spatial_pose_slot(entity).expect("live entity");
        let moved = old.position != pose.position;
        let reclassified = old.layer != pose.layer || old.surface_id != pose.surface_id;
        if moved || reclassified {
            let vitality = self.entities.health.get(entity.slot).is_some();
            let old_membership = spatial::Membership::for_pose(old, vitality);
            let new_membership = spatial::Membership::for_pose(pose, vitality);
            if old_membership == new_membership {
                self.spatial
                    .moved(entity, old.position, pose.position, old_membership);
            } else {
                self.spatial.remove(entity, old.position, old_membership);
                self.spatial.insert(entity, pose.position, new_membership);
            }
        }
        let i = entity.slot as usize;
        if moved {
            self.entities.positions[i] = pose.position;
        }
        self.entities.heights[i] = pose.z;
        if reclassified {
            self.entities.layers[i] = pose.layer;
            self.entities.surfaces[i] = pose.surface_id;
        }
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    pub(super) fn owner_slot(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.owners[entity.slot as usize])
    }
    pub(super) fn template_slot(&self, entity: SlotHandle) -> Option<TemplateId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.templates[entity.slot as usize])
    }
    pub(super) fn facing_slot(&self, entity: SlotHandle) -> Option<u16> {
        self.is_alive_slot(entity)
            .then(|| self.topology_facing(entity))
    }
    pub(super) fn has_tag_slot(&self, target: SlotTarget, tag: TagId) -> bool {
        let i = tag.0 as usize;
        match target {
            SlotTarget::Entity(e) => {
                self.is_alive_slot(e)
                    && self
                        .entities
                        .entity_tags
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.contains(e.slot as usize))
            }
            SlotTarget::House(h) => self
                .houses
                .get(h.0 as usize)
                .is_some_and(|house| house.tags.contains(i)),
            target => self
                .group(target)
                .is_some_and(|group| group.tags.contains(tag.0 as usize)),
        }
    }
    pub(super) fn counter_slot(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let def = self.rules.counters().get(id.0 as usize)?;
        match (target, def.scope) {
            (SlotTarget::Entity(e), Scope::Entity) if self.is_alive_slot(e) => Some(
                self.entities.entity_counters[id.0 as usize]
                    .as_ref()
                    .and_then(|s| s.get(e.slot))
                    .copied()
                    .unwrap_or(def.initial),
            ),
            (SlotTarget::House(h), Scope::House) => self
                .houses
                .get(h.0 as usize)
                .map(|house| house.counters[self.house_counter_index[id.0 as usize].unwrap()]),
            (target @ SlotTarget::Ally(_), Scope::Ally)
            | (target @ SlotTarget::Global, Scope::Global) => {
                Some(self.group(target).map_or(def.initial, |group| {
                    group
                        .counters
                        .binary_search_by_key(&id, |entry| entry.0)
                        .ok()
                        .map_or(def.initial, |i| group.counters[i].1)
                }))
            }
            _ => None,
        }
    }
}
