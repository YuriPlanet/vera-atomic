// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse status components and due-frame scheduling.
use super::*;
use engine_schema::{ModifierKind, StatusId};
use storage::DenseSparseSet;
use timers::{TimerKind, TimerTarget};

#[derive(Clone, Copy)]
struct Entry {
    id: StatusId,
    active: bool,
    pending: bool,
}

#[derive(Default)]
pub(super) struct Statuses {
    entries: DenseSparseSet<Vec<Entry>>,
    validators: DenseSparseSet<Vec<StatusId>>,
    // Derived index of active statuses with damage hooks, ordered by status ID.
    responses: DenseSparseSet<Vec<StatusId>>,
    pending: Vec<(SlotHandle, StatusId)>,
    timers: timers::Timers,
}

impl Statuses {
    pub(super) fn set(&mut self, rules: &Rules, entity: SlotHandle, id: StatusId, present: bool) {
        if self.entries.get(entity.slot).is_none() {
            if !present {
                return;
            }
            self.entries.insert(entity.slot, Vec::new());
        }
        let entries = self.entries.get_mut(entity.slot).expect("status component");
        match (entries.binary_search_by_key(&id, |entry| entry.id), present) {
            (Err(i), true) => {
                entries.insert(
                    i,
                    Entry {
                        id,
                        active: false,
                        pending: true,
                    },
                );
                self.pending.push((entity, id));
                let def = &rules.statuses[id.0 as usize];
                if def.disable_validator.is_some() || def.remove_validator.is_some() {
                    if self.validators.get(entity.slot).is_none() {
                        self.validators.insert(entity.slot, Vec::new());
                    }
                    let ids = self
                        .validators
                        .get_mut(entity.slot)
                        .expect("validator component");
                    let i = ids.binary_search(&id).unwrap_err();
                    ids.insert(i, id);
                }
            }
            (Ok(i), false) => {
                entries.remove(i);
                set_response(&mut self.responses, entity.slot, id, false);
                self.timers.cancel(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(id.0)),
                );
                if let Some(ids) = self.validators.get_mut(entity.slot) {
                    if let Ok(i) = ids.binary_search(&id) {
                        ids.remove(i);
                    }
                    if ids.is_empty() {
                        self.validators.remove(entity.slot);
                    }
                }
            }
            _ => {}
        }
        if entries.is_empty() {
            self.entries.remove(entity.slot);
        }
    }

    pub(super) fn clear_entity(&mut self, entity: SlotHandle) {
        self.entries.remove(entity.slot);
        self.validators.remove(entity.slot);
        self.responses.remove(entity.slot);
        self.timers.remove_entity(entity);
    }

    pub(super) fn count(&self, entity: SlotHandle) -> usize {
        self.entries.get(entity.slot).map_or(0, Vec::len)
    }

    pub(super) fn factor_bounded(
        &self,
        rules: &Rules,
        entity: SlotHandle,
        kind: ModifierKind,
        mut factor: i64,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        if let Some(entries) = self.entries.get(entity.slot) {
            for entry in entries {
                // Examining an inactive status or one without modifiers is work too.
                *budget = budget.checked_sub(1).ok_or(())?;
                if !entry.active {
                    continue;
                }
                for &(modifier, value) in &rules.statuses[entry.id.0 as usize].modifiers {
                    *budget = budget.checked_sub(1).ok_or(())?;
                    if modifier == kind {
                        factor = ((i128::from(factor) * i128::from(value)) >> 32)
                            .min(i128::from(i64::MAX)) as i64;
                    }
                }
            }
        }
        Ok(factor)
    }

    pub(super) fn responses(
        &self,
        rules: &Rules,
        entity: SlotHandle,
        phase: damage::Phase,
        budget: &mut usize,
    ) -> Result<Vec<usize>, EventId> {
        let event_kind = match phase {
            damage::Phase::PreArmor => EventKind::PreArmorDamage,
            damage::Phase::PreTake => EventKind::PreTakeDamage,
            damage::Phase::PreFatal => EventKind::PreFatalDamage,
            _ => return Ok(Vec::new()),
        };
        let mut ids = Vec::new();
        if let Some(entries) = self.responses.get(entity.slot) {
            for &status in entries {
                let id = rules.statuses[status.0 as usize]
                    .damage_response
                    .expect("active response index");
                *budget = budget.checked_sub(1).ok_or(id)?;
                if rules.rules()[id.0 as usize].event == event_kind {
                    ids.push(id.0 as usize);
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    pub(super) fn hash_slot(&self, slot: u32, h: &mut hash::Fnv) {
        let entries = self.entries.get(slot).map_or(&[][..], Vec::as_slice);
        h.u64(entries.len() as u64);
        for entry in entries {
            h.u32(entry.id.0);
            h.u8(u8::from(entry.active));
            h.u8(u8::from(entry.pending));
        }
    }
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        self.timers.hash(h);
    }
}

fn set_response(index: &mut DenseSparseSet<Vec<StatusId>>, slot: u32, id: StatusId, active: bool) {
    if active && index.get(slot).is_none() {
        index.insert(slot, Vec::new());
    }
    if let Some(ids) = index.get_mut(slot) {
        match (ids.binary_search(&id), active) {
            (Err(i), true) => ids.insert(i, id),
            (Ok(i), false) => {
                ids.remove(i);
            }
            _ => {}
        }
        if ids.is_empty() {
            index.remove(slot);
        }
    }
}

impl Sim {
    /// Number of statuses currently mounted on a live entity.
    pub fn status_count(&self, entity: EntityId) -> Option<usize> {
        self.registry
            .get(entity)
            .map(|handle| self.entities.statuses.count(handle))
    }

    pub(super) fn mount_template_statuses(&mut self, entity: SlotHandle, template: TemplateId) {
        for &id in &self.rules.templates()[template.0 as usize].statuses {
            self.entities.statuses.set(&self.rules, entity, id, true);
        }
    }
    pub(super) fn combined_modifier_bounded(
        &self,
        entity: SlotHandle,
        kind: ModifierKind,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        let base = self
            .entities
            .modifiers
            .factor_bounded(entity, kind, budget)?;
        self.entities
            .statuses
            .factor_bounded(&self.rules, entity, kind, base, budget)
    }
    pub(super) fn combined_modifier(&self, entity: SlotHandle, kind: ModifierKind) -> i64 {
        let mut budget = usize::MAX;
        self.combined_modifier_bounded(entity, kind, &mut budget)
            .expect("bounded status modifiers")
    }
    pub(super) fn advance_statuses(&mut self) {
        // Build and evaluate the complete validator set before committing transitions.
        let mut candidates = std::mem::take(&mut self.entities.statuses.pending);
        for &slot in &self.entities.statuses.validators.slots {
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            candidates.extend(
                self.entities
                    .statuses
                    .validators
                    .get(slot)
                    .expect("validator component")
                    .iter()
                    .map(|&id| (entity, id)),
            );
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut changes = Vec::new();
        for &(entity, id) in &candidates {
            if !self.is_alive_slot(entity) {
                continue;
            }
            let Some(entry) = self
                .entities
                .statuses
                .entries
                .get(entity.slot)
                .and_then(|entries| {
                    entries
                        .binary_search_by_key(&id, |entry| entry.id)
                        .ok()
                        .map(|i| &entries[i])
                })
            else {
                continue;
            };
            let def = &self.rules.statuses[id.0 as usize];
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(entity),
                source: None,
                caster_house: self.owner_slot(entity),
                target: None,
                depth: 0,
                sequence_parent: None,
            };
            let keep = def
                .remove_validator
                .is_none_or(|id| self.matches(event, Condition::Ref(id)));
            let active = keep
                && def
                    .disable_validator
                    .is_none_or(|id| self.matches(event, Condition::Ref(id)));
            changes.push((entity, id, keep, active, entry.active));
        }
        for (entity, id, keep, active, was_active) in changes {
            if !keep {
                self.entities.statuses.set(&self.rules, entity, id, false);
                continue;
            }
            let entries = self
                .entities
                .statuses
                .entries
                .get_mut(entity.slot)
                .expect("status component");
            let index = entries
                .binary_search_by_key(&id, |entry| entry.id)
                .expect("status entry");
            let entry = &mut entries[index];
            entry.pending = false;
            entry.active = active;
            if self.rules.statuses[id.0 as usize].damage_response.is_some() && active != was_active
            {
                set_response(
                    &mut self.entities.statuses.responses,
                    entity.slot,
                    id,
                    active,
                );
            }
            let target = TimerTarget::Entity(entity);
            let kind = TimerKind::Signal(EventId(id.0));
            if !active {
                self.entities.statuses.timers.cancel(target, kind);
            } else if !was_active
                && let Some(period) = self.rules.statuses[id.0 as usize].period
                && let Some(due) = self.frame.checked_add(period)
            {
                self.entities.statuses.timers.set(target, kind, due);
            }
        }
    }

    pub(super) fn drain_due_statuses(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        let mut due = Vec::new();
        self.entities.statuses.timers.take_due(self.frame, &mut due);
        let mut pulses = Vec::new();
        for occurrence in due {
            let (TimerTarget::Entity(entity), TimerKind::Signal(EventId(raw))) =
                (occurrence.target, occurrence.kind)
            else {
                unreachable!()
            };
            let def = &self.rules.statuses[raw as usize];
            if let Some(event) = def.pulse {
                pulses.push((entity, event));
            }
            if let Some(next) = def.period.and_then(|period| self.frame.checked_add(period)) {
                self.entities
                    .statuses
                    .timers
                    .set(occurrence.target, occurrence.kind, next);
            }
        }
        // Each wearer's due rules share one pre-state and one write commit.
        pulses.sort_unstable();
        pulses.dedup();
        for group in pulses.chunk_by(|a, b| a.0 == b.0) {
            let entity = group[0].0;
            if *fused || !self.is_alive_slot(entity) {
                continue;
            }
            let target = TimerTarget::Entity(entity);
            let mut signals: Vec<_> = group
                .iter()
                .filter_map(|&(_, id)| match self.rules.rules()[id.0 as usize].event {
                    EventKind::CustomSignal(signal) => Some(signal),
                    _ => None,
                })
                .collect();
            signals.sort_unstable();
            signals.dedup();
            for signal in signals {
                self.timers.record_dispatch(target, signal);
            }
            let selected: Vec<_> = group
                .iter()
                .map(|&(_, id)| timers::TimerOccurrence {
                    target,
                    kind: TimerKind::Signal(id),
                    caster_house: None,
                    source: None,
                })
                .collect();
            self.drain(
                Event {
                    bucket: Some(Bucket::StatusPulse),
                    subject: SlotTarget::Entity(entity),
                    source: None,
                    caster_house: self.owner_slot(entity),
                    target: None,
                    depth: 0,
                    sequence_parent: None,
                },
                &selected,
                frame_derived,
                fused,
            );
        }
    }
}
