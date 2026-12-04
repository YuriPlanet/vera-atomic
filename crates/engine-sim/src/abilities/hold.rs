// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn set_cast_hold(
        &mut self,
        house: HouseId,
        entity: EntityId,
        id: CastId,
        held: bool,
    ) {
        let Some(caster) = self.registry.get(entity) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        let Some(session) = self.abilities.session(caster) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if session.id != id {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        }
        if self.operation_store.record(session.operation).payer != house
            || self.owner_slot(caster) != Some(house)
        {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if let Some(queued) = session.queued {
            self.hold_queued_cast_order(house, queued.lane, queued.order, held);
            return;
        }
        self.set_cast_held_slot(caster, held);
    }

    pub(super) fn set_cast_held_slot(&mut self, caster: SlotHandle, held: bool) {
        let Some(session) = self.abilities.session(caster) else {
            return;
        };
        let operation = session.operation;
        let queued = session.queued.is_some();
        let record = *self.operation_store.record(operation);
        if !queued && record.held == held {
            return;
        }
        let rate = if held || record.waiting_for_funds || !self.is_spatial(caster) {
            0
        } else {
            self.combined_modifier(caster, engine_schema::ModifierKind::RechargeSpeed)
        };
        if !queued {
            let record = self.operation_store.record_mut(operation);
            record.held = held;
            if let Some(clock) = record.clock.as_mut() {
                clock.change_rate(self.frame, rate);
            }
        }
        if held {
            self.abilities.ready.remove(caster);
            self.abilities.charge_schedule.remove(caster);
            if !queued {
                self.operation_store.record_mut(operation).charge_due = None;
            }
        } else {
            self.resume_ability(caster);
        }
    }
}
