// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn advance_abilities<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.advance_charges::<TRACE>(frame_derived, frame_fused);
        let mut work = 0;
        while work < MAX_ABILITY_ATTEMPTS_PER_FRAME && !*frame_fused {
            self.drain_operation_counters::<TRACE>(frame_derived, frame_fused);
            if *frame_fused {
                break;
            }
            let Some((handle, ready_due)) = self.pop_cast_ready() else {
                break;
            };
            let Some(mut session) = self
                .operation_store
                .casts
                .get(handle)
                .map(Session::metadata)
            else {
                continue;
            };
            let operation = *self.operation_store.record(session.operation);
            if self.cast_is_held(&session) {
                continue;
            }
            work += 1;
            self.abilities.work.attempts += 1;
            let lateness = self.frame.saturating_sub(ready_due);
            self.abilities.work.delayed_attempts += usize::from(lateness > 0);
            self.abilities.work.max_lateness = self.abilities.work.max_lateness.max(lateness);
            if !self.is_alive_slot(session.caster)
                || self
                    .operation_store
                    .casts
                    .get(handle)
                    .unwrap()
                    .captured
                    .iter()
                    .any(|&(member, _, _)| !self.is_alive_slot(member))
            {
                self.finish_session_cast(handle, false, true);
                continue;
            }
            if !self.is_spatial(session.caster) {
                continue;
            }
            let ability = &self.rules.abilities[operation.ability.0 as usize];
            let steps = ability.cast_steps.len();
            let step = ability
                .cast_steps
                .get(session.stage as usize)
                .and_then(|id| self.rules.cast_steps.get(id.0 as usize))
                .map(|step| StepInfo {
                    input: step.input,
                    target_filter: step.target_filter,
                    capture_area: step.capture_area,
                });
            if steps > 0 && step.is_none() {
                self.finish_session_cast(handle, false, true);
                continue;
            }
            if step.as_ref().is_some_and(|step| step.input.is_some()) && session.selection.is_none()
            {
                continue;
            }
            if let Some(selection) = session.selection
                && selection
                    .entity
                    .is_some_and(|entity| !self.is_alive_slot(entity))
            {
                self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                if TRACE {
                    self.trace_cast_outcome(
                        self.registry.id(session.caster),
                        session.id,
                        session.stage,
                        CastTraceOutcome::Rejected(AbilityDiagnosticKind::InvalidTarget),
                    );
                }
                self.operation_store
                    .casts
                    .get_mut(handle)
                    .unwrap()
                    .selection = None;
                continue;
            }
            let final_step = usize::from(session.stage) + 1 >= steps;
            let outstanding = operation.cost.and_then(|cost| {
                (final_step
                    && operation.mode == CostMode::PayOnCast
                    && operation.paid < cost.amount)
                    .then_some((cost.counter, cost.amount - operation.paid))
            });
            if let Some((counter, amount)) = outstanding
                && !self.can_pay_ability(operation.payer, counter, amount)
            {
                self.abilities
                    .reject(AbilityDiagnosticKind::InsufficientFunds);
                if TRACE {
                    self.trace_entity(
                        self.registry.id(session.caster),
                        RuleTraceEvent::AbilityDiagnostic {
                            ability: Some(operation.ability),
                            kind: AbilityDiagnosticKind::InsufficientFunds,
                        },
                    );
                }
                self.operation_store
                    .casts
                    .get_mut(handle)
                    .unwrap()
                    .ready_after_funds = Some(self.frame.saturating_add(1));
                self.operation_store.record_mut(handle).waiting_for_funds = true;
                self.operation_store.block_funds(handle);
                continue;
            }
            let mut previous_capture = None;
            if let Some(step) = step
                && let Some(mut selection) = session.selection
                && !selection.prepared
            {
                if let Some(entity) = selection.entity {
                    let Some(position) = self.position_slot(entity) else {
                        self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                        if TRACE {
                            self.trace_entity(
                                self.registry.id(session.caster),
                                RuleTraceEvent::AbilityDiagnostic {
                                    ability: Some(operation.ability),
                                    kind: AbilityDiagnosticKind::InvalidTarget,
                                },
                            );
                        }
                        self.operation_store
                            .casts
                            .get_mut(handle)
                            .unwrap()
                            .selection = None;
                        continue;
                    };
                    selection.cell = position.cell_floor();
                    session.selection = Some(selection);
                    self.operation_store
                        .casts
                        .get_mut(handle)
                        .unwrap()
                        .selection = Some(selection);
                }
                let captured = match self.capture_for_step(&session, selection, step) {
                    Ok(captured) => captured,
                    Err(error) => {
                        self.abilities.reject(error);
                        if TRACE {
                            self.trace_cast_outcome(
                                self.registry.id(session.caster),
                                session.id,
                                session.stage,
                                CastTraceOutcome::Rejected(error),
                            );
                        }
                        self.operation_store
                            .casts
                            .get_mut(handle)
                            .unwrap()
                            .selection = None;
                        continue;
                    }
                };
                if let Some(captured) = captured {
                    let old = self
                        .operation_store
                        .casts
                        .get(handle)
                        .unwrap()
                        .captured
                        .clone();
                    if let Err(error) = self.set_cast_capture(handle, captured) {
                        self.abilities.reject(error);
                        if TRACE {
                            self.trace_cast_outcome(
                                self.registry.id(session.caster),
                                session.id,
                                session.stage,
                                CastTraceOutcome::Rejected(error),
                            );
                        }
                        self.operation_store
                            .casts
                            .get_mut(handle)
                            .unwrap()
                            .selection = None;
                        continue;
                    }
                    previous_capture = Some(old);
                }
                self.operation_store
                    .casts
                    .get_mut(handle)
                    .unwrap()
                    .selection
                    .as_mut()
                    .unwrap()
                    .prepared = true;
            }
            let actual = self.operation_store.casts.get_mut(handle).unwrap();
            actual.executing = true;
            let captured = std::mem::take(&mut actual.captured);
            let request = CastExecution {
                id: session.id,
                caster: session.caster,
                house: operation.initiator_house,
                ability: operation.ability,
                stage: session.stage,
                target: session.selection.and_then(|s| s.entity),
                target_cell: session.selection.map(|s| s.cell),
                captured: &captured,
                pay_on_cast: outstanding.map(|(counter, amount)| {
                    (operation.payer.expect("cost has payer"), counter, amount)
                }),
            };
            let result = self.execute_cast_step::<TRACE>(request, frame_derived, frame_fused);
            let Some(actual) = self.operation_store.casts.get_mut(handle) else {
                continue;
            };
            actual.captured = captured;
            actual.executing = false;
            let invalidated = actual.invalidated;
            if result == CastStepResult::Completed
                && let Some((_, amount)) = outstanding
            {
                self.operation_store.record_mut(session.operation).paid += amount;
            }
            if result != CastStepResult::Completed
                && !invalidated
                && let Some(previous) = previous_capture
            {
                if previous
                    .iter()
                    .any(|&(member, _, _)| !self.is_alive_slot(member))
                {
                    self.finish_session_cast(handle, false, true);
                    continue;
                }
                // Restoring the prior group cannot exceed the membership limit:
                // no other cast runs while this stage executes.
                self.set_cast_capture(handle, previous)
                    .expect("prior capture fits");
            }
            if result == CastStepResult::Completed && final_step {
                self.abilities.work.completed += 1;
                self.start_cast_cooldown(&session);
                self.finish_session_cast(handle, true, false);
                continue;
            }
            if invalidated {
                let refund =
                    self.operation_store.casts.get(handle).is_some_and(|s| {
                        !self.operation_store.record(s.operation).refund_committed
                    });
                self.finish_session_cast(handle, false, refund);
                continue;
            }
            match result {
                CastStepResult::Completed => {
                    let actual = self.operation_store.casts.get_mut(handle).unwrap();
                    actual.stage += 1;
                    actual.selection = None;
                    let next = &self.rules.cast_steps[self.rules.abilities
                        [operation.ability.0 as usize]
                        .cast_steps[usize::from(actual.stage)]
                    .0 as usize];
                    if next.input.is_none() {
                        self.set_cast_ready(handle, self.frame);
                    }
                }
                CastStepResult::Blocked => {
                    self.operation_store
                        .casts
                        .get_mut(handle)
                        .unwrap()
                        .selection = None;
                    if step.is_none_or(|step| step.input.is_none()) {
                        self.set_cast_ready(handle, self.frame.saturating_add(1));
                    }
                }
                CastStepResult::Rejected => {
                    if step.is_none_or(|step| step.input.is_none()) {
                        self.finish_session_cast(handle, false, true);
                    } else {
                        self.operation_store
                            .casts
                            .get_mut(handle)
                            .unwrap()
                            .selection = None;
                    }
                }
            }
        }
        self.drain_operation_counters::<TRACE>(frame_derived, frame_fused);
    }
}
