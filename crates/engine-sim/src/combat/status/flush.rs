// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Evaluate due records against one snapshot, then commit all transitions.
    /// An incomplete candidate retains its original due frame and prior result.
    pub(crate) fn flush_pending_statuses<const TRACE: bool>(&mut self) {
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
                target_surface: None,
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
                && (!def.policy.follow_transform
                    || self.entities.statuses.timers.due(target, kind).is_none())
                && let Some(due) = self.frame.checked_add(period)
            {
                self.entities.statuses.timers.set(target, kind, due);
            }
            if active && !was_active {
                if def.policy.clear_orders_on_activate {
                    self.clear_field_orders(entity);
                } else if def.policy.auto_targets.is_some() {
                    self.clear_force_attack(entity);
                }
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
            let after = self.entities.statuses.locomotor(entity);
            let resolved_before = self.effective_locomotor_for_override(entity, before);
            let resolved_after = self.effective_locomotor_for_override(entity, after);
            let previous = resolved_before.unwrap_or_else(|()| {
                self.entities
                    .statuses
                    .locomotor_conflict_before
                    .get(entity.slot)
                    .copied()
                    .unwrap_or(None)
            });
            if !self.reconcile_locomotor_override(entity, before, after, previous) {
                self.entities.statuses.mark_locomotor_dirty(entity, before);
                continue;
            }
            match (resolved_before, resolved_after) {
                (Ok(previous), Err(())) => {
                    self.entities
                        .statuses
                        .locomotor_conflict_before
                        .insert(entity.slot, previous);
                }
                (_, Ok(_)) => {
                    self.entities
                        .statuses
                        .locomotor_conflict_before
                        .remove(entity.slot);
                }
                _ => {}
            }
        }
    }
    pub(crate) fn drain_due_statuses<const TRACE: bool>(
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
                    target_surface: None,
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
