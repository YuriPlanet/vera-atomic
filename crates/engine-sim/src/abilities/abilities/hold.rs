// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn set_cast_hold(
        &mut self,
        house: HouseId,
        entity: AbilityCaster,
        id: CastId,
        held: bool,
    ) {
        let Some(caster) = self.resolve_caster(entity) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        let Some(operation) = self.operation_store.casts.find(caster, id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        let record = self.operation_store.record(operation);
        if record.initiator_house != house || caster.owner(self) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if let Some(queued) = record.queue {
            self.hold_queued_cast_order(house, queued.lane, queued.id, held);
            return;
        }
        self.set_cast_held_slot(operation, held);
    }

    pub(super) fn set_cast_held_slot(&mut self, operation: OperationHandle, held: bool) {
        let Some(session) = self.operation_store.casts.get(operation) else {
            return;
        };
        let caster = session.caster;
        let record = *self.operation_store.record(operation);
        let rate = if !self.ability_caster_active(caster, record.ability)
            || self.targeted_ability_disabled(caster, record.ability)
        {
            0
        } else {
            self.ability_charge_rate(caster, record.ability)
        };
        if held {
            self.remove_cast_ready(operation);
            self.remove_charge(operation);
        }
        let record = self.operation_store.record_mut(operation);
        record.set_held_and_rate(self.frame, held, rate);
        if held {
            record.charge_due = None;
        }
        if !held {
            self.resume_cast(operation);
        }
    }
}
