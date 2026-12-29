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
        self.transfer_map_sources(entity, old, house);
        self.cancel_transferred_receipts(entity);
        let releases = self.detach_releases(entity);
        self.retire_entity_operations(entity, false, &releases);
        self.forget_weapon_operations(entity);
        self.release_aim(entity);
        self.clear_force_attack(entity);
        self.cancel_combat_movement(entity);
        self.invalidate_service_clients(entity);
        self.entities.retire_visit(entity);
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
            if let Some(w) = &mut self.watches {
                w.owned(old, tag);
                w.owned(house, tag);
            }
            self.auto_production.wake_tag(old, tag);
            self.auto_production.wake_tag(house, tag);
        }
        self.forget_producer(entity, true);
        self.change_product_count(old, self.entities.templates[slot], -1);
        self.change_product_count(house, self.entities.templates[slot], 1);
        self.entities.owners[slot] = house;
        self.watch_identity_change(entity);
        self.movement.set_lease_house(entity, house);
        self.mount_auto_production(entity, self.entities.templates[slot], house);
        self.mount_house_factory(entity, self.entities.templates[slot], house);
        self.attach_releases(entity, house, releases);
        self.capture_exit_product(entity, house);
        if !self.on_exit_track(entity) {
            self.mount_route_cycle(entity, self.entities.templates[slot]);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ownership {
    Lease {
        source: SlotHandle,
        original: HouseId,
        since: u64,
    },
    Permanent,
}

/// Resolved relationship for clients. The caller must still filter both
/// endpoints through the current observer's visible packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerBinding {
    Temporary { source: EntityId, since: u64 },
    Permanent,
}

impl Sim {
    pub fn owner_binding(&self, entity: EntityId) -> Option<OwnerBinding> {
        let handle = self.registry.get(entity)?;
        Some(match *self.entities.ownership.get(handle.slot)? {
            Ownership::Permanent => OwnerBinding::Permanent,
            Ownership::Lease { source, since, .. } => OwnerBinding::Temporary {
                source: self.registry.id(source)?,
                since,
            },
        })
    }
    pub fn has_owner_links(&self) -> bool {
        !self.entities.dependents.values.is_empty()
    }
    pub(crate) fn dependents(&self, source: SlotHandle) -> &[SlotHandle] {
        self.entities
            .dependents
            .get(source.slot)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn forget_binding(&mut self, target: SlotHandle) {
        if let Some(Ownership::Lease { source, .. }) = self.entities.ownership.remove(target.slot)
            && let Some(list) = self.entities.dependents.get_mut(source.slot)
            && let Ok(idx) = list.binary_search(&target)
        {
            list.remove(idx);
            if list.is_empty() {
                self.entities.dependents.remove(source.slot);
            }
        }
    }

    pub(crate) fn install_binding(&mut self, target: SlotHandle, binding: Ownership) {
        self.forget_binding(target);
        if let Ownership::Lease { source, .. } = binding {
            if self.entities.dependents.get(source.slot).is_none() {
                self.entities.dependents.insert(source.slot, Vec::new());
            }
            let list = self.entities.dependents.get_mut(source.slot).unwrap();
            if let Err(index) = list.binary_search(&target) {
                list.insert(index, target);
            }
        }
        self.entities.ownership.insert(target.slot, binding);
    }

    // Direct scenario removals have no event bucket. In normal play the
    // preflighted owner writes have already restored and detached dependents.
    pub(crate) fn drop_owner_links(&mut self, entity: SlotHandle) {
        self.forget_binding(entity);
        if let Some(list) = self.entities.dependents.remove(entity.slot) {
            for id in list {
                if self.is_alive_slot(id)
                    && let Some(Ownership::Lease { original, .. }) =
                        self.entities.ownership.remove(id.slot)
                {
                    self.commit_owner_change(id, original);
                }
            }
        }
    }

    pub(crate) fn rekey_owner_links(
        &mut self,
        old: SlotHandle,
        new: SlotHandle,
        binding: Option<Ownership>,
        list: Option<Vec<SlotHandle>>,
    ) {
        if let Some(b) = binding {
            self.install_binding(new, b);
        }
        if let Some(children) = list {
            for child in &children {
                if let Some(Ownership::Lease { source, .. }) =
                    self.entities.ownership.get_mut(child.slot)
                    && *source == old
                {
                    *source = new;
                }
            }
            self.entities.dependents.insert(new.slot, children);
        }
    }

    pub fn owner_link_count(&self, entity: EntityId) -> usize {
        self.registry
            .get(entity)
            .map_or(0, |id| self.dependents(id).len())
    }
    pub fn owner_bound(&self, entity: EntityId) -> bool {
        self.registry
            .get(entity)
            .is_some_and(|id| self.entities.ownership.get(id.slot).is_some())
    }
}
