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
    service_sites: storage::BitSet,
    groups: Vec<((HouseId, AbilityId), storage::BitSet, usize)>,
}

impl HouseFactories {
    pub(super) fn mount(
        &mut self,
        rules: &Rules,
        factory: SlotHandle,
        template: TemplateId,
        house: HouseId,
    ) {
        self.unmount(rules, factory);
        let mut service = false;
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
                    .is_some_and(|m| {
                        service |= m.service.is_some();
                        m.scope == Scope::House
                    })
            })
            .collect();
        abilities.sort_unstable();
        abilities.dedup();
        if abilities.is_empty() && !service {
            return;
        }
        let slot = factory.slot as usize;
        if self.members.len() <= slot {
            self.members.resize(slot + 1, None);
        }
        self.service_sites.set(slot, service);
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
        self.service_sites.set(slot, false);
        self.members[slot] = None;
    }

    pub(super) fn candidates(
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
            && sim.factory_executor_eligible(handle, ability)
            && (!sim.rules.abilities[ability.0 as usize].uses_exits()
                || sim.rules.queue_managers[manager.0 as usize]
                    .service
                    .is_none()
                || sim.service_vacancies(handle, manager).next().is_some())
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
                queue
                    .casting()
                    .then_some(operation.executor(&sim.operation_store))
            })
            .collect();
        occupied.sort_unstable();
        occupied.dedup();
        // Concurrency belongs to the lane. Prefer independent executors,
        // then reuse an eligible one without scanning the house a second time.
        let mut shared = None;
        for candidate in std::iter::once(preferred)
            .chain(self.candidates(house, ability).filter(|&x| x != preferred))
        {
            if !self.eligible(sim, house, manager, ability, candidate)
                || (sim.rules.abilities[ability.0 as usize]
                    .exit_track()
                    .is_some()
                    && sim.production.tracks.busy(candidate))
                || sim.validate_queued_executor(candidate, ability).is_err()
            {
                continue;
            }
            if occupied.binary_search(&candidate).is_err() {
                return Some(candidate);
            }
            shared.get_or_insert(candidate);
        }
        shared
    }
}

impl Sim {
    /// Assign concurrency slots in queue order, skipping orders whose required
    /// ability has no eligible factory. The order retains its own preference.
    pub(super) fn lane_assignments(&self, lane: &Lane) -> Vec<(usize, SlotHandle)> {
        let manager = match lane.key {
            QueueKey::Entity(_, id) | QueueKey::House(_, id) => id,
        };
        let concurrency = usize::from(self.rules.queue_managers[manager.0 as usize].concurrency);
        let QueueKey::House(house, _) = lane.key else {
            if !self.is_spatial(lane.factory) {
                return Vec::new();
            }
            return (0..lane.orders.len().min(concurrency))
                .map(|i| (i, lane.factory))
                .collect();
        };
        lane.orders
            .iter()
            .enumerate()
            .filter_map(|(index, order)| {
                let record = self.operation_store.record(*order);
                if let Some(weapon) = record.trigger.weapon() {
                    return (self.is_alive_slot(weapon.shooter)
                        && self.owner_slot(weapon.shooter) == Some(record.initiator_house)
                        && self.is_spatial(weapon.shooter))
                    .then_some((index, weapon.shooter));
                }
                self.production
                    .house_factories
                    .choose(
                        self,
                        house,
                        manager,
                        record.ability,
                        order.executor(&self.operation_store),
                    )
                    .filter(|&factory| {
                        let queue = order.queue(&self.operation_store);
                        !queue.casting() || factory == order.executor(&self.operation_store)
                    })
                    .map(|factory| (index, factory))
            })
            .take(concurrency)
            .collect()
    }

    pub(crate) fn service_hosts(&self) -> impl Iterator<Item = SlotHandle> + '_ {
        let sites = &self.production.house_factories;
        sites
            .service_sites
            .iter_from(0)
            .filter_map(|slot| sites.members[slot])
            .map(|member| member.handle)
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
        let entity = &self.rules.templates()[template.0 as usize];
        let abilities: Vec<_> = entity.abilities.to_vec();
        let mut managers: Vec<_> = abilities
            .iter()
            .filter_map(|id| self.rules.abilities.get(id.0 as usize)?.queue_manager)
            .filter(|id| self.rules.queue_managers[id.0 as usize].scope == Scope::House)
            .collect();
        managers.sort_unstable();
        managers.dedup();
        for manager in managers {
            let Some(handle) = self
                .production
                .registry
                .lookup(QueueKey::House(house, manager))
            else {
                continue;
            };
            let index = handle.slot as usize;
            let Some(lane) = self.production.lanes.get_mut(index).and_then(Option::take) else {
                continue;
            };
            if !lane.orders.iter().any(|order| {
                changed_factory
                    .is_none_or(|factory| factory == order.executor(&self.operation_store))
                    && abilities.contains(&self.operation_store.record(*order).ability)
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
             [QueueManager:Q]\nScope=House\nExitOffsets=Offset(1,0)\n\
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
