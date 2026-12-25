// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Directed, bounded cooperation. A receiver owns its ordered edges; the
//! reverse index exists only to enforce exclusive use and prune broken chains.
use super::*;
use engine_schema::Assistance;
#[derive(Clone, Copy, Debug)]
struct Edge {
    source: SlotHandle,
    to: SlotHandle,
    // Only controls observed pulses. Never consulted by gameplay.
    next_pulse: u64,
}

#[derive(Default, Clone, Debug)]
pub(crate) struct Network {
    active: DenseSparseSet<Vec<Edge>>,
    assigned: DenseSparseSet<SlotHandle>,
    // Sorted per phase: independent of dense removal order.
    slots: Vec<u32>,
    spare: Vec<Edge>,
    cursor: Option<u32>,
    work: usize,
}

impl Network {
    pub(crate) fn begin(&mut self) {
        self.work = PER_FRAME;
    }
    pub(crate) fn listen(&mut self, slot: u32) {
        if self.active.get(slot).is_none() {
            self.active.insert(slot, Vec::new());
        }
    }
    fn unlink(&mut self, root: u32) -> Vec<Edge> {
        let Some(team) = self.active.get_mut(root) else {
            return Vec::new();
        };
        for edge in team.iter() {
            self.assigned.remove(edge.source.slot);
        }
        std::mem::take(team)
    }
    fn close(&mut self, slot: u32) {
        self.unlink(slot);
        self.active.remove(slot);
        if self.active.slots.is_empty() {
            self.cursor = None;
        }
    }
    // Parent edges precede descendants. Breaking one link invalidates its
    // subtree without visiting any other receivers.
    pub(crate) fn disconnect(&mut self, entity: SlotHandle) {
        self.unlink(entity.slot);
        let Some(root) = self.assigned.get(entity.slot).copied() else {
            return;
        };
        if let Some(team) = self.active.get_mut(root.slot) {
            team.retain(|edge| {
                if edge.source == entity
                    || (edge.to != root && self.assigned.get(edge.to.slot) != Some(&root))
                {
                    self.assigned.remove(edge.source.slot);
                    false
                } else {
                    true
                }
            });
        }
    }
    pub(crate) fn retire(&mut self, entity: SlotHandle) {
        self.disconnect(entity);
        self.close(entity.slot);
    }
    pub(crate) fn hash(&self, h: &mut Fnv) {
        if self.active.slots.is_empty() {
            return;
        }
        h.u32(self.cursor.unwrap_or(u32::MAX));
    }
    pub(crate) fn hash_receiver(&self, slot: u32, h: &mut Fnv) {
        if let Some(edges) = self.active.get(slot) {
            h.u32(edges.len() as u32);
            for e in edges {
                for actor in [e.source, e.to] {
                    h.u32(actor.slot);
                    h.u32(actor.generation);
                }
            }
        }
    }
}

impl Sim {
    fn cooperation(&self, entity: SlotHandle) -> Option<Assistance> {
        let template = self.template_slot(entity)?;
        self.rules.templates()[template.0 as usize].assistance
    }

    pub(crate) fn contribution_count(&self, entity: SlotHandle) -> u32 {
        if !self.is_alive_slot(entity) {
            return 0;
        }
        self.entities
            .network
            .active
            .get(entity.slot)
            .map_or(0, |edges| edges.len() as u32)
    }

    pub fn contributors(&self, entity: EntityId) -> Option<u32> {
        Some(self.contribution_count(self.registry.get(entity)?))
    }
    pub(crate) fn contributing(&self, actor: SlotHandle) -> bool {
        self.entities.network.assigned.get(actor.slot).is_some()
    }

