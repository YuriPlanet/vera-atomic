// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Owner snapshots share entity allocation and generation lifecycle.
use super::*;

impl Sim {
    pub(crate) fn record_owner(&mut self, entity: SlotHandle) {
        let house = self.entities.owners[entity.slot as usize];
        self.entities.recorded_owner.insert(entity.slot, house);
    }

    pub(crate) fn saved_owner(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.recorded_owner.get(entity.slot).copied())
            .flatten()
    }

    pub(crate) fn clear_saved_owner(&mut self, entity: SlotHandle) {
        self.entities.recorded_owner.remove(entity.slot);
    }

    /// Caller preflights and marks operation refunds before this transition.
    pub(crate) fn commit_owner_change(&mut self, entity: SlotHandle, house: HouseId) {
        let slot = entity.slot as usize;
        let old = self.entities.owners[slot];
        if old == house {
            return;
        }
        self.entities.network.disconnect(entity);
        if !self.topology_blueprint_pending(entity)
            && let Some(pose) = self.spatial_pose_slot(entity)
        {
            self.fog_sight(
                old,
                self.entities.templates[slot],
                pose.position.cell_floor(),
                false,
            );
            self.fog_sight(
                house,
                self.entities.templates[slot],
                pose.position.cell_floor(),
                true,
            );
        }
        let releases = self.detach_releases(entity);
        self.retire_entity_operations(entity, false, &releases);
        self.forget_weapon_operations(entity);
        self.release_aim(entity);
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
        self.forget_producer(entity, true);
        self.change_product_count(old, self.entities.templates[slot], -1);
        self.change_product_count(house, self.entities.templates[slot], 1);
        self.entities.owners[slot] = house;
        self.movement.set_lease_house(entity, house);
        self.mount_auto_production(entity, self.entities.templates[slot], house);
        self.mount_house_factory(entity, self.entities.templates[slot], house);
        self.attach_releases(entity, house, releases);
        self.mount_route_cycle(entity, self.entities.templates[slot]);
    }
}
