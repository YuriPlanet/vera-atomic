// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operation_charge::InstallmentResult;
use engine_schema::ModifierKind;

pub(crate) use crate::operation_charge::ChargeSchedule;

impl Sim {
    /// Read-only local clock for a visible actor. No target, cost or command state.
    /// Queued operations have their own factory presentation.
    pub fn charge_elapsed(&self, id: EntityId, ability: AbilityId) -> Option<u64> {
        self.charge_action(id, ability).map(|(elapsed, _)| elapsed)
    }

    /// Presentation sample for a visible actor. Only its bearing is public.
    /// No order, target identity, coordinate or predicted hit is exposed.
    pub fn charge_action(&self, id: EntityId, ability: AbilityId) -> Option<(u64, Option<u16>)> {
        let caster = self.registry.get(id)?;
        let (caster, ability) = self
            .charge_owner(caster, ability)
            .unwrap_or((caster, ability));
        self.operation_store
            .casts
            .iter_caster(caster)
            .find_map(|op| {
                let r = self.operation_store.get(op)?;
                if r.ability != ability || r.charge_complete || r.queue.is_some() {
                    return None;
                }
                let clock = r.clock?;
                (clock.duration() > 0).then(|| {
                    let elapsed =
                        (clock.progress_at(self.frame) / crate::work_clock::WORK_PER_FRAME) as u64;
                    let bearing = r.trigger.weapon().and_then(|t| {
                        let (from, to) = self.weapon_bearing_points(t)?;
                        (from != to).then(|| crate::movement::straight::facing(from, to))
                    });
                    (elapsed, bearing)
                })
            })
    }

    pub(super) fn observe_charge_transition(
        &mut self,
        caster: impl Into<CastActor>,
        operation: OperationHandle,
        phase: crate::ChargePhase,
    ) {
        let Some(caster) = caster.into().entity() else {
            return;
        };
        if self.presentation.is_none() {
            return;
        }
        let r = self.operation_store.record(operation);
        if r.queue.is_some() || r.charge_complete || !r.clock.is_some_and(|c| c.duration() > 0) {
            return;
        }
        if let (Some(source), Some(source_pose), Some(source_template)) = (
            self.registry.id(caster),
            self.spatial_pose_slot(caster),
            self.template_slot(caster),
        ) {
            self.record_presentation(crate::PresentationEvent::Charge {
                source,
                source_template,
                source_pose,
                ability: r.ability,
                phase,
            });
        }
    }

    /// All clocks sample the same authored channel, including resumed and queued casts.
    pub(crate) fn ability_charge_rate(
        &self,
        caster: impl Into<CastActor>,
        ability: engine_schema::AbilityId,
    ) -> i64 {
        let Some(caster) = caster.into().entity() else {
            return crate::work_clock::WORK_PER_FRAME as i64;
        };
        self.combined_modifier(
            caster,
            self.rules.abilities[ability.0 as usize].charge_modifier,
        )
    }

    pub(crate) fn ability_oldest_due_lateness(&self) -> Option<u64> {
        let due = Self::cast_ready_key(&self.operation_store, self.abilities.ready.head()?).0;
        (due <= self.frame).then(|| self.frame - due)
    }

    fn cast_charge_key(
        store: &OperationStore,
        operation: OperationHandle,
    ) -> (u64, CastActor, CastId) {
        let session = store.casts.get(operation).expect("scheduled cast");
        (
            store
                .record(operation)
                .charge_due
                .expect("scheduled charge"),
            session.caster,
            session.id,
        )
    }

    pub(crate) fn remove_charge(&mut self, operation: OperationHandle) {
        let store = &self.operation_store;
        self.abilities
            .charge_schedule
            .remove_by(operation, |op| Self::cast_charge_key(store, op));
    }

    pub(crate) fn schedule_charge(&mut self, operation: OperationHandle) {
        self.remove_charge(operation);
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let record = self.operation_store.record(operation);
        if record.queue_owns_clock() {
            return;
        }
        let clock = record.clock.expect("direct operation clock");
        let due = if !record.charge_complete
            && !record.held
            && self.ability_caster_active(session.caster, record.ability)
            && record.waiting_on.is_none()
            && (clock.duration() == 0 || clock.running())
        {
            clock.deadline(record.next_charge_work(&self.rules))
        } else {
            None
        };
        self.operation_store.record_mut(operation).charge_due = due;
        if let Some(due) = due {
            let store = &self.operation_store;
            self.abilities
                .charge_schedule
                .set_due_by(operation, due, self.frame, |op| {
                    Self::cast_charge_key(store, op)
                });
        }
    }

