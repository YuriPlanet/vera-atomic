// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse status components and due-frame scheduling.
mod flush;

use super::*;
use engine_schema::{ModifierKind, StatusId};
use std::num::NonZeroUsize;
use storage::DenseSparseSet;
use timers::{TimerKind, TimerTarget};

mod observation;

/// Temporary commit data. The two existing timer indexes remain authoritative.
pub(crate) struct CarriedStatus {
    id: StatusId,
    expires: Option<u64>,
    next_pulse: Option<u64>,
    caster: Option<HouseId>,
}

#[derive(Clone, Copy)]
struct Entry {
    id: StatusId,
    // Snapshot the grant at application, never resolve a possibly recycled owner.
    caster: Option<HouseId>,
    active: bool,
    pending: bool,
    ready_index: Option<NonZeroUsize>,
}

#[derive(Default)]
pub(crate) struct Statuses {
    entries: DenseSparseSet<Vec<Entry>>,
    // Derived index of active statuses with damage hooks, ordered by status ID.
    responses: DenseSparseSet<Vec<StatusId>>,
    // Derived only from active statuses that actually override a locomotor.
    locomotor_overrides: DenseSparseSet<Vec<StatusId>>,
    locomotor_effective: DenseSparseSet<Result<engine_schema::LocomotorId, ()>>,
    locomotor_before: DenseSparseSet<Result<Option<engine_schema::LocomotorId>, ()>>,
    // Last unambiguous override, present only while the active result conflicts.
    locomotor_conflict_before: DenseSparseSet<Option<engine_schema::LocomotorId>>,
    locomotor_dirty: Vec<SlotHandle>,
    validation: timers::StatusDeadlines,
    ready: Vec<(SlotHandle, StatusId)>,
    scratch: conditions::Scratch,
    changes: Vec<(SlotHandle, StatusId, bool, bool, bool)>,
    timers: timers::StatusDeadlines,
    expirations: timers::StatusDeadlines,
    expired_events: Vec<Event>,
    due: Vec<timers::TimerOccurrence>,
    pulses: Vec<(SlotHandle, EventId)>,
    signals: Vec<EventId>,
    selected: Vec<timers::TimerOccurrence>,
    work_remaining: usize,
    exhausted: bool,
}

impl Statuses {
    pub(crate) fn set(
        &mut self,
        rules: &Rules,
        entity: SlotHandle,
        id: StatusId,
        present: bool,
        frame: u64,
        caster: Option<HouseId>,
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
                            caster: caster.filter(|_| {
                                def.policy.visibility.is_some_and(|v| v.reveal_to_caster)
                            }),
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

    pub(crate) fn clear_entity(&mut self, entity: SlotHandle) {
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
        self.locomotor_conflict_before.remove(entity.slot);
        self.timers.remove_entity(entity);
        self.expirations.remove_entity(entity);
    }

    pub(crate) fn count(&self, entity: SlotHandle) -> usize {
        self.entries.get(entity.slot).map_or(0, Vec::len)
    }

    pub(crate) fn for_transform(&self, rules: &Rules, entity: SlotHandle) -> Vec<CarriedStatus> {
        let target = TimerTarget::Entity(entity);
        self.entries_for(entity)
            .filter(|e| rules.statuses[e.id.0 as usize].policy.follow_transform)
            .map(|entry| {
                let id = entry.id;
                let kind = TimerKind::Signal(EventId(id.0));
                CarriedStatus {
                    id,
                    expires: self.expirations.due(target, kind),
                    next_pulse: self.timers.due(target, kind),
                    caster: entry.caster,
                }
            })
            .collect()
    }

    pub(crate) fn active(&self, entity: SlotHandle) -> impl Iterator<Item = StatusId> + '_ {
        self.entries_for(entity)
            .filter_map(|entry| entry.active.then_some(entry.id))
    }

    pub(crate) fn locomotor(
        &self,
        entity: SlotHandle,
    ) -> Result<Option<engine_schema::LocomotorId>, ()> {
        self.locomotor_effective
            .get(entity.slot)
            .copied()
            .map_or(Ok(None), |result| result.map(Some))
    }