    pub(crate) fn lending_to(&self, source: SlotHandle, ability: AbilityId) -> Option<SlotHandle> {
        let root = *self.entities.network.assigned.get(source.slot)?;
        // Lending reserves the shared firing channel across loadout changes.
        let reserved = self.cooperation(root)?.source_ability;
        let key = |id: AbilityId| {
            self.rules
                .abilities
                .get(id.0 as usize)
                .map(|a| a.cooldown.key(id))
        };
        (key(reserved)? == key(ability)?).then_some(root)
    }
    pub(crate) fn charge_owner(
        &self,
        source: SlotHandle,
        ability: AbilityId,
    ) -> Option<(SlotHandle, AbilityId)> {
        let root = self.lending_to(source, ability)?;
        Some((root, self.cooperation(root)?.while_charging?))
    }
    pub(crate) fn recruit_on_charge(&mut self, receiver: SlotHandle, ability: AbilityId) {
        let Some(config) = self.cooperation(receiver) else {
            return;
        };
        if config.while_charging == Some(ability) {
            self.entities.network.listen(receiver.slot);
            self.recruit(receiver, config);
        }
    }
    pub(crate) fn release_on_charge(&mut self, receiver: SlotHandle, ability: AbilityId) {
        if self
            .cooperation(receiver)
            .is_some_and(|a| a.while_charging == Some(ability))
        {
            self.entities.network.close(receiver.slot);
        }
    }

    pub(crate) fn refresh_contributors(&mut self) {
        let n = &mut self.entities.network;
        if n.active.slots.is_empty() {
            return;
        }
        let mut slots = std::mem::take(&mut n.slots);
        slots.clear();
        slots.extend_from_slice(&n.active.slots);
        slots.sort_unstable();
        if let Some(cursor) = n.cursor.take() {
            let start = slots.partition_point(|s| *s < cursor);
            slots.rotate_left(start);
        }
        for &slot in &slots {
            let root = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if self.entities.network.work == 0 {
                self.defer_team(root);
                continue;
            }
            if let Some(policy) = self.cooperation(root) {
                self.recruit(root, policy);
            }
        }
        self.entities.network.slots = slots;
    }

