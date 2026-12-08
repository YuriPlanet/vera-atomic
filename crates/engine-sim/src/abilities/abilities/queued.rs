// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn queued_cast_id(&self, operation: OperationHandle) -> Option<CastId> {
        self.operation_store.casts.get(operation).map(|s| s.id)
    }

    pub(crate) fn start_queued_cast(
        &mut self,
        caster: SlotHandle,
        operation: OperationHandle,
        lane: crate::production::LaneHandle,
        order: ProductionOrderId,
    ) -> Result<CastId, AbilityDiagnosticKind> {
        let record = *self.operation_store.record(operation);
        let house = record.initiator_house;
        let ability = record.ability;
        if !self.is_spatial(caster) || self.owner_slot(caster) != Some(house) {
            return Err(AbilityDiagnosticKind::InvalidCaster);
        }
        if self.operation_store.casts.get(operation).is_some() {
            return Err(AbilityDiagnosticKind::Busy);
        }
        let targeted = self.rules.abilities[ability.0 as usize]
            .search_area
            .is_some();
        if targeted && self.operation_store.casts.has_ability(caster, ability) {
            return Err(AbilityDiagnosticKind::Busy);
        }
        if (targeted || record.trigger.weapon().is_none())
            && self.ability_cooldown_due(caster, ability).is_some()
        {
            return Err(AbilityDiagnosticKind::Cooldown);
        }
        if self.abilities.exhausted {
            return Err(AbilityDiagnosticKind::IdExhausted);
        }
        debug_assert!(
            record
                .queue
                .is_some_and(|q| q.lane == lane && q.id == order)
        );
        self.operation_store.record_mut(operation).charge_complete = true;
        let id = self.mount_operation_cast(caster, operation, true)?;
        self.set_cast_ready(operation, self.frame);
        Ok(id)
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
        self.remove_cast(operation, refund && !success);
        if let Some(queued) = queued {
            self.finish_queued_cast(queued.lane, queued.id, caster, success, refund);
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

    pub(crate) fn queued_cast_available(&self, caster: SlotHandle, ability: AbilityId) -> bool {
        self.is_spatial(caster)
            && self.ability_cooldown_due(caster, ability).is_none()
            && (self.rules.abilities[ability.0 as usize]
                .search_area
                .is_none()
                || !self.operation_store.casts.has_ability(caster, ability))
    }

    pub(crate) fn complete_queued_birth_before_notify(&mut self, caster: SlotHandle, cast: CastId) {
        let Some(operation) = self.operation_store.casts.find(caster, cast) else {
            return;
        };
        let Some(queued) = self.operation_store.record(operation).queue else {
            return;
        };
        if self.operation_store.record(operation).burst_remaining > 1 {
            return;
        }
        if self.finish_queued_cast(queued.lane, queued.id, caster, true, false) {
            self.note_queued_product_completed();
        }
    }
}
