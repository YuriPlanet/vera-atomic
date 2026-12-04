// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived, sparse membership of house-scoped production abilities.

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
    groups: Vec<((HouseId, AbilityId), storage::BitSet, usize)>,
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
        let mut abilities: Vec<_> = rules.templates()[template.0 as usize]
            .abilities
            .iter()
            .copied()
            .filter(|ability| {
                rules
                    .abilities
                    .get(ability.0 as usize)
                    .and_then(|def| def.queue_manager)
                    .and_then(|id| rules.queue_managers.get(id.0 as usize))
                    .is_some_and(|m| m.scope == Some(Scope::House))
            })
            .collect();
        abilities.sort_unstable();
        abilities.dedup();
        if abilities.is_empty() {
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
        for ability in abilities {
            let key = (house, ability);
            let index = self
                .groups
                .binary_search_by_key(&key, |entry| entry.0)
                .unwrap_or_else(|index| {
                    self.groups
                        .insert(index, (key, storage::BitSet::default(), 0));
                    index
                });
            self.groups[index].1.set(slot, true);
            self.groups[index].2 += 1;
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
            if let Ok(i) = self
                .groups
                .binary_search_by_key(&(member.house, *ability), |entry| entry.0)
                && self.groups[i].1.contains(slot)
            {
                self.groups[i].1.set(slot, false);
                self.groups[i].2 -= 1;
                if self.groups[i].2 == 0 {
                    self.groups.remove(i);
                }
            }
        }
        self.members[slot] = None;
    }

    fn candidates(
        &self,
        house: HouseId,
        ability: AbilityId,
    ) -> impl Iterator<Item = SlotHandle> + '_ {
        self.groups
            .binary_search_by_key(&(house, ability), |entry| entry.0)
            .ok()
            .into_iter()
            .flat_map(|group| self.groups[group].1.iter_from(0))
            .filter_map(|slot| self.members.get(slot).copied().flatten())
            .map(|member| member.handle)
    }

    fn eligible(
        &self,
        sim: &Sim,
        house: HouseId,
        manager: QueueManagerId,
        ability: AbilityId,
        handle: SlotHandle,
    ) -> bool {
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
        if self.eligible(sim, house, manager, ability, preferred) {
            return Some(preferred);
        }
        self.candidates(house, ability)
            .find(|&handle| self.eligible(sim, house, manager, ability, handle))
    }

    /// Prefer the current producer; otherwise use the first available slot.
    pub(super) fn choose_cast(
        &self,
        sim: &Sim,
        house: HouseId,
        manager: QueueManagerId,
        ability: AbilityId,
        preferred: SlotHandle,
        lane: &Lane,
    ) -> Option<SlotHandle> {
        let mut occupied: Vec<_> = lane
            .orders
            .iter()
            .filter_map(|operation| {
                let queue = operation.queue(&sim.operation_store);
                queue.casting.then_some(queue.factory)
            })
            .collect();
        occupied.sort_unstable();
        occupied.dedup();
        let available = |candidate| {
            self.eligible(sim, house, manager, ability, candidate)
                && occupied.binary_search(&candidate).is_err()
                && sim.queued_cast_available(candidate, ability)
        };
        if available(preferred) {
            return Some(preferred);
        }
        self.candidates(house, ability)
            .find(|&candidate| available(candidate))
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
                    .choose(
                        self,
                        house,
                        manager,
                        self.operation_store.record(*order).ability,
                        order.queue(&self.operation_store).factory,
                    )
                    .filter(|&factory| {
                        let queue = order.queue(&self.operation_store);
                        !queue.casting || factory == queue.factory
                    })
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
        self.wake_house_factory_queues(template, house, None);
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
        self.wake_house_factory_queues(template, house, None);
    }

    pub(super) fn wake_house_factory_queues(
        &mut self,
        template: TemplateId,
        house: HouseId,
        changed_factory: Option<SlotHandle>,
    ) {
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
            if !lane.orders.iter().any(|order| {
                changed_factory
                    .is_none_or(|factory| factory == order.queue(&self.operation_store).factory)
                    && self.rules.templates()[template.0 as usize]
                        .abilities
                        .contains(&self.operation_store.record(*order).ability)
            }) {
                self.production.lanes[index] = Some(lane);
                continue;
            }
            self.unschedule_production_lane(&lane);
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

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;

    #[test]
    fn ability_index_ignores_unrelated_factories_and_removes_empty_groups() {
        let compiled = compile_ini(
            "house-members.ini",
            "[Entity:FactoryA]\nAbilities=A\n[Entity:FactoryB]\nAbilities=B\n\
             [QueueManager:Q]\nScope=House\nMode=SingleThread\nExitOffsets=Offset(1,0)\n\
             [Entity:Child]\n[Ability:A]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=1\nProduceEntity=Child\n\
             [Ability:B]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=1\nProduceEntity=Child\n",
        ).unwrap();
        let a_template = compiled.symbols.template("FactoryA").unwrap();
        let b_template = compiled.symbols.template("FactoryB").unwrap();
        let a = compiled.symbols.ability("A").unwrap();
        let b = compiled.symbols.ability("B").unwrap();
        let mut index = HouseFactories::default();
        for slot in 0..19_999 {
            index.mount(
                &compiled.rules,
                SlotHandle {
                    slot,
                    generation: 1,
                },
                b_template,
                HouseId(0),
            );
        }
        let only_a = SlotHandle {
            slot: 19_999,
            generation: 1,
        };
        index.mount(&compiled.rules, only_a, a_template, HouseId(0));
        assert_eq!(
            index.candidates(HouseId(0), a).collect::<Vec<_>>(),
            vec![only_a]
        );
        assert_eq!(index.candidates(HouseId(0), b).count(), 19_999);
        index.unmount(&compiled.rules, only_a);
        assert!(
            index
                .groups
                .binary_search_by_key(&(HouseId(0), a), |entry| entry.0)
                .is_err()
        );
        for _ in 0..256 {
            assert_eq!(index.candidates(HouseId(0), a).next(), None);
        }
        let reused = SlotHandle {
            slot: only_a.slot,
            generation: 2,
        };
        index.mount(&compiled.rules, reused, b_template, HouseId(0));
        index.unmount(&compiled.rules, only_a);
        assert_eq!(index.candidates(HouseId(0), b).count(), 20_000);
        let other_a = SlotHandle {
            slot: 18_000,
            generation: 1,
        };
        index.mount(&compiled.rules, other_a, a_template, HouseId(1));
        assert!(index.candidates(HouseId(0), a).next().is_none());
        assert_eq!(index.candidates(HouseId(1), a).next(), Some(other_a));
    }
}