    fn defer_team(&mut self, root: SlotHandle) {
        let n = &mut self.entities.network;
        n.unlink(root.slot);
        // Resume at the *first* unfinished search, even if the last few
        // work units ran out partway through its candidate list.
        if n.cursor.is_none() {
            n.cursor = Some(root.slot);
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: self.registry.id(root),
                kind: WeaponDiagnosticKind::FrameBudget,
            });
        }
    }

    fn recruit(&mut self, root: SlotHandle, policy: Assistance) {
        if self.topology_blueprint_pending(root) || self.spatial_pose_slot(root).is_none() {
            self.entities.network.unlink(root.slot);
            return;
        }
        let n = &mut self.entities.network;
        let mut old = n.unlink(root.slot);
        *n.active.get_mut(root.slot).unwrap() = std::mem::take(&mut n.spare);
        let allowance = self.entities.network.work.min(PER_SHOOTER);
        let mut remaining = allowance;
        let result = self.build_team(root, policy, &old, &mut remaining);
        old.clear();
        self.entities.network.spare = old;
        self.entities.network.work -= allowance - remaining;
        if result.is_err() {
            if self.entities.network.work == 0 {
                self.defer_team(root);
            } else {
                self.entities.network.unlink(root.slot);
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(root),
                    kind: WeaponDiagnosticKind::ShooterBudget,
                });
            }
            return;
        }
        if let Some(period) = policy.interval {
            let n = self.contribution_count(root);
            for i in 0..n as usize {
                let e = &mut self.entities.network.active.get_mut(root.slot).unwrap()[i];
                if e.next_pulse <= self.frame {
                    e.next_pulse = self.frame.saturating_add(u64::from(period));
                    let edge = *e;
                    self.contribution_cue(edge, policy.source_ability);
                }
            }
        }
    }

    fn build_team(
        &mut self,
        root: SlotHandle,
        policy: Assistance,
        old: &[Edge],
        work: &mut usize,
    ) -> Result<(), ()> {
        let owner = self.owner_slot(root).ok_or(())?;
        let mut area = self.rules.search_areas[policy.area.0 as usize];
        // Each level is a prefix of the ordered edge array. The global
        // MaxTargets shrinks with every admission, including forwarded ones.
        let mut level = 0..1;
        for _ in 0..policy.depth {
            let first = level.end;
            for parent in level {
                spend(work)?;
                let to = if parent == 0 {
                    root
                } else {
                    self.entities.network.active.get(root.slot).unwrap()[parent - 1].source
                };
                let Some(pose) = self.spatial_pose_slot(to) else {
                    continue;
                };
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::Entity(root),
                    source: Some(root),
                    caster_house: Some(owner),
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                };
                let choices =
                    self.search_area_matches_at(to, pose, event, area, work, |actor, budget| {
                        if actor == root || self.owner_slot(actor) != Some(owner) {
                            return Ok(false);
                        }
                        self.source_available(actor, to, policy.source_ability, event, budget)
                    })?;
                for candidate in choices {
                    let source = candidate.entity;
                    let next_pulse = old
                        .iter()
                        .find(|e| e.source == source && e.to == to)
                        .map_or(self.frame, |e| e.next_pulse);
                    let n = &mut self.entities.network;
                    n.assigned.insert(source.slot, root);
                    n.active.get_mut(root.slot).unwrap().push(Edge {
                        source,
                        to,
                        next_pulse,
                    });
                    area.max_targets -= 1;
                    if area.max_targets == 0 {
                        return Ok(());
                    }
                }
            }
            level = first..1 + self.contribution_count(root) as usize;
            if level.is_empty() {
                break;
            }
        }
        Ok(())
    }

    fn source_available(
        &self,
        actor: SlotHandle,
        receiver: SlotHandle,
        ability: AbilityId,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.contributing(actor)
            || self.entities.network.active.get(actor.slot).is_some()
            || !self.idle_at_post(actor)
            || self.ability_cooldown_due(actor, ability).is_some()
        {
            return Ok(false);
        }
        let Some(template) = self.template_slot(actor) else {
            return Ok(false);
        };
        for &mounted in &self.rules.templates()[template.0 as usize].abilities {
            spend(budget)?;
            if mounted == ability {
                // A contribution reserves an action. Check its gate in the
                // lender's context without casting the action at a friendly unit.
                let link = Event {
                    subject: SlotTarget::Entity(actor),
                    source: Some(actor),
                    target: Some(receiver),
                    ..event
                };
                let key = self.rules.abilities[ability.0 as usize]
                    .cooldown
                    .key(ability);
                for op in self.weapon_operations(actor) {
                    spend(budget)?;
                    let current = self.operation_store.record(op).ability;
                    if self.rules.abilities[current.0 as usize]
                        .cooldown
                        .key(current)
                        == key
                    {
                        return Ok(false);
                    }
                }
                return Ok(!self.ability_in_flight_bounded(actor, ability, budget)?
                    && self.combined_modifier_bounded(
                        actor,
                        ModifierKind::AttackSpeed,
                        budget,
                    )? > 0
                    && self.weapon_start_allowed(ability, link, budget)?);
            }
        }
        Ok(false)
    }

    pub(super) fn commit_contributors(&mut self, receiver: SlotHandle, ability: AbilityId) {
        let Some(policy) = self.cooperation(receiver) else {
            return;
        };
        if policy.while_charging != Some(ability) {
            return;
        }
        let team = self.entities.network.unlink(receiver.slot);
        for e in team {
            if policy.cooldown > 0 {
                self.set_ability_cooldown(
                    e.source,
                    policy.source_ability,
                    u64::from(policy.cooldown),
                );
            }
            self.contribution_cue(e, policy.source_ability);
        }
    }
    fn contribution_cue(&mut self, e: Edge, ability: AbilityId) {
        if self.presentation.is_none() {
            return;
        }
        let (
            Some(source),
            Some(source_template),
            Some(source_pose),
            Some(receiver),
            Some(destination),
        ) = (
            self.registry.id(e.source),
            self.template_slot(e.source),
            self.spatial_pose_slot(e.source),
            self.registry.id(e.to),
            self.spatial_pose_slot(e.to),
        )
        else {
            return;
        };
        let Some(facing) = self.facing_slot(e.source) else {
            return;
        };
        self.record_presentation(PresentationEvent::Assisted {
            facing,
            source,
            source_template,
            source_pose,
            ability,
            receiver,
            destination,
        });
    }
}
