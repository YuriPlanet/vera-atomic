// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived, sparse membership of house-scoped production managers.

use super::*;

#[derive(Clone, Copy)]
struct Member {
    handle: SlotHandle,
    house: HouseId,
    template: TemplateId,
}

#[derive(Default)]
pub(super) struct HouseFactories {
    members: Vec<Option<Member>>,
    groups: Vec<((HouseId, QueueManagerId), storage::BitSet)>,
    lanes: Vec<((HouseId, QueueManagerId), usize)>,
}

impl HouseFactories {
    pub(super) fn lane(&self, house: HouseId, manager: QueueManagerId) -> Option<usize> {
        self.lanes
            .binary_search_by_key(&(house, manager), |entry| entry.0)
            .ok()
            .map(|index| self.lanes[index].1)
    }

    pub(super) fn ensure_lane(&mut self, house: HouseId, manager: QueueManagerId) -> Option<usize> {
        let key = (house, manager);
        match self.lanes.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => Some(self.lanes[index].1),
            Err(at) => {
                let index = MAX_ENTITIES.checked_add(self.lanes.len())?;
                u32::try_from(index).ok()?;
                self.lanes.insert(at, (key, index));
                Some(index)
            }
        }
    }

    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        h.u64(self.lanes.len() as u64);
        for &((house, manager), index) in &self.lanes {
            h.u32(house.0);
            h.u32(manager.0);
            h.u64(index as u64);
        }
    }

    pub(super) fn mount(
        &mut self,
        rules: &Rules,
        factory: SlotHandle,
        template: TemplateId,
        house: HouseId,
    ) {
        self.unmount(rules, factory);
        let mut managers: Vec<_> = rules.templates()[template.0 as usize]
            .abilities
            .iter()
            .filter_map(|ability| rules.abilities.get(ability.0 as usize)?.queue_manager)
            .filter(|id| {
                rules
                    .queue_managers
                    .get(id.0 as usize)
                    .is_some_and(|m| m.scope == Some(Scope::House))
            })
            .collect();
        managers.sort_unstable();
        managers.dedup();
        if managers.is_empty() {
            return;
        }
        let slot = factory.slot as usize;
        if self.members.len() <= slot {
            self.members.resize(slot + 1, None);
        }
        self.members[slot] = Some(Member {
            handle: factory,
            house,
            template,
        });
        for manager in managers {
            let key = (house, manager);
            let index = self
                .groups
                .binary_search_by_key(&key, |entry| entry.0)
                .unwrap_or_else(|index| {
                    self.groups.insert(index, (key, storage::BitSet::default()));
                    index
                });
            self.groups[index].1.set(slot, true);
        }
    }

    pub(super) fn unmount(&mut self, rules: &Rules, factory: SlotHandle) {
        let slot = factory.slot as usize;
        let Some(member) = self.members.get(slot).copied().flatten() else {
            return;
        };
        if member.handle != factory {
            return;
        }
        for ability in &rules.templates()[member.template.0 as usize].abilities {
            let Some(manager) = rules
                .abilities
                .get(ability.0 as usize)
                .and_then(|def| def.queue_manager)
            else {
                continue;
            };
            if let Ok(i) = self
                .groups
                .binary_search_by_key(&(member.house, manager), |entry| entry.0)
            {
                self.groups[i].1.set(slot, false);
            }
        }
        self.members[slot] = None;
    }

    /// Prefer the lane's last factory, then choose the lowest eligible slot.
    pub(super) fn choose(
        &self,
        sim: &Sim,
        house: HouseId,
        manager: QueueManagerId,
        ability: AbilityId,
        preferred: SlotHandle,
    ) -> Option<SlotHandle> {
        let valid = |handle: SlotHandle| {
            self.members
                .get(handle.slot as usize)
                .copied()
                .flatten()
                .is_some_and(|member| member.handle == handle && member.house == house)
                && sim.is_alive_slot(handle)
                && sim.owner_slot(handle) == Some(house)
                && sim
                    .spatial_pose_slot(handle)
                    .is_some_and(|pose| pose.layer == Layer::Ground)
                && sim
                    .template_slot(handle)
                    .is_some_and(|id| rules_ability(&sim.rules, id, ability, manager))
        };
        if valid(preferred) {
            return Some(preferred);
        }
        let group = self
            .groups
            .binary_search_by_key(&(house, manager), |entry| entry.0)
            .ok()?;
        self.groups[group]
            .1
            .iter_from(0)
            .filter_map(|slot| self.members.get(slot).copied().flatten())
            .map(|member| member.handle)
            .find(|&handle| valid(handle))
    }
}

impl Sim {
    /// Assign concurrency slots in queue order, skipping orders whose required
    /// ability has no eligible factory. The order retains its own preference.
    pub(super) fn house_assignments(
        &self,
        lane: &Lane,
        concurrency: usize,
    ) -> Vec<(usize, SlotHandle)> {
        let QueueKey::House(house, manager) = lane.key else {
            return Vec::new();
        };
        lane.orders
            .iter()
            .enumerate()
            .filter_map(|(index, order)| {
                self.production
                    .house_factories
                    .choose(self, house, manager, order.ability, order.factory)
                    .map(|factory| (index, factory))
            })
            .take(concurrency)
            .collect()
    }

    pub(super) fn factory_lane_index(&self, factory: SlotHandle) -> Option<usize> {
        let template = self.template_slot(factory)?;
        let ability = self.rules.templates()[template.0 as usize]
            .abilities
            .iter()
            .copied()
            .find(|id| {
                self.rules
                    .abilities
                    .get(id.0 as usize)
                    .is_some_and(|def| def.queue_manager.is_some())
            })?;
        match self.production_slots(factory, ability)?.0 {
            QueueKey::Entity(factory, _) => Some(factory.slot as usize),
            QueueKey::House(house, manager) => self.production.house_factories.lane(house, manager),
        }
    }

    pub(crate) fn mount_house_factory(
        &mut self,
        factory: SlotHandle,
        template: TemplateId,
        house: HouseId,
    ) {
        self.production
            .house_factories
            .mount(&self.rules, factory, template, house);
        self.wake_house_factory_queues(template, house);
    }

    pub(crate) fn unmount_house_factory(&mut self, factory: SlotHandle) {
        let Some(template) = self.template_slot(factory) else {
            return;
        };
        let Some(house) = self.owner_slot(factory) else {
            return;
        };
        self.production
            .house_factories
            .unmount(&self.rules, factory);
        self.wake_house_factory_queues(template, house);
    }

    pub(super) fn wake_house_factory_queues(&mut self, template: TemplateId, house: HouseId) {
        let mut managers: Vec<_> = self.rules.templates()[template.0 as usize]
            .abilities
            .iter()
            .filter_map(|id| self.rules.abilities.get(id.0 as usize)?.queue_manager)
            .filter(|id| self.rules.queue_managers[id.0 as usize].scope == Some(Scope::House))
            .collect();
        managers.sort_unstable();
        managers.dedup();
        for manager in managers {
            let Some(index) = self.production.house_factories.lane(house, manager) else {
                continue;
            };
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            self.production.unschedule(Ready {
                due: lane.due,
                factory: lane.factory,
                index,
            });
            self.reschedule_next(lane);
        }
    }
}

fn rules_ability(
    rules: &Rules,
    template: TemplateId,
    ability: AbilityId,
    manager: QueueManagerId,
) -> bool {
    rules.templates()[template.0 as usize]
        .abilities
        .contains(&ability)
        && rules
            .abilities
            .get(ability.0 as usize)
            .is_some_and(|def| def.queue_manager == Some(manager))
}
