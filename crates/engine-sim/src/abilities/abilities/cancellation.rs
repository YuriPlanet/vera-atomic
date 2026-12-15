// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn cancel_active_ability(
        &mut self,
        house: HouseId,
        caster_id: EntityId,
        id: CastId,
    ) {
        let Some(caster) = self.registry.get(caster_id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        let Some(handle) = self.operation_store.casts.find(caster, id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if self.operation_store.record(handle).initiator_house != house
            || self.owner_slot(caster) != Some(house)
        {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        self.finish_session_cast(handle, false, true);
    }
    pub(super) fn remove_cast(&mut self, operation: OperationHandle, refund: bool) {
        self.remove_cast_retiring(operation, refund, &[]);
    }

    pub(super) fn remove_cast_retiring(
        &mut self,
        operation: OperationHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        if self.operation_store.casts.get(operation).is_none() {
            return;
        }
        self.remove_cast_ready(operation);
        self.remove_charge(operation);
        let record = *self.operation_store.record(operation);
        let session = self
            .operation_store
            .casts
            .remove(operation, record.ability)
            .expect("live cast");
        self.observe_charge_transition(session.caster, operation, crate::ChargePhase::Interrupted);
        if session.approach.is_some() && self.is_alive_slot(session.caster) {
            self.cancel_combat_movement(session.caster);
        }
        if let Some(weapon) = record.trigger.weapon() {
            self.unregister_weapon_operation(weapon.shooter, record.ability, operation);
        }
        self.remove_cast_watchers(operation, &session.captured, &session.watcher_indices);
        if record.queue.is_none() && refund {
            self.credit_operation_refund(record, retiring);
        }
        self.release_operation(operation);
    }

    pub(super) fn affected_casts(&self, entities: &[SlotHandle]) -> Vec<OperationHandle> {
        let mut affected = Vec::new();
        for &entity in entities {
            if let Some(watchers) = self.abilities.watchers.get(entity.slot as usize) {
                affected.extend(
                    watchers
                        .iter()
                        .filter(|w| w.member == entity)
                        .map(|w| w.operation),
                );
            }
            affected.extend(self.operation_store.casts.for_caster(entity));
        }
        affected.sort_unstable_by_key(|&op| {
            self.operation_store.casts.get(op).map(|s| (s.caster, s.id))
        });
        affected.dedup();
        affected
    }

    /// Resolve captured and caster invalidations against one event pre-state.
    pub(crate) fn invalidated_cast_operations(
        &self,
        entities: &[SlotHandle],
    ) -> Vec<(OperationHandle, bool)> {
        self.affected_casts(entities)
            .into_iter()
            .filter_map(|operation| {
                let session = self.operation_store.casts.get(operation)?;
                let record = self.operation_store.record(operation);
                let steps = self.rules.abilities[record.ability.0 as usize]
                    .cast_steps
                    .len();
                if session.executing && usize::from(session.stage) + 1 >= steps {
                    return None;
                }
                if record.queue.is_some() {
                    Some((operation, true))
                } else {
                    (record.paid > 0 && record.payment.is_some() && !record.refund_committed)
                        .then_some((operation, false))
                }
            })
            .collect()
    }

    pub(crate) fn remove_ability_entity(
        &mut self,
        entity: SlotHandle,
        retained: &[OperationHandle],
    ) {
        let affected = self.affected_casts(&[entity]);
        let mut refunds = Vec::new();
        for operation in affected {
            if retained.binary_search(&operation).is_ok() {
                continue;
            }
            let Some(session) = self
                .operation_store
                .casts
                .get(operation)
                .map(Session::metadata)
            else {
                continue;
            };
            if session.executing {
                self.operation_store
                    .casts
                    .get_mut(operation)
                    .unwrap()
                    .invalidated = true;
                continue;
            }
            let record = *self.operation_store.record(operation);
            if record.queue.is_none() {
                refunds.extend(self.operation_refund_credit(record, &[]));
            }
            if let Some(queued) = record.queue {
                self.remove_cast(operation, false);
                self.finish_queued_cast(
                    queued.lane,
                    queued.id,
                    session.caster,
                    false,
                    !record.refund_committed,
                );
            } else {
                self.remove_cast(operation, false);
            }
        }
        self.credit_operation_refunds(&mut refunds);
        self.retire_ability_cooldowns(entity);
    }

    pub(crate) fn cancel_payer_cast_operations(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        let mut operations = Vec::new();
        self.operation_store
            .visit_payer_operations(entity, |operation| operations.push(operation));
        operations.sort_unstable();
        for operation in operations {
            let Some(session) = self
                .operation_store
                .casts
                .get(operation)
                .map(Session::metadata)
            else {
                continue;
            };
            let record = *self.operation_store.record(operation);
            if record.queue.is_some() {
                continue;
            }
            if session.executing {
                let steps = self.rules.abilities[record.ability.0 as usize]
                    .cast_steps
                    .len();
                if usize::from(session.stage) + 1 < steps {
                    self.operation_store
                        .casts
                        .get_mut(operation)
                        .unwrap()
                        .invalidated = true;
                }
                continue;
            }
            self.remove_cast_retiring(operation, refund, retiring);
        }
    }
    pub(super) fn start_cast_cooldown(&mut self, session: &Session, attack_rate: Option<i64>) {
        let ability = self.operation_store.record(session.operation).ability;
        let delay = self.rules.abilities[ability.0 as usize]
            .cooldown
            .unwrap_or(0) as u64;
        if delay == 0 || !self.is_alive_slot(session.caster) {
            return;
        }
        let delay = attack_rate
            .and_then(|rate| crate::weapons::scaled_cooldown(delay, rate))
            .unwrap_or(delay);
        self.set_ability_cooldown(session.caster, ability, delay);
    }
}
