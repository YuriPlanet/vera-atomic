// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct QueuedCast {
    pub(super) lane: usize,
    pub(super) order: ProductionOrderId,
}

impl Sim {
    pub(crate) fn queued_cast_id(
        &self,
        caster: SlotHandle,
        lane: usize,
        order: ProductionOrderId,
    ) -> Option<CastId> {
        let session = self.abilities.session(caster)?;
        (session.queued == Some(QueuedCast { lane, order })).then_some(session.id)
    }

    pub(crate) fn start_queued_cast(
        &mut self,
        caster: SlotHandle,
        operation: OperationHandle,
        lane: usize,
        order: ProductionOrderId,
    ) -> Result<CastId, AbilityDiagnosticKind> {
        let record = *self.operation_store.record(operation);
        let house = record.payer;
        let ability = record.ability;
        if !self.is_spatial(caster) || self.owner_slot(caster) != Some(house) {
            return Err(AbilityDiagnosticKind::InvalidCaster);
        }
        if self.abilities.session(caster).is_some() {
            return Err(AbilityDiagnosticKind::Busy);
        }
        if self
            .abilities
            .cooldowns
            .get(caster.slot as usize)
            .and_then(Option::as_ref)
            .filter(|c| c.generation == caster.generation)
            .is_some_and(|c| {
                c.entries
                    .iter()
                    .any(|&(id, due)| id == ability && due > self.frame)
            })
        {
            return Err(AbilityDiagnosticKind::Cooldown);
        }
        if self.abilities.exhausted {
            return Err(AbilityDiagnosticKind::IdExhausted);
        }
        let id = CastId(self.abilities.next_id);
        if let Some(next) = self.abilities.next_id.checked_add(1) {
            self.abilities.next_id = next;
        } else {
            self.abilities.exhausted = true;
        }
        let index = caster.slot as usize;
        if self.abilities.sessions.len() <= index {
            self.abilities.sessions.resize_with(index + 1, || None);
        }
        self.operation_store.retain(operation);
        self.operation_store.record_mut(operation).charge_complete = true;
        self.abilities.sessions[index] = Some(Session {
            id,
            caster,
            operation,
            stage: 0,
            queued: Some(QueuedCast { lane, order }),
            selection: None,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: false,
            invalidated: false,
        });
        self.abilities.ready.set(Ready {
            due: self.frame,
            caster,
        });
        Ok(id)
    }

    pub(crate) fn cancel_queued_cast(
        &mut self,
        caster: SlotHandle,
        lane: usize,
        order: ProductionOrderId,
    ) {
        if self
            .abilities
            .session(caster)
            .is_some_and(|s| s.queued == Some(QueuedCast { lane, order }))
        {
            if self.abilities.session(caster).is_some_and(|s| s.executing) {
                self.abilities.session_mut(caster).unwrap().invalidated = true;
            } else {
                self.remove_cast(caster, false);
            }
        }
    }

    pub(crate) fn hold_queued_cast(
        &mut self,
        caster: SlotHandle,
        lane: usize,
        order: ProductionOrderId,
        held: bool,
    ) {
        if self
            .abilities
            .session(caster)
            .is_some_and(|s| s.queued == Some(QueuedCast { lane, order }))
        {
            self.set_cast_held_slot(caster, held);
        }
    }

    pub(super) fn finish_session_cast(&mut self, caster: SlotHandle, success: bool, refund: bool) {
        let queued = self.abilities.session(caster).and_then(|s| s.queued);
        self.remove_cast(caster, refund && !success);
        if let Some(queued) = queued {
            self.finish_queued_cast(queued.lane, queued.order, caster, success, refund);
        }
    }

    pub(crate) fn queued_casts_invalidated_by(
        &self,
        entities: &[SlotHandle],
    ) -> Vec<(usize, ProductionOrderId, SlotHandle)> {
        let mut affected = Vec::new();
        for &entity in entities {
            if let Some(watchers) = self.abilities.watchers.get(entity.slot as usize) {
                affected.extend(
                    watchers
                        .iter()
                        .filter(|w| w.member == entity)
                        .map(|w| (w.caster, w.cast)),
                );
            }
            if let Some(s) = self.abilities.session(entity) {
                affected.push((entity, s.id));
            }
        }
        affected.sort_unstable();
        affected.dedup();
        affected
            .into_iter()
            .filter_map(|(caster, id)| {
                let s = self.abilities.session(caster).filter(|s| s.id == id)?;
                let final_stage = usize::from(s.stage) + 1
                    >= self.rules.abilities
                        [self.operation_store.record(s.operation).ability.0 as usize]
                        .cast_steps
                        .len();
                if s.executing && final_stage {
                    return None;
                }
                let q = s.queued?;
                Some((q.lane, q.order, caster))
            })
            .collect()
    }

    pub(crate) fn queued_cast_committing(
        &self,
        caster: SlotHandle,
        lane: usize,
        order: ProductionOrderId,
    ) -> bool {
        self.abilities.session(caster).is_some_and(|s| {
            s.queued == Some(QueuedCast { lane, order })
                && s.executing
                && usize::from(s.stage) + 1
                    >= self.rules.abilities
                        [self.operation_store.record(s.operation).ability.0 as usize]
                        .cast_steps
                        .len()
        })
    }

    pub(crate) fn queued_cast_executing(
        &self,
        caster: SlotHandle,
        lane: usize,
        order: ProductionOrderId,
    ) -> bool {
        self.abilities
            .session(caster)
            .is_some_and(|s| s.queued == Some(QueuedCast { lane, order }) && s.executing)
    }

    pub(crate) fn queued_cast_available(&self, caster: SlotHandle, ability: AbilityId) -> bool {
        self.is_spatial(caster)
            && self.abilities.session(caster).is_none()
            && !self
                .abilities
                .cooldowns
                .get(caster.slot as usize)
                .and_then(Option::as_ref)
                .filter(|c| c.generation == caster.generation)
                .is_some_and(|c| {
                    c.entries
                        .iter()
                        .any(|&(id, due)| id == ability && due > self.frame)
                })
    }

    pub(crate) fn complete_queued_birth_before_notify(&mut self, caster: SlotHandle, cast: CastId) {
        let queued = self
            .abilities
            .session(caster)
            .filter(|s| s.id == cast)
            .and_then(|s| s.queued);
        if let Some(queued) = queued
            && self.finish_queued_cast(queued.lane, queued.order, caster, true, false)
        {
            self.note_queued_product_completed();
        }
    }
}