    pub(crate) fn locomotor_reconciliation_pending(&self, entity: SlotHandle) -> bool {
        self.locomotor_before.get(entity.slot).is_some()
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
            let profile = (
                status.override_locomotor.expect("override index"),
                status.landing_facing,
                status.policy.cancel_on_move,
            );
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
                .insert(slot, if conflict { Err(()) } else { Ok(profile.0) });
        } else {
            self.locomotor_effective.remove(slot);
        }
    }

    pub(crate) fn ids(&self, entity: SlotHandle) -> impl Iterator<Item = StatusId> + '_ {
        self.entries_for(entity).map(|entry| entry.id)
    }

    pub(crate) fn ground_override_ids(&self, rules: &Rules, entity: SlotHandle) -> Vec<StatusId> {
        self.locomotor_overrides
            .get(entity.slot)
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|id| {
                        let profile = rules.statuses[id.0 as usize]
                            .override_locomotor
                            .expect("override index");
                        rules.statuses[id.0 as usize].policy.cancel_on_move
                            && rules.locomotors[profile.0 as usize].vector_motion.is_none()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn entries_for(&self, entity: SlotHandle) -> impl Iterator<Item = &Entry> {
        self.entries.get(entity.slot).into_iter().flatten()
    }

    pub(crate) fn contains(&self, entity: SlotHandle, status: StatusId) -> bool {
        self.entries.get(entity.slot).is_some_and(|entries| {
            entries
                .binary_search_by_key(&status, |entry| entry.id)
                .is_ok()
        })
    }

    pub(crate) fn factor_bounded(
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

    pub(crate) fn responses(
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

    pub(crate) fn hash_slot(&self, slot: u32, h: &mut hash::Fnv) {
        let entries = self.entries.get(slot).map_or(&[][..], Vec::as_slice);
        h.u64(entries.len() as u64);
        for entry in entries {
            h.u32(entry.id.0);
            h.u8(u8::from(entry.active));
            h.u8(u8::from(entry.pending) | (u8::from(entry.caster.is_some()) << 1));
            if let Some(house) = entry.caster {
                h.u32(house.0);
            }
        }
    }
    pub(crate) fn hash(&self, h: &mut hash::Fnv) {
        h.u64(self.locomotor_dirty.len() as u64);
        for entity in &self.locomotor_dirty {
            h.u32(entity.slot);
            h.u32(entity.generation);
            match self.locomotor_before.get(entity.slot).copied() {
                None => h.u8(0),
                Some(Err(())) => h.u8(1),
                Some(Ok(None)) => h.u8(2),
                Some(Ok(Some(id))) => {
                    h.u8(3);
                    h.u32(id.0);
                }
            }
        }
        let mut conflict_slots = self.locomotor_conflict_before.slots.clone();
        conflict_slots.sort_unstable();
        h.u64(conflict_slots.len() as u64);
        for slot in conflict_slots {
            h.u32(slot);
            match self.locomotor_conflict_before.get(slot).copied().flatten() {
                None => h.u8(0),
                Some(id) => {
                    h.u8(1);
                    h.u32(id.0);
                }
            }
        }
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
    pub(crate) fn remove_expired_statuses<const TRACE: bool>(&mut self) {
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
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                });
            }
        }
    }

    pub(crate) fn drain_status_expirations<const TRACE: bool>(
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

    pub(crate) fn status_updates_operation_speed(&self, id: StatusId) -> bool {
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

    pub(crate) fn desired_facing(&self, entity: SlotHandle) -> Option<u16> {
        let statuses = &self.entities.statuses;
        let profile = statuses.locomotor(entity).ok()??;
        let def = statuses
            .locomotor_overrides
            .get(entity.slot)?
            .iter()
            .map(|id| &self.rules.statuses[id.0 as usize])
            .filter(|def| def.override_locomotor == Some(profile))
            .max_by_key(|def| def.override_priority)?;
        Some(u16::from(def.landing_facing?) << 13)
    }

    pub(crate) fn mount_template_statuses(&mut self, entity: SlotHandle, template: TemplateId) {
        let mut changed = false;
        for &id in &self.rules.templates()[template.0 as usize].statuses {
            if self.rules.statuses[id.0 as usize].policy.follow_transform
                && self.entities.statuses.contains(entity, id)
            {
                continue;
            }
            changed |= self
                .entities
                .statuses
                .set(&self.rules, entity, id, true, self.frame, None);
        }
        if changed {
            self.invalidate_effective_modifiers(entity);
        }
    }

    pub(crate) fn restore_transformed_statuses(
        &mut self,
        entity: SlotHandle,
        carried: Vec<CarriedStatus>,
    ) {
        let target = TimerTarget::Entity(entity);
        for status in carried {
            // Re-evaluate validators against the new template, even for an existing mount.
            self.set_status_from(entity, status.id, true, status.caster);
            let kind = TimerKind::Signal(EventId(status.id.0));
            if let Some(due) = status.expires {
                self.entities.statuses.expirations.set(target, kind, due);
            }
            if let Some(due) = status.next_pulse {
                self.entities.statuses.timers.set(target, kind, due);
            }
        }
    }

    pub(crate) fn set_status_presence(&mut self, entity: SlotHandle, id: StatusId, present: bool) {
        self.set_status_from(entity, id, present, None);
    }
    pub(crate) fn set_status_from(
        &mut self,
        entity: SlotHandle,
        id: StatusId,
        present: bool,
        caster: Option<HouseId>,
    ) {
        let before = self.rules.statuses[id.0 as usize]
            .override_locomotor
            .is_some()
            .then(|| self.entities.statuses.locomotor(entity));
        if self
            .entities
            .statuses
            .set(&self.rules, entity, id, present, self.frame, caster)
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

    pub(crate) fn begin_status_frame<const TRACE: bool>(&mut self) {
        self.entities.statuses.work_remaining = MAX_FRAME_STATUS_WORK;
        self.entities.statuses.exhausted = false;
        self.flush_pending_statuses::<TRACE>();
    }
}

#[cfg(test)]
mod tests;
