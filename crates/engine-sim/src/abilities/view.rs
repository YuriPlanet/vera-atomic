// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Observe one mounted ability without copying captured entity lists.
    pub fn observe_ability(
        &self,
        observer: HouseId,
        entity: EntityId,
        ability: AbilityId,
    ) -> Result<crate::ui_view::UiAbility, crate::ui_view::UiObservationError> {
        use crate::ui_view::UiObservationError;
        let caster = self.ui_owned(observer, entity)?;
        let template = self
            .template_slot(caster)
            .ok_or(UiObservationError::InvalidEntity)?;
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            return Err(UiObservationError::InvalidReference);
        }
        Ok(self.observe_mounted_ability(caster, ability))
    }

    pub(crate) fn observe_mounted_ability(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
    ) -> crate::ui_view::UiAbility {
        use crate::ui_view::{UiAbility, UiAbilityPhase, UiProgress};
        let cooldown_until = self
            .abilities
            .cooldowns
            .get(caster.slot as usize)
            .and_then(Option::as_ref)
            .filter(|c| c.generation == caster.generation)
            .and_then(|c| {
                c.entries
                    .binary_search_by_key(&ability, |&(id, _)| id)
                    .ok()
                    .map(|index| c.entries[index].1)
            })
            .filter(|&due| due > self.frame);
        let session = self.abilities.session(caster);
        let active =
            session.filter(|s| self.operation_store.record(s.operation).ability == ability);
        let phase = if let Some(s) = active {
            if !self.operation_store.record(s.operation).charge_complete {
                UiAbilityPhase::Charging
            } else if s.selection.is_some() {
                UiAbilityPhase::Resolving
            } else {
                let needs_target = self.rules.abilities[ability.0 as usize]
                    .cast_steps
                    .get(s.stage as usize)
                    .and_then(|id| self.rules.cast_steps.get(id.0 as usize))
                    .is_some_and(|step| step.input.is_some());
                if needs_target {
                    UiAbilityPhase::WaitingTarget
                } else {
                    UiAbilityPhase::Ready
                }
            }
        } else if cooldown_until.is_some() {
            UiAbilityPhase::Cooldown
        } else {
            UiAbilityPhase::Idle
        };
        UiAbility {
            ability,
            cast: active.map(|s| s.id),
            phase,
            progress: active.map(|s| {
                UiProgress::from_clock(
                    if s.queued.is_some() {
                        WorkClock::new(0, self.frame, 0)
                    } else {
                        self.operation_store
                            .record(s.operation)
                            .clock
                            .expect("direct operation clock")
                    },
                    self.frame,
                )
            }),
            stage: active.map(|s| s.stage),
            selected: active.and_then(|s| s.selection.map(|v| v.public)),
            cooldown_until,
            waiting_for_funds: active.is_some_and(|s| {
                s.queued.is_none() && self.operation_store.record(s.operation).waiting_for_funds
            }),
            suspended: active.is_some_and(|s| self.cast_is_held(s) || !self.is_spatial(caster)),
            zero_speed: active.is_some_and(|s| {
                let record = self.operation_store.record(s.operation);
                !record.charge_complete
                    && record.clock.is_some_and(|clock| !clock.running())
                    && !record.waiting_for_funds
                    && !record.held
                    && self.is_spatial(caster)
            }),
            busy: session.is_some(),
        }
    }

    pub fn cast_session(&self, caster: EntityId) -> Option<CastSnapshot> {
        let handle = self.registry.get(caster)?;
        let s = self.abilities.session(handle)?;
        let record = self.operation_store.record(s.operation);
        let clock = if s.queued.is_some() {
            WorkClock::new(0, self.frame, 0)
        } else {
            record.clock.expect("direct operation clock")
        };
        let captured = s
            .captured
            .iter()
            .filter_map(|&(entity, x, y)| self.registry.id(entity).map(|id| (id, x, y)))
            .collect();
        Some(CastSnapshot {
            id: s.id,
            caster,
            house: record.payer,
            ability: record.ability,
            stage: s.stage,
            phase: if !record.charge_complete {
                CastPhase::Charging
            } else if s.selection.is_some() {
                CastPhase::Resolving
            } else {
                CastPhase::WaitingForTarget
            },
            charged_frames: (clock.progress_at(self.frame) / crate::work_clock::WORK_PER_FRAME)
                as u64,
            charge_frames: clock.duration(),
            paid: if s.queued.is_some() { 0 } else { record.paid },
            captured,
            selected: s.selection.map(|s| s.public),
        })
    }
}
