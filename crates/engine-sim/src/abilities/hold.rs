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
        let Some(operation) = self.operation_store.casts.find(caster, id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        let record = self.operation_store.record(operation);
        if record.initiator_house != house || self.owner_slot(caster) != Some(house) {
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
        let queued = record.queue.is_some();
        if !queued && record.held == held {
            return;
        }
        let rate = if held
            || record.waiting_for_funds
            || !self.is_spatial(caster)
            || (record.trigger.weapon().is_some()
                && self.combined_modifier(caster, engine_schema::ModifierKind::AttackSpeed) == 0)
        {
            0
        } else {
            let kind = if queued {
                engine_schema::ModifierKind::BuildSpeed
            } else {
                engine_schema::ModifierKind::RechargeSpeed
            };
            self.combined_modifier(caster, kind)
        };
        if held {
            self.remove_cast_ready(operation);
            self.remove_charge(operation);
        }
        if !queued || record.trigger.weapon().is_some() {
            let record = self.operation_store.record_mut(operation);
            if !queued {
                record.held = held;
            }
            if let Some(clock) = record.clock.as_mut() {
                clock.change_rate(self.frame, rate);
            }
            if held {
                record.charge_due = None;
            }
        }
        if !held {
            self.resume_cast(operation);
        }
    }
}
