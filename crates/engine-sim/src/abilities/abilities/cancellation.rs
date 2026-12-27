// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    // Refund credits for revoked grants are part of the bucket's ordinary writes.
    pub(crate) fn withdraw_grant(&mut self, handle: OperationHandle) {
        if let Some(session) = self.operation_store.casts.get_mut(handle) {
            if session.executing {
                session.invalidated = true;
            } else {
                if let Some(watches) = &mut self.watches {
                    watches.receipts.cancelled(handle);
                }
                self.finish_session_cast(handle, false, false);
            }
        }
    }
    /// A committed disable invalidates point orders bound to its exact nodes.
    /// Already-firing final stages are left untouched; later repair cannot revive.
    pub(crate) fn cancel_surface_target_operations(&mut self, nodes: &[engine_map::SurfaceNode]) {
        let bound = |target: SurfaceTarget| nodes.contains(&target.node);
        let mut candidates = self.entities.force_attack.slots.clone();
        candidates.sort_unstable();
        let mut slots = Vec::new();
        for slot in candidates {
            if let Some(target) = self.entities.force_attack.get(slot)
                && matches!(*target, crate::weapons::ForceTarget::Surface(target) if bound(target))
            {
                slots.push(slot);
            }
        }
        for slot in slots {
            let Some(&generation) = self.entities.generations.get(slot as usize) else {
                continue;
            };
            let entity = SlotHandle { slot, generation };
            self.clear_force_attack(entity);
        }
        let operations: Vec<_> = self
            .operation_store
            .casts
            .by_slot()
            .filter_map(|session| {
                let record = self.operation_store.record(session.operation);
                let weapon_bound = record
                    .trigger
                    .weapon()
                    .is_some_and(|weapon| matches!(weapon.target, crate::weapons::ForceTarget::Surface(target) if bound(target)));
                let selection_bound = session.selection.is_some_and(|selection| {
                    matches!(selection.public, AbilityTarget::Surface(target) if bound(target))
                }) || session.burst_inputs.iter().any(|(_, selection)| {
                    matches!(selection.public, AbilityTarget::Surface(target) if bound(target))
                });
                let previous_bound = matches!(session.previous_target, Some(AbilityTarget::Surface(target)) if bound(target));
 (weapon_bound || selection_bound || previous_bound).then_some(session.operation)
            })
            .collect();
        for operation in operations {
            let record = *self.operation_store.record(operation);
            if record.trigger.weapon().is_some() {
                self.cancel_weapon_operation(operation);
                continue;
            }
            if self.operation_committing(operation) {
                continue;
            }
            if self
                .operation_store
                .casts
                .get(operation)
                .is_some_and(|session| session.executing)
            {
                self.operation_store
                    .casts
                    .get_mut(operation)
                    .unwrap()
                    .invalidated = true;
            } else {
                self.finish_session_cast(operation, false, true);
            }
        }
    }

    pub(crate) fn cancel_active_ability(
        &mut self,
        house: HouseId,
        caster_id: AbilityCaster,
        id: CastId,
    ) {
        let Some(caster) = self.resolve_caster(caster_id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        let Some(handle) = self.operation_store.casts.find(caster, id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if self.operation_store.record(handle).initiator_house != house
            || caster.owner(self) != Some(house)
        {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if let Some(watches) = &mut self.watches {
            watches.receipts.cancelled(handle);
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
        if let Some(actor) = session.caster.entity() {
            self.settle_visit(actor, operation, false);
        }
        self.observe_charge_transition(session.caster, operation, crate::ChargePhase::Interrupted);
        if session.approach.is_some()
            && let Some(actor) = session.caster.entity()
            && self.is_alive_slot(actor)
        {
            self.cancel_combat_movement(actor);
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
                refunds.extend(self.operation_refund_credits(record, &[]));
            }
            if let Some(queued) = record.queue {
                self.remove_cast(operation, false);
                self.finish_queued_cast(
                    queued.lane,
                    queued.id,
                    session.caster.entity().expect("queued producer"),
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
        let delay = self.rules.abilities[ability.0 as usize].cooldown.frames() as u64;
        if delay == 0 || !session.caster.live(self) {
            return;
        }
        let delay = attack_rate
            .and_then(|rate| crate::weapons::scaled_cooldown(delay, rate))
            .unwrap_or(delay);
        self.set_ability_cooldown(session.caster, ability, delay);
    }
}
