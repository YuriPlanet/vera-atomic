// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn queued_cast_id(&self, operation: OperationHandle) -> Option<CastId> {
        self.operation_store.casts.get(operation).map(|s| s.id)
    }

    pub(crate) fn validate_queued_executor(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
    ) -> Result<(), AbilityDiagnosticKind> {
        if !self.ability_caster_active(caster, ability) {
            return Err(AbilityDiagnosticKind::InvalidCaster);
        }
        if self.rules.abilities[ability.0 as usize]
            .search_area
            .is_some()
            && self.operation_store.casts.has_ability(caster, ability)
        {
            return Err(AbilityDiagnosticKind::Busy);
        }
        if self.ability_cooldown_due(caster, ability).is_some() {
            return Err(AbilityDiagnosticKind::Cooldown);
        }
        Ok(())
    }

    pub(crate) fn start_queued_cast(
        &mut self,
        caster: SlotHandle,
        operation: OperationHandle,
    ) -> Result<(), AbilityDiagnosticKind> {
        let record = self.operation_store.record(operation);
        if self.owner_slot(caster) != Some(record.initiator_house) {
            return Err(AbilityDiagnosticKind::InvalidCaster);
        }
        if self.operation_store.casts.get(operation).is_some() {
            return Err(AbilityDiagnosticKind::Busy);
        }
        self.validate_queued_executor(caster, record.ability)?;
        self.mount_operation_cast(caster, operation, true)?;
        let record = self.operation_store.record_mut(operation);
        record.charge_complete = true;
        let queue = record.queue.as_mut().expect("queued operation");
        if queue.factory.is_some() {
            queue.factory = Some(caster);
        }
        if matches!(
            record.trigger,
            crate::operation_store::TriggerContext::Enqueue
        ) && let Some(watches) = &mut self.watches
        {
            watches.receipts.executor(operation, caster);
        }
        use crate::operation_store::QueuePhase;
        // Charge and billing have finished. The same cast owns the exit,
        // including any later retries if every legal cell remains occupied.
        let due = match self.rules.abilities[record.ability.0 as usize].product_placement {
            engine_schema::ProductPlacement::Exit { delay, .. }
            | engine_schema::ProductPlacement::Track { delay, .. } => {
                self.frame.saturating_add(u64::from(delay))
            }
            engine_schema::ProductPlacement::Target => self.frame,
        };
        queue.phase = if due > self.frame {
            QueuePhase::Releasing(due)
        } else {
            QueuePhase::Casting
        };
        self.set_cast_ready(operation, due);
        Ok(())
    }

    pub(crate) fn cancel_queued_cast(&mut self, operation: OperationHandle) {
        let Some(session) = self.operation_store.casts.get_mut(operation) else {
            return;
        };
        if session.executing {
            session.invalidated = true;
        } else {
            self.remove_cast(operation, false);
        }
    }

    pub(crate) fn hold_queued_cast(&mut self, operation: OperationHandle, held: bool) {
        if self.operation_store.casts.get(operation).is_some() {
            let queue = self
                .operation_store
                .record_mut(operation)
                .queue
                .as_mut()
                .expect("queued cast");
            if let crate::operation_store::QueuePhase::Releasing(time) = &mut queue.phase {
                *time = if held {
                    time.saturating_sub(self.frame)
                } else {
                    self.frame.saturating_add(*time)
                };
            }
            self.set_cast_held_slot(operation, held);
        }
    }

    pub(super) fn finish_session_cast(
        &mut self,
        operation: OperationHandle,
        success: bool,
        refund: bool,
    ) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let caster = session.caster;
        let queued = self.operation_store.record(operation).queue;
        if success && let Some(observations) = &mut self.presentation {
            observations.transition(operation, crate::OperationPhase::Completed);
        }
        if success && let Some(actor) = caster.entity() {
            self.settle_visit(actor, operation, true);
        }
        self.remove_cast(operation, refund && !success);
        if let Some(queued) = queued {
            self.finish_queued_cast(
                queued.lane,
                queued.id,
                caster.entity().expect("queued producer"),
                success,
                refund,
            );
        }
    }

    pub(crate) fn operation_committing(&self, operation: OperationHandle) -> bool {
        self.operation_store.casts.get(operation).is_some_and(|s| {
            let record = self.operation_store.record(operation);
            s.executing
                && usize::from(s.stage) + 1
                    >= self.rules.abilities[record.ability.0 as usize]
                        .cast_steps
                        .len()
        })
    }

    pub(crate) fn queued_cast_executing(&self, operation: OperationHandle) -> bool {
        self.operation_store
            .casts
            .get(operation)
            .is_some_and(|s| s.executing)
    }

    pub(crate) fn complete_queued_birth_before_notify(&mut self, caster: SlotHandle, cast: CastId) {
        let Some(operation) = self.operation_store.casts.find(caster, cast) else {
            return;
        };
        let Some(queued) = self.operation_store.record(operation).queue else {
            return;
        };
        self.note_queued_product_completed();
        if self.operation_store.record(operation).burst_remaining == 1 {
            self.finish_queued_cast(queued.lane, queued.id, caster, true, false);
        }
    }
}
