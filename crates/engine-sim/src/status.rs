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
    // Derived index of active statuses with damage hooks, ordered by status ID.
    responses: DenseSparseSet<Vec<StatusId>>,
    validation: timers::Timers,
    ready: timers::Timers,
    scratch: conditions::Scratch,
    changes: Vec<(SlotHandle, StatusId, bool, bool, bool)>,
    timers: timers::Timers,
    due: Vec<timers::TimerOccurrence>,
    pulses: Vec<(SlotHandle, EventId)>,
    signals: Vec<EventId>,
    selected: Vec<timers::TimerOccurrence>,
    work_remaining: usize,
    exhausted: bool,
}

impl Statuses {
    pub(super) fn set(
        &mut self,
        rules: &Rules,
        entity: SlotHandle,
        id: StatusId,
        present: bool,
        frame: u64,
    ) {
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
                let def = &rules.statuses[id.0 as usize];
                let queue = if def.disable_validator.is_some() || def.remove_validator.is_some() {
                    &mut self.validation
                } else {
                    &mut self.ready
                };
                queue.set(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(id.0)),
                    frame,
                );
            }
            (Ok(i), false) => {
                entries.remove(i);
                set_response(&mut self.responses, entity.slot, id, false);
                self.timers.cancel(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(id.0)),
                );
                self.validation.cancel(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(id.0)),
                );
                self.ready.cancel(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(id.0)),
                );
            }
            _ => {}
        }
        if entries.is_empty() {
            self.entries.remove(entity.slot);
        }
    }

    pub(super) fn clear_entity(&mut self, entity: SlotHandle) {
        self.entries.remove(entity.slot);
        self.validation.remove_entity(entity);
        self.ready.remove_entity(entity);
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
        self.validation.hash(h);
        self.ready.hash(h);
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
            self.entities
                .statuses
                .set(&self.rules, entity, id, true, self.frame);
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
    /// Number of overdue validation records, including newly mounted statuses.
    pub fn status_validation_pending(&self) -> usize {
        self.entities.statuses.validation.due_count(self.frame)
    }

    /// Whether a validation was deferred for lack of work in this frame.
    pub fn status_validation_diagnostic(&self) -> bool {
        self.entities.statuses.exhausted
    }

    /// Status candidate, condition-node and value-instruction work used this frame.
    pub fn status_validation_work(&self) -> usize {
        if self.frame == 0 {
            0
        } else {
            MAX_FRAME_STATUS_WORK - self.entities.statuses.work_remaining
        }
    }

    pub(super) fn begin_status_frame(&mut self) {
        self.entities.statuses.work_remaining = MAX_FRAME_STATUS_WORK;
        self.entities.statuses.exhausted = false;
        self.flush_pending_statuses();
    }

    /// Evaluate due records against one snapshot, then commit all transitions.
    /// An incomplete candidate retains its original due frame and prior result.
    pub(super) fn flush_pending_statuses(&mut self) {
        let mut scratch = std::mem::take(&mut self.entities.statuses.scratch);
        let mut changes = std::mem::take(&mut self.entities.statuses.changes);
        let mut remaining = self.entities.statuses.work_remaining;
        while let Some((_, target, kind)) = self.entities.statuses.ready.pop_due(self.frame) {
            let (TimerTarget::Entity(entity), TimerKind::Signal(EventId(raw))) = (target, kind)
            else {
                unreachable!("status ready queue contains only entity statuses")
            };
            let id = StatusId(raw);
            if self.is_alive_slot(entity)
                && let Some(entry) =
                    self.entities
                        .statuses
                        .entries
                        .get(entity.slot)
                        .and_then(|entries| {
                            entries
                                .binary_search_by_key(&id, |entry| entry.id)
                                .ok()
                                .map(|i| entries[i])
                        })
            {
                changes.push((entity, id, true, true, entry.active));
            }
        }
        while !self.entities.statuses.exhausted
            && let Some((_, target, kind)) = self.entities.statuses.validation.peek_due(self.frame)
        {
            if remaining == 0 {
                self.entities.statuses.exhausted = true;
                break;
            }
            remaining -= 1;
            let (TimerTarget::Entity(entity), TimerKind::Signal(EventId(raw))) = (target, kind)
            else {
                unreachable!("status validation queue contains only entity statuses")
            };
            let id = StatusId(raw);
            let entry = self
                .entities
                .statuses
                .entries
                .get(entity.slot)
                .and_then(|entries| {
                    entries
                        .binary_search_by_key(&id, |entry| entry.id)
                        .ok()
                        .map(|i| entries[i])
                });
            if !self.is_alive_slot(entity) || entry.is_none() {
                self.entities.statuses.validation.pop_due(self.frame);
                continue;
            }
            let entry = entry.expect("checked status entry");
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
            let result = (|| {
                let keep = match def.remove_validator {
                    Some(id) => {
                        conditions::evaluate_reusing(self, event, id, &mut remaining, &mut scratch)?
                    }
                    None => true,
                };
                let active = keep
                    && match def.disable_validator {
                        Some(id) => conditions::evaluate_reusing(
                            self,
                            event,
                            id,
                            &mut remaining,
                            &mut scratch,
                        )?,
                        None => true,
                    };
                Ok::<_, ()>((keep, active))
            })();
            let Ok((keep, active)) = result else {
                self.entities.statuses.exhausted = true;
                break;
            };
            self.entities.statuses.validation.pop_due(self.frame);
            changes.push((entity, id, keep, active, entry.active));
        }
        self.entities.statuses.work_remaining = remaining;
        self.entities.statuses.scratch = scratch;
        for (entity, id, keep, active, was_active) in changes.drain(..) {
            if !keep {
                self.entities
                    .statuses
                    .set(&self.rules, entity, id, false, self.frame);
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
            let def = &self.rules.statuses[id.0 as usize];
            if def.disable_validator.is_some() || def.remove_validator.is_some() {
                if let Some(next) = self.frame.checked_add(1) {
                    self.entities.statuses.validation.set(
                        TimerTarget::Entity(entity),
                        TimerKind::Signal(EventId(id.0)),
                        next,
                    );
                }
            }
            if def.damage_response.is_some() && active != was_active {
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
                && let Some(period) = def.period
                && let Some(due) = self.frame.checked_add(period)
            {
                self.entities.statuses.timers.set(target, kind, due);
            }
        }
        self.entities.statuses.changes = changes;
    }
    pub(super) fn drain_due_statuses(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        let mut due = std::mem::take(&mut self.entities.statuses.due);
        self.entities.statuses.timers.take_due(self.frame, &mut due);
        let mut pulses = std::mem::take(&mut self.entities.statuses.pulses);
        for occurrence in due.drain(..) {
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
        let mut signals = std::mem::take(&mut self.entities.statuses.signals);
        let mut selected = std::mem::take(&mut self.entities.statuses.selected);
        for group in pulses.chunk_by(|a, b| a.0 == b.0) {
            let entity = group[0].0;
            if *fused || !self.is_alive_slot(entity) {
                continue;
            }
            let target = TimerTarget::Entity(entity);
            signals.extend(group.iter().filter_map(|&(_, id)| {
                match self.rules.rules()[id.0 as usize].event {
                    EventKind::CustomSignal(signal) => Some(signal),
                    _ => None,
                }
            }));
            signals.sort_unstable();
            signals.dedup();
            for signal in signals.drain(..) {
                self.timers.record_dispatch(target, signal);
            }
            selected.extend(group.iter().map(|&(_, id)| timers::TimerOccurrence {
                target,
                kind: TimerKind::Signal(id),
                caster_house: None,
                source: None,
            }));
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
            selected.clear();
        }
        pulses.clear();
        self.entities.statuses.due = due;
        self.entities.statuses.pulses = pulses;
        self.entities.statuses.signals = signals;
        self.entities.statuses.selected = selected;
    }
}
