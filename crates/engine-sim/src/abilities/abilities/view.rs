// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    fn observed_caster(
        &self,
        observer: HouseId,
        subject: AbilityCaster,
    ) -> Result<CastActor, crate::UiObservationError> {
        match subject {
            AbilityCaster::Entity(id) => self.ui_owned(observer, id).map(CastActor::Entity),
            AbilityCaster::House(h) => {
                self.ui_house(observer)?;
                if h != observer {
                    return Err(crate::UiObservationError::NotOwner);
                }
                Ok(CastActor::House(h))
            }
        }
    }
    /// Check an active command, including queue limits and start conditions,
    /// without spending simulation budget or emitting diagnostics.
    pub fn observe_ability_admission(
        &self,
        observer: HouseId,
        entity: impl Into<AbilityCaster>,
        ability: AbilityId,
        remaining: &mut usize,
    ) -> Result<bool, crate::UiObservationError> {
        use crate::UiObservationError;
        let def = self
            .rules
            .abilities
            .get(ability.0 as usize)
            .ok_or(UiObservationError::InvalidReference)?;
        let entity = entity.into();
        if let Some(entity) = entity.entity()
            && def.queue_manager.is_some()
        {
            return self.observe_production_admission(observer, entity, ability, remaining);
        }
        let caster = self.observed_caster(observer, entity)?;
        match self.direct_ability_check(observer, caster, ability, remaining) {
            Ok(_) => Ok(true),
            Err(AbilityDiagnosticKind::AdmissionWorkLimit) => {
                Err(UiObservationError::BudgetExceeded)
            }
            Err(_) => Ok(false),
        }
    }

    /// Observe one mounted ability without copying captured entity lists.
    pub fn observe_ability(
        &self,
        observer: HouseId,
        entity: impl Into<AbilityCaster>,
        ability: AbilityId,
    ) -> Result<crate::ui_view::UiAbility, crate::ui_view::UiObservationError> {
        use crate::ui_view::UiObservationError;
        let caster = self.observed_caster(observer, entity.into())?;
        if !self.has_cast_authority(caster, ability) {
            return Err(UiObservationError::InvalidReference);
        }
        Ok(self.observe_mounted_ability(caster, ability))
    }

    pub(crate) fn observe_mounted_ability(
        &self,
        caster: impl Into<CastActor>,
        ability: AbilityId,
    ) -> crate::ui_view::UiAbility {
        use crate::ui_view::{UiAbility, UiAbilityPhase, UiProgress};
        let caster = caster.into();
        let cooldown_until = self.ability_cooldown_due(caster, ability);
        let def = &self.rules.abilities[ability.0 as usize];
        let upfront = crate::operation_store::OperationRecord::upfront_cost(def.payment.first());
        let upfront_affordable = upfront.is_none_or(|cost| {
            self.can_fund_ability(ability, self.resolve_ability_payer(caster, ability), cost)
        });
        let direct = self
            .operation_store
            .casts
            .iter_caster(caster)
            .filter_map(|op| self.operation_store.casts.get(op))
            .find(|s| {
                let record = self.operation_store.record(s.operation);
                record.ability == ability
                    && record.queue.is_none()
                    && record.trigger.occupies_direct_slot()
            });
        let active = direct.or_else(|| {
            self.operation_store
                .casts
                .iter_caster(caster)
                .filter_map(|op| self.operation_store.casts.get(op))
                .filter(|s| {
                    let record = self.operation_store.record(s.operation);
                    record.ability == ability
                        && (def.search_area.is_some() || record.trigger.occupies_direct_slot())
                })
                .min_by_key(|s| s.id)
        });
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
            upfront_affordable,
            cast: active.map(|s| s.id),
            phase,
            progress: active.map(|s| {
                UiProgress::from_clock(
                    self.operation_store
                        .record(s.operation)
                        .clock
                        .expect("started operation clock"),
                    self.frame,
                )
            }),
            stage: active.map(|s| s.stage),
            attempt: active.map(|s| s.attempt),
            selected: active.and_then(|s| s.selection.map(|v| v.public)),
            cooldown_until,
            waiting_for_funds: active.is_some_and(|s| {
                self.operation_store
                    .record(s.operation)
                    .waiting_on
                    .is_some()
            }),
            suspended: active.is_some_and(|s| {
                self.cast_is_held(s) || !self.ability_caster_active(caster, ability)
            }),
            zero_speed: active.is_some_and(|s| {
                let record = self.operation_store.record(s.operation);
                !record.charge_complete
                    && record.clock.is_some_and(|clock| !clock.running())
                    && record.waiting_on.is_none()
                    && !record.held
                    && self.ability_caster_active(caster, ability)
            }),
            busy: direct.is_some()
                || def.queue_manager.is_none()
                    && def.produce_entity.is_some()
                    && caster
                        .owner(self)
                        .is_some_and(|house| self.product_order_capacity(house, ability) == 0)
                || def.search_area.is_some()
                    && caster
                        .entity()
                        .is_some_and(|e| self.ability_in_flight(e, ability)),
        }
    }

    pub fn cast_session(
        &self,
        caster: impl Into<AbilityCaster>,
        cast: CastId,
    ) -> Option<CastSnapshot> {
        let caster = caster.into();
        let handle = self.resolve_caster(caster)?;
        let operation = self.operation_store.casts.find(handle, cast)?;
        self.cast_snapshot(caster, operation)
    }

    pub fn cast_sessions(&self, caster: impl Into<AbilityCaster>) -> Vec<CastSnapshot> {
        let caster = caster.into();
        let Some(handle) = self.resolve_caster(caster) else {
            return Vec::new();
        };
        self.operation_store
            .casts
            .for_caster(handle)
            .into_iter()
            .filter_map(|operation| self.cast_snapshot(caster, operation))
            .collect()
    }

    fn cast_snapshot(
        &self,
        caster: AbilityCaster,
        operation: OperationHandle,
    ) -> Option<CastSnapshot> {
        let s = self.operation_store.casts.get(operation)?;
        let record = self.operation_store.record(s.operation);
        let clock = record.clock.expect("started operation clock");
        let captured = s
            .captured
            .iter()
            .filter_map(|&(entity, x, y)| self.registry.id(entity).map(|id| (id, x, y)))
            .collect();
        Some(CastSnapshot {
            id: s.id,
            caster,
            house: record.initiator_house,
            ability: record.ability,
            stage: s.stage,
            attempt: s.attempt,
            phase: if !record.charge_complete {
                CastPhase::Charging
            } else if s.selection.is_some() || record.trigger.is_automatic() {
                CastPhase::Resolving
            } else {
                CastPhase::WaitingForTarget
            },
            charged_frames: (clock.progress_at(self.frame) / crate::work_clock::WORK_PER_FRAME)
                as u64,
            charge_frames: clock.duration(),
            paid: record.payment.map_or(0, |basis| {
                basis.amount(
                    self.rules.abilities[record.ability.0 as usize].costs()[0].amount,
                    record.paid,
                )
            }),
            captured,
            selected: s.selection.map(|s| s.public),
        })
    }
}