    pub(crate) fn ability_speed_changed(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            let record = *self.operation_store.record(operation);
            if self.rules.abilities[record.ability.0 as usize]
                .search_area
                .is_some()
            {
                let executing = self
                    .operation_store
                    .casts
                    .get(operation)
                    .is_some_and(|s| s.executing);
                if executing {
                    continue;
                }
                if self.combined_modifier(caster, ModifierKind::AttackSpeed) == 0 {
                    self.remove_cast_ready(operation);
                    self.remove_charge(operation);
                    if !record.charge_complete {
                        let current = self.operation_store.record_mut(operation);
                        if let Some(clock) = current.clock.as_mut() {
                            clock.change_rate(self.frame, 0);
                        }
                        current.charge_due = None;
                    }
                    continue;
                }
                if record.charge_complete
                    && !record.held
                    && record.waiting_on.is_none()
                    && self.ability_caster_active(caster, record.ability)
                {
                    self.resume_cast(operation);
                    continue;
                }
            }
            self.ability_operation_speed_changed(operation);
        }
    }

    fn ability_operation_speed_changed(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let caster = session.caster;
        let record = self.operation_store.record(operation);
        if record.queue_owns_clock()
            || !self.ability_caster_active(caster, record.ability)
            || record.charge_complete
            || record.waiting_on.is_some()
            || record.held
        {
            return;
        }
        let rate = self.ability_charge_rate(caster, record.ability);
        self.operation_store
            .record_mut(operation)
            .clock
            .as_mut()
            .expect("direct operation clock")
            .change_rate(self.frame, rate);
        self.schedule_charge(operation);
    }

    pub(crate) fn suspend_ability(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            self.remove_cast_ready(operation);
            self.remove_charge(operation);
            let record = self.operation_store.record_mut(operation);
            if !record.queue_owns_clock() {
                record
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(self.frame, 0);
                record.charge_due = None;
            }
        }
    }

    pub(crate) fn resume_ability(&mut self, caster: SlotHandle) {
        for operation in self.operation_store.casts.for_caster(caster) {
            self.resume_cast(operation);
        }
    }

    pub(super) fn resume_cast(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        if self.cast_is_held(session) || self.operation_store.record(operation).waiting_on.is_some()
        {
            return;
        }
        if self.targeted_ability_disabled(
            session.caster,
            self.operation_store.record(operation).ability,
        ) {
            return;
        }
        if !self.operation_store.record(operation).charge_complete {
            self.ability_operation_speed_changed(operation);
        } else {
            let mut due = self
                .operation_store
                .casts
                .get_mut(operation)
                .unwrap()
                .ready_after_funds
                .take()
                .unwrap_or(self.frame)
                .max(self.frame);
            let record = self.operation_store.record(operation);
            if let Some(crate::operation_store::QueuePhase::Releasing(release)) =
                record.queue.map(|q| q.phase)
            {
                due = due.max(release);
            }
            if let Some(next) = record.next_shot_due {
                due = due.max(next);
            }
            self.set_cast_ready(operation, due);
        }
    }

    pub(crate) fn wake_ability_operations(&mut self, operations: &[OperationHandle]) {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.abilities.charge_started));
        for &operation in operations {
            let Some(session) = self.operation_store.casts.get(operation) else {
                continue;
            };
            let caster = session.caster;
            let Some(record) = self.operation_store.get(operation) else {
                continue;
            };
            if record.waiting_on.is_none() || record.queue_owns_clock() {
                continue;
            }
            let ability = record.ability;
            self.operation_store.record_mut(operation).waiting_on = None;
            if self.ability_caster_active(caster, ability)
                && !self.operation_store.record(operation).held
            {
                if self.targeted_ability_disabled(
                    caster,
                    self.operation_store.record(operation).ability,
                ) {
                    continue;
                }
                if self.operation_store.record(operation).charge_complete {
                    self.resume_cast(operation);
                    continue;
                }
                let rate = self
                    .ability_charge_rate(caster, self.operation_store.record(operation).ability);
                self.operation_store
                    .record_mut(operation)
                    .clock
                    .as_mut()
                    .expect("direct operation clock")
                    .change_rate(resume_at, rate);
                self.schedule_charge(operation);
            }
        }
    }

    pub(super) fn advance_charges<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.abilities.charge_started = true;
        if *fused {
            return;
        }
        let store = &self.operation_store;
        let mut batch = self.abilities.charge_schedule.collect_due_by(
            self.frame,
            |slot| {
                store
                    .casts
                    .at_slot(slot)
                    .filter(|&op| store.record(op).charge_due.is_some())
            },
            |op| Self::cast_charge_key(store, op).0,
            |op| Self::cast_charge_key(store, op),
        );
        for operation in batch.drain(..) {
            let Some(session) = self.operation_store.casts.get(operation) else {
                continue;
            };
            let caster = session.caster;
            if *fused {
                if self.operation_store.record(operation).charge_due.is_some() {
                    self.schedule_charge(operation);
                }
                continue;
            }
            let ability = self.operation_store.record(operation).ability;
            if !self.ability_caster_active(caster, ability)
                || self.operation_store.record(operation).charge_due.is_none()
            {
                continue;
            }
            self.abilities.work.charge_updates += 1;
            self.advance_charge::<TRACE>(operation);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.abilities.charge_schedule.reuse_batch(batch);
    }

    pub(crate) fn advance_charge<const TRACE: bool>(&mut self, operation: OperationHandle) {
        let caster = self
            .operation_store
            .casts
            .get(operation)
            .expect("live cast")
            .caster;
        self.remove_charge(operation);
        if self.targeted_ability_disabled(caster, self.operation_store.record(operation).ability) {
            let record = self.operation_store.record_mut(operation);
            record
                .clock
                .as_mut()
                .expect("ability clock")
                .change_rate(self.frame, 0);
            record.charge_due = None;
            return;
        }
        if self
            .operation_store
            .record(operation)
            .trigger
            .weapon()
            .is_some()
        {
            let mut budget = self.area_work_remaining;
            let valid = self.validate_weapon_operation(operation, &mut budget);
            self.area_work_remaining = budget;
            match valid {
                Ok(true) => {}
                Ok(false) => {
                    self.cancel_weapon_operation(operation);
                    return;
                }
                Err(()) => {
                    self.operation_store.record_mut(operation).charge_due =
                        Some(self.frame.saturating_add(1));
                    let store = &self.operation_store;
                    self.abilities.charge_schedule.set_due_by(
                        operation,
                        self.frame.saturating_add(1),
                        self.frame,
                        |op| Self::cast_charge_key(store, op),
                    );
                    return;
                }
            }
        }
        let record = self.operation_store.record(operation);
        let def = &self.rules.abilities[record.ability.0 as usize];
        let atomic_instant_shot = record.trigger.weapon().is_some()
            && record
                .clock
                .is_some_and(|clock| def.instant_operation(clock.duration()));
        if !atomic_instant_shot
            && let InstallmentResult::InsufficientFunds =
                self.settle_operation_installment(operation)
        {
            if TRACE {
                let ability = self.operation_store.record(operation).ability;
                self.trace_entity(
                    caster.entity().and_then(|e| self.registry.id(e)),
                    RuleTraceEvent::AbilityDiagnostic {
                        ability: Some(ability),
                        kind: AbilityDiagnosticKind::InsufficientFunds,
                    },
                );
            }
            self.operation_store.record_mut(operation).charge_due = None;
            self.abilities
                .reject(AbilityDiagnosticKind::InsufficientFunds);
            return;
        }
        let record = self.operation_store.record_mut(operation);
        if record
            .clock
            .expect("direct operation clock")
            .is_complete(self.frame)
        {
            self.observe_charge_transition(caster, operation, crate::ChargePhase::Ready);
            let record = self.operation_store.record_mut(operation);
            record.charge_complete = true;
            record.charge_due = None;
            self.set_cast_ready(operation, self.frame);
        } else {
            self.schedule_charge(operation);
        }
    }
}
