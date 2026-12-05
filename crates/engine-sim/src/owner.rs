// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Owner snapshots share entity allocation and generation lifecycle.
use super::*;

impl Sim {
    pub(super) fn record_owner(&mut self, entity: SlotHandle) {
        let house = self.entities.owners[entity.slot as usize];
        self.entities.recorded_owner.insert(entity.slot, house);
    }

    pub(super) fn saved_owner(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.recorded_owner.get(entity.slot).copied())
            .flatten()
    }

    pub(super) fn clear_saved_owner(&mut self, entity: SlotHandle) {
        self.entities.recorded_owner.remove(entity.slot);
    }

    /// Caller preflights and marks operation refunds before this transition.
    pub(super) fn commit_owner_change(&mut self, entity: SlotHandle, house: HouseId) {
        let slot = entity.slot as usize;
        let old = self.entities.owners[slot];
        if old == house {
            return;
        }
        self.retire_entity_operations(entity, false);
        self.forget_weapon_operations(entity);
        self.clear_force_attack(entity);
        self.cancel_combat_movement(entity);
        self.entities.rally_points.remove(entity.slot);
        self.auto_production.unmount(old, entity);
        let mut tags: Vec<_> = self.entities.entity_components[slot]
            .tags
            .iter()
            .copied()
            .map(TagId)
            .collect();
        tags.extend_from_slice(self.entities.data_links.tags(entity));
        tags.sort_unstable();
        tags.dedup();
        for tag in tags {
            self.house_tags.change(old, tag, false);
            self.house_tags.change(house, tag, true);
            self.auto_production.wake_tag(old, tag);
            self.auto_production.wake_tag(house, tag);
        }
        self.entities.owners[slot] = house;
        self.movement.set_lease_house(entity, house);
        self.mount_auto_production(entity, self.entities.templates[slot], house);
        self.mount_house_factory(entity, self.entities.templates[slot], house);
        self.mount_route_cycle(entity, self.entities.templates[slot]);
    }
}
