// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse status components and due-frame scheduling.
use super::*;
use engine_schema::{ModifierKind, StatusId};
use std::num::NonZeroUsize;
use storage::DenseSparseSet;
use timers::{TimerKind, TimerTarget};

mod observation;
mod queue;

#[derive(Clone, Copy)]
struct Entry {
    id: StatusId,
    active: bool,
    pending: bool,
    ready_index: Option<NonZeroUsize>,
}

#[derive(Default)]
pub(super) struct Statuses {
    entries: DenseSparseSet<Vec<Entry>>,
    // Derived index of active statuses with damage hooks, ordered by status ID.
    responses: DenseSparseSet<Vec<StatusId>>,
    // Derived only from active statuses that actually override a locomotor.
    locomotor_overrides: DenseSparseSet<Vec<StatusId>>,
    locomotor_effective: DenseSparseSet<Result<engine_schema::LocomotorId, ()>>,
    locomotor_before: DenseSparseSet<Result<Option<engine_schema::LocomotorId>, ()>>,
    locomotor_dirty: Vec<SlotHandle>,
    validation: queue::Queue,
    ready: Vec<(SlotHandle, StatusId)>,
    scratch: conditions::Scratch,
    changes: Vec<(SlotHandle, StatusId, bool, bool, bool)>,
    timers: queue::Queue,
    expirations: queue::Queue,
    expired_events: Vec<Event>,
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
    ) -> bool {
        if self.entries.get(entity.slot).is_none() {
            if !present {
                return false;
            }
            self.entries.insert(entity.slot, Vec::new());
        }
        let entries = self.entries.get_mut(entity.slot).expect("status component");
        let def = &rules.statuses[id.0 as usize];
        let has_validator = def.disable_validator.is_some() || def.remove_validator.is_some();
        let (removed_ready, changed) =
            match (entries.binary_search_by_key(&id, |entry| entry.id), present) {
                (Err(i), true) => {
                    let ready_index = if has_validator {
                        self.validation.set(
                            TimerTarget::Entity(entity),
                            TimerKind::Signal(EventId(id.0)),
                            frame,
                        );
                        None
                    } else {
                        self.ready.push((entity, id));
                        NonZeroUsize::new(self.ready.len())
                    };
                    entries.insert(
                        i,
                        Entry {
                            id,
                            active: false,
                            pending: true,
                            ready_index,
                        },
                    );
                    (None, true)
                }
                (Ok(i), false) => {
                    let entry = entries.remove(i);
                    set_response(&mut self.responses, entity.slot, id, false);
                    if def.period.is_some() {
                        self.timers.cancel(
                            TimerTarget::Entity(entity),
                            TimerKind::Signal(EventId(id.0)),
                        );
                    }
                    if has_validator {
                        self.validation.cancel(
                            TimerTarget::Entity(entity),
                            TimerKind::Signal(EventId(id.0)),
                        );
                    }
                    (entry.ready_index, true)
                }
                _ => (None, false),
            };
        if entries.is_empty() {
            self.entries.remove(entity.slot);
        }
        if changed && !present && def.override_locomotor.is_some() {
            self.update_locomotor(rules, entity.slot, id, false);
        }
        if let Some(index) = removed_ready {
            self.remove_ready(index);
        }
        if let Some(duration) = def.duration {
            let target = TimerTarget::Entity(entity);
            let key = TimerKind::Signal(EventId(id.0));
            if present && let Some(due) = frame.checked_add(duration) {
                self.expirations.set(target, key, due);
            } else {
                self.expirations.cancel(target, key);
            }
        }
        changed
    }

    fn remove_ready(&mut self, index: NonZeroUsize) {
        let offset = index.get() - 1;
        self.ready.swap_remove(offset);
        if let Some(&(entity, id)) = self.ready.get(offset) {
            let entries = self
                .entries
                .get_mut(entity.slot)
                .expect("ready status entity");
            let i = entries
                .binary_search_by_key(&id, |entry| entry.id)
                .expect("ready status");
            entries[i].ready_index = Some(index);
        }
    }

    pub(super) fn clear_entity(&mut self, entity: SlotHandle) {
        while let Some(entry) = self.entries.get_mut(entity.slot).and_then(Vec::pop) {
            if let Some(index) = entry.ready_index {
                self.remove_ready(index);
            }
        }
        self.entries.remove(entity.slot);
        self.validation.remove_entity(entity);
        self.responses.remove(entity.slot);
        self.locomotor_overrides.remove(entity.slot);
        self.locomotor_effective.remove(entity.slot);
        self.locomotor_before.remove(entity.slot);
        self.timers.remove_entity(entity);
        self.expirations.remove_entity(entity);
    }

    pub(super) fn count(&self, entity: SlotHandle) -> usize {
        self.entries.get(entity.slot).map_or(0, Vec::len)
    }

    pub(super) fn active(&self, entity: SlotHandle) -> impl Iterator<Item = StatusId> + '_ {
        self.entries_for(entity)
            .filter_map(|entry| entry.active.then_some(entry.id))
    }

    pub(super) fn locomotor(
        &self,
        entity: SlotHandle,
    ) -> Result<Option<engine_schema::LocomotorId>, ()> {
        self.locomotor_effective
            .get(entity.slot)
            .copied()
            .map_or(Ok(None), |result| result.map(Some))
    }

    fn mark_locomotor_dirty(
        &mut self,
        entity: SlotHandle,
        before: Result<Option<engine_schema::LocomotorId>, ()>,
    ) {
        if self.locomotor_before.get(entity.slot).is_none() {
            self.locomotor_before.insert(entity.slot, before);
            self.locomotor_dirty.push(entity);
        }
    }

    fn update_locomotor(&mut self, rules: &Rules, slot: u32, id: StatusId, active: bool) {
        set_response(&mut self.locomotor_overrides, slot, id, active);
        let Some(ids) = self.locomotor_overrides.get(slot) else {
            self.locomotor_effective.remove(slot);
            return;
        };
        let mut selected = None;
        let mut conflict = false;
        for &id in ids {
            let status = &rules.statuses[id.0 as usize];
            let profile = status.override_locomotor.expect("override index");
            match selected {
                None => selected = Some((status.override_priority, profile)),
                Some((priority, _)) if status.override_priority > priority => {
                    selected = Some((status.override_priority, profile));
                    conflict = false;
                }
                Some((priority, previous))
                    if status.override_priority == priority && previous != profile =>
                {
                    conflict = true
                }
                _ => {}
            }
        }
        if let Some((_, profile)) = selected {
            self.locomotor_effective
                .insert(slot, if conflict { Err(()) } else { Ok(profile) });
        } else {
            self.locomotor_effective.remove(slot);
        }
    }

    pub(super) fn ids(&self, entity: SlotHandle) -> impl Iterator<Item = StatusId> + '_ {
        self.entries_for(entity).map(|entry| entry.id)
    }

    fn entries_for(&self, entity: SlotHandle) -> impl Iterator<Item = &Entry> {
        self.entries.get(entity.slot).into_iter().flatten()
    }

    pub(super) fn contains(&self, entity: SlotHandle, status: StatusId) -> bool {
        self.entries.get(entity.slot).is_some_and(|entries| {
            entries
                .binary_search_by_key(&status, |entry| entry.id)
                .is_ok()
        })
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
        self.expirations.hash(h);
        // Ready records are derived from pending entries without validators.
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
    pub(super) fn remove_expired_statuses<const TRACE: bool>(&mut self) {
        while let Some((_, TimerTarget::Entity(entity), TimerKind::Signal(EventId(raw)))) =
            self.entities.statuses.expirations.pop_due(self.frame)
        {
            let id = StatusId(raw);
            let Some(template) = self.template_slot(entity) else {
                continue;
            };
            let updates_speed = self.status_updates_operation_speed(id)
                && self
                    .entities
                    .statuses
                    .active(entity)
                    .any(|active| active == id);
            self.set_status_presence(entity, id, false);
            if updates_speed {
                self.operation_speed_changed(entity);
            }
            if TRACE {
                self.trace_entity(
                    self.registry.id(entity),
                    RuleTraceEvent::Status {
                        status: id,
                        change: TraceStatusChange::Expired,
                        validator: None,
                        pulse: None,
                    },
                );
            }
            let bucket = Bucket::StatusExpired(id);
            if self.event_rules.listens(bucket, template) {
                self.entities.statuses.expired_events.push(Event {
                    bucket: Some(bucket),
                    subject: SlotTarget::Entity(entity),
                    source: None,
                    caster_house: self.owner_slot(entity),
                    target: None,
                    target_cell: None,
                    depth: 0,
                    sequence_parent: None,
                });
            }
        }
    }

    pub(super) fn drain_status_expirations<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut expired = std::mem::take(&mut self.entities.statuses.expired_events);
        for event in expired.drain(..) {
            if !*fused
                && let SlotTarget::Entity(entity) = event.subject
                && self.is_alive_slot(entity)
            {
                self.drain::<TRACE>(event, &[], frame_derived, fused);
            }
        }
        self.entities.statuses.expired_events = expired;
    }

    pub(super) fn status_updates_operation_speed(&self, id: StatusId) -> bool {
        self.rules.statuses[id.0 as usize]
            .modifiers
            .iter()
            .any(|&(kind, _)| modifiers::is_operation_speed(kind))
    }

    /// Number of statuses currently mounted on a live entity.
    pub fn status_count(&self, entity: EntityId) -> Option<usize> {
        self.registry
            .get(entity)
            .map(|handle| self.entities.statuses.count(handle))
    }

    pub(super) fn mount_template_statuses(&mut self, entity: SlotHandle, template: TemplateId) {
        let mut changed = false;
        for &id in &self.rules.templates()[template.0 as usize].statuses {
            changed |= self
                .entities
                .statuses
                .set(&self.rules, entity, id, true, self.frame);
        }
        if changed {
            self.invalidate_effective_modifiers(entity);
        }
    }

    pub(super) fn set_status_presence(&mut self, entity: SlotHandle, id: StatusId, present: bool) {
        let before = self.rules.statuses[id.0 as usize]
            .override_locomotor
            .is_some()
            .then(|| self.entities.statuses.locomotor(entity));
        if self
            .entities
            .statuses
            .set(&self.rules, entity, id, present, self.frame)
        {
            self.invalidate_effective_modifiers(entity);
            if let Some(before) = before {
                self.entities.statuses.mark_locomotor_dirty(entity, before);
            }
        }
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

    pub(super) fn begin_status_frame<const TRACE: bool>(&mut self) {
        self.entities.statuses.work_remaining = MAX_FRAME_STATUS_WORK;
        self.entities.statuses.exhausted = false;
        self.flush_pending_statuses::<TRACE>();
    }

    /// Evaluate due records against one snapshot, then commit all transitions.
    /// An incomplete candidate retains its original due frame and prior result.
    pub(super) fn flush_pending_statuses<const TRACE: bool>(&mut self) {
        let mut scratch = std::mem::take(&mut self.entities.statuses.scratch);
        let mut changes = std::mem::take(&mut self.entities.statuses.changes);
        let mut remaining = self.entities.statuses.work_remaining;
        let next_validation = self.frame.checked_add(1);
        let mut ready = std::mem::take(&mut self.entities.statuses.ready);
        ready.sort_unstable();
        for &(entity, id) in &ready {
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
        ready.clear();
        self.entities.statuses.ready = ready;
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
                target_cell: None,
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
            if let Some(next) = next_validation.filter(|_| keep) {
                // Reschedule in place. Removing the last entry would release
                // this entity's timer storage before allocating it again.
                self.entities.statuses.validation.set(target, kind, next);
            } else {
                self.entities.statuses.validation.pop_due(self.frame);
            }
            changes.push((entity, id, keep, active, entry.active));
        }
        self.entities.statuses.work_remaining = remaining;
        self.entities.statuses.scratch = scratch;
        for (entity, id, keep, active, was_active) in changes.drain(..) {
            let updates_speed = active != was_active && self.status_updates_operation_speed(id);
            if !keep {
                if TRACE {
                    self.trace_entity(
                        self.registry.id(entity),
                        RuleTraceEvent::Status {
                            status: id,
                            change: TraceStatusChange::Removed,
                            validator: self.rules.statuses[id.0 as usize].remove_validator,
                            pulse: None,
                        },
                    );
                }
                self.set_status_presence(entity, id, false);
                if updates_speed {
                    self.operation_speed_changed(entity);
                }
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
            let pending = TRACE && entry.pending;
            entry.pending = false;
            entry.ready_index = None;
            entry.active = active;
            let def = &self.rules.statuses[id.0 as usize];
            if TRACE && (active != was_active || pending) {
                self.trace_entity(
                    self.registry.id(entity),
                    RuleTraceEvent::Status {
                        status: id,
                        change: if active {
                            TraceStatusChange::Activated
                        } else {
                            TraceStatusChange::Disabled
                        },
                        validator: def.disable_validator,
                        pulse: None,
                    },
                );
            }
            if def.damage_response.is_some() && active != was_active {
                set_response(
                    &mut self.entities.statuses.responses,
                    entity.slot,
                    id,
                    active,
                );
            }
            if def.override_locomotor.is_some() && active != was_active {
                let before = self.entities.statuses.locomotor(entity);
                self.entities.statuses.mark_locomotor_dirty(entity, before);
                self.entities
                    .statuses
                    .update_locomotor(&self.rules, entity.slot, id, active);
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
            if active != was_active {
                self.invalidate_effective_modifiers(entity);
            }
            if updates_speed {
                self.operation_speed_changed(entity);
            }
        }
        self.entities.statuses.changes = changes;
        let dirty = std::mem::take(&mut self.entities.statuses.locomotor_dirty);
        for entity in dirty {
            if !self.is_alive_slot(entity) {
                continue;
            }
            let Some(before) = self.entities.statuses.locomotor_before.remove(entity.slot) else {
                continue;
            };
            if self.ground_locomotor_for_override(entity, before)
                != self
                    .ground_locomotor_for_override(entity, self.entities.statuses.locomotor(entity))
            {
                self.ground_locomotor_changed(entity);
            }
        }
    }
    pub(super) fn drain_due_statuses<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut due = std::mem::take(&mut self.entities.statuses.due);
        self.entities.statuses.timers.take_due(self.frame, &mut due);
        let mut pulses = std::mem::take(&mut self.entities.statuses.pulses);
        for occurrence in &due {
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
        if TRACE {
            // The due buffer retains the status IDs after pulse coalescing.
            due.sort_unstable_by_key(|occurrence| (occurrence.target, occurrence.kind));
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
            if TRACE {
                let first = due.partition_point(|occurrence| occurrence.target < target);
                for occurrence in due[first..]
                    .iter()
                    .take_while(|entry| entry.target == target)
                {
                    if let TimerKind::Signal(EventId(raw)) = occurrence.kind
                        && let Some(event) = self.rules.statuses[raw as usize].pulse
                    {
                        self.trace_entity(
                            self.registry.id(entity),
                            RuleTraceEvent::Status {
                                status: StatusId(raw),
                                change: TraceStatusChange::Pulse,
                                validator: None,
                                pulse: Some(event),
                            },
                        );
                    }
                }
            }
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
            self.drain::<TRACE>(
                Event {
                    bucket: Some(Bucket::StatusPulse),
                    subject: SlotTarget::Entity(entity),
                    source: None,
                    caster_house: self.owner_slot(entity),
                    target: None,
                    target_cell: None,
                    depth: 0,
                    sequence_parent: None,
                },
                &selected,
                frame_derived,
                fused,
            );
            selected.clear();
        }
        due.clear();
        pulses.clear();
        self.entities.statuses.due = due;
        self.entities.statuses.pulses = pulses;
        self.entities.statuses.signals = signals;
        self.entities.statuses.selected = selected;
    }
}

#[cfg(test)]
mod tests;
