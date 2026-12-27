// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    // Only a consumed, unsuccessful player selection opens a new attempt.
    // Budget deferral keeps its input and never changes the request identity.
    fn reopen_cast_selection(&mut self, handle: OperationHandle) {
        let manual = !self.operation_store.record(handle).trigger.is_automatic();
        let session = self
            .operation_store
            .casts
            .get_mut(handle)
            .expect("live cast");
        if session.selection.take().is_some() && manual {
            if let Some(attempt) = session.attempt.checked_add(1) {
                session.attempt = attempt;
            } else {
                self.abilities.reject(AbilityDiagnosticKind::IdExhausted);
                self.finish_session_cast(handle, false, true);
            }
        }
    }

    pub(crate) fn advance_abilities<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.advance_charges::<TRACE>(frame_derived, frame_fused);
        let mut work = 0;
        let mut deferred = Vec::new();
        while work < MAX_ABILITY_ATTEMPTS_PER_FRAME && !*frame_fused {
            self.drain_operation_counters::<TRACE>(frame_derived, frame_fused);
            if *frame_fused {
                break;
            }
            let Some((handle, ready_due)) = self.pop_cast_ready() else {
                break;
            };
            let Some(session) = self.operation_store.casts.get(handle) else {
                continue;
            };
            if self.cast_is_held(session) {
                continue;
            }
            work += 1;
            if self.advance_one_cast::<TRACE>(handle, ready_due, frame_derived, frame_fused)
                == CastProgress::Deferred
            {
                deferred.push((handle, ready_due));
            }
        }
        // Budget exhaustion makes no placement decision. Preserve FIFO age,
        // but never retry within this pass or stall unrelated effects.
        for (handle, due) in deferred {
            if self
                .operation_store
                .casts
                .get(handle)
                .is_some_and(|session| !self.cast_is_held(session) && session.ready_due.is_none())
            {
                self.set_cast_ready(handle, due);
            }
        }
        self.drain_operation_counters::<TRACE>(frame_derived, frame_fused);
    }
    /// The regular charge pass has already run this frame. Advance only this
    /// zero-duration request, leaving deferred work on the normal scheduler.
    pub(crate) fn run_instant_cast<const TRACE: bool>(
        &mut self,
        op: OperationHandle,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.abilities.work.attempts >= crate::abilities::MAX_ABILITY_ATTEMPTS_PER_FRAME {
            // The direct cast already owns its slot and has a scheduled deadline.
            return;
        }
        self.abilities.work.charge_updates += 1;
        self.advance_charge::<TRACE>(op);
        if self
            .operation_store
            .casts
            .get(op)
            .is_some_and(|s| s.ready_due.is_some_and(|d| d <= self.frame))
        {
            self.remove_cast_ready(op);
            if self.advance_one_cast::<TRACE>(op, self.frame, derived, fused)
                == crate::abilities::CastProgress::Deferred
                && self.operation_store.casts.get(op).is_some()
            {
                self.set_cast_ready(op, self.frame);
            }
        }
    }

    /// Execute exactly one already-ready cast without scanning the scheduler.
    pub(crate) fn advance_one_cast<const TRACE: bool>(
        &mut self,
        handle: OperationHandle,
        ready_due: u64,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> CastProgress {
        let Some(mut session) = self
            .operation_store
            .casts
            .get(handle)
            .map(Session::metadata)
        else {
            return CastProgress::Settled;
        };
        if self.cast_is_held(&session) {
            return CastProgress::Settled;
        }
        let record = self.operation_store.record_mut(session.operation);
        if let Some(queue) = &mut record.queue {
            queue.phase = crate::operation_store::QueuePhase::Casting;
        }
        let operation = *record;
        self.abilities.work.attempts += 1;
        let lateness = self.frame.saturating_sub(ready_due);
        self.abilities.work.delayed_attempts += usize::from(lateness > 0);
        self.abilities.work.max_lateness = self.abilities.work.max_lateness.max(lateness);
        if !session.caster.live(self) {
            self.finish_session_cast(handle, false, true);
            return CastProgress::Settled;
        }
        if session.shot_committed
            && let Some(channel) = self.channel_for(handle)
        {
            return self.advance_channel::<TRACE>(handle, channel, frame_derived, frame_fused);
        }
        let mut visibility_budget = self.area_work_remaining;
        let capture_visible = self
            .operation_store
            .casts
            .get(handle)
            .unwrap()
            .captured
            .iter()
            .try_fold(true, |visible, &(member, _, _)| {
                if !visible || !self.is_alive_slot(member) {
                    Ok(false)
                } else {
                    self.visible_to_slot(operation.initiator_house, member, &mut visibility_budget)
                }
            });
        self.area_work_remaining = visibility_budget;
        match capture_visible {
            Ok(true) => {}
            Ok(false) => {
                self.finish_session_cast(handle, false, true);
                return CastProgress::Settled;
            }
            Err(()) => {
                self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                self.set_cast_ready(handle, self.frame.saturating_add(1));
                return CastProgress::Settled;
            }
        }
        if !self.ability_caster_active(session.caster, operation.ability) {
            return CastProgress::Settled;
        }
        let attack_rate = self.rules.abilities[operation.ability.0 as usize]
            .search_area
            .map(|_| {
                self.combined_modifier(
                    session.caster.entity().expect("entity weapon"),
                    engine_schema::ModifierKind::AttackSpeed,
                )
            });
        if attack_rate == Some(0) {
            return CastProgress::Settled;
        }
        if let Some(trigger) = operation.trigger.weapon() {
            let mut budget = self.area_work_remaining;
            let valid = self.validate_weapon_operation(handle, &mut budget);
            self.area_work_remaining = budget;
            match valid {
                Ok(true) if !self.follow_aim(trigger) => {
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                    return CastProgress::Settled;
                }
                Ok(true) => {}
                Ok(false) => {
                    self.cancel_weapon_operation(handle);
                    return CastProgress::Settled;
                }
                Err(()) => {
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                    return CastProgress::Settled;
                }
            }
        }
        if !self.begin_next_shot::<TRACE>(handle) {
            return CastProgress::Settled;
        }
        let ability = &self.rules.abilities[operation.ability.0 as usize];
        let targeted = ability.search_area.is_some();
        let total_burst = ability.burst;
        let replaying_inputs =
            !operation.trigger.is_automatic() && operation.burst_remaining < total_burst;
        let steps = ability.cast_steps.len();
        let step = ability
            .cast_steps
            .get(session.stage as usize)
            .and_then(|id| self.rules.cast_steps.get(id.0 as usize))
            .map(|step| StepInfo {
                allow_empty: step.effects.iter().any(|op| {
                    matches!(
                        op,
                        engine_schema::EffectOp::Relocate(
                            _,
                            _,
                            engine_schema::RelocationMode::Available
                        )
                    )
                }),
                admission: step.admission,
                input: step.input,
                target_filter: step.target_filter,
                capture: step.capture,
                auto_search_area: step.auto_search_area,
                auto_search_origin: step.auto_search_origin,
            });
        if steps > 0 && step.is_none() {
            self.finish_session_cast(handle, false, true);
            return CastProgress::Settled;
        }
        if let Some(step) = step
            && step.input.is_some()
            && session.selection.is_none()
            && replaying_inputs
        {
            let saved = self.operation_store.casts.get(handle).and_then(|session| {
                session
                    .burst_inputs
                    .binary_search_by_key(&session.stage, |(stage, _)| *stage)
                    .ok()
                    .map(|index| session.burst_inputs[index].1)
            });
            let Some(mut saved) = saved else {
                self.finish_session_cast(handle, false, true);
                return CastProgress::Settled;
            };
            saved.prepared = false;
            self.operation_store
                .casts
                .get_mut(handle)
                .unwrap()
                .selection = Some(saved);
            session.selection = Some(saved);
        }
        if let Some(step) = step
            && step.input.is_some()
            && session.selection.is_none()
        {
            if !operation.trigger.is_automatic() {
                return CastProgress::Settled;
            }
            match self.automatic_cast_selection(&session, step) {
                automatic::AutoSelection::Selected(selection) => {
                    self.operation_store
                        .casts
                        .get_mut(handle)
                        .unwrap()
                        .selection = Some(selection);
                    session.selection = Some(selection);
                }
                automatic::AutoSelection::InvalidOrigin => {
                    self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                    self.finish_session_cast(handle, false, true);
                    return CastProgress::Settled;
                }
                automatic::AutoSelection::Missing => {
                    self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                    if operation.trigger.weapon().is_some() && step.auto_search_area.is_none() {
                        self.cancel_weapon_operation(handle);
                    } else {
                        self.set_cast_ready(handle, self.frame.saturating_add(1));
                    }
                    return CastProgress::Settled;
                }
                automatic::AutoSelection::Budget => {
                    self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                    return CastProgress::Settled;
                }
            }
        }
        let selected_visible = if let Some(entity) =
            session.selection.and_then(|selection| selection.entity)
        {
            if !self.is_alive_slot(entity) {
                Ok(false)
            } else {
                let mut budget = self.area_work_remaining;
                let visible = self.visible_to_slot(operation.initiator_house, entity, &mut budget);
                self.area_work_remaining = budget;
                visible
            }
        } else {
            Ok(true)
        };
        if selected_visible.is_err() {
            self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
            self.set_cast_ready(handle, self.frame.saturating_add(1));
            return CastProgress::Settled;
        }
        if selected_visible == Ok(false) {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            if TRACE {
                self.trace_cast_outcome(
                    session.caster.entity().and_then(|e| self.registry.id(e)),
                    session.id,
                    session.stage,
                    CastTraceOutcome::Rejected(AbilityDiagnosticKind::InvalidTarget),
                );
            }
            if replaying_inputs || step.is_some_and(|s| s.admission.requires_approach()) {
                self.finish_session_cast(handle, false, true);
                return CastProgress::Settled;
            }
            self.reopen_cast_selection(handle);
            if operation.trigger.is_automatic() {
                if operation.trigger.weapon().is_some()
                    && step.is_none_or(|s| s.auto_search_area.is_none())
                {
                    self.cancel_weapon_operation(handle);
                } else {
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                }
            }
            return CastProgress::Settled;
        }
        let final_step = usize::from(session.stage) + 1 >= steps;
        // Prepayment and installments have already advanced the same ledger.
        // A search area never decides whether or how much to charge.
        let paid = operation.funded_units();
        let outstanding = operation.payment.and_then(|p| {
            (!session.shot_committed && paid < p.units).then_some((p.first, p.units - paid))
        });
        let mut previous_capture = None;
        if let Some(step) = step
            && let Some(mut selection) = session.selection
            && !selection.prepared
        {
            if let Some(entity) = selection.entity {
                let Some(position) = self.position_slot(entity) else {
                    self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                    if replaying_inputs || step.admission.requires_approach() {
                        self.finish_session_cast(handle, false, true);
                        return CastProgress::Settled;
                    }
                    if TRACE {
                        self.trace_entity(
                            session.caster.entity().and_then(|e| self.registry.id(e)),
                            RuleTraceEvent::AbilityDiagnostic {
                                ability: Some(operation.ability),
                                kind: AbilityDiagnosticKind::InvalidTarget,
                            },
                        );
                    }
                    self.reopen_cast_selection(handle);
                    if operation.trigger.is_automatic() {
                        self.set_cast_ready(handle, self.frame.saturating_add(1));
                    }
                    return CastProgress::Settled;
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
                Err(AbilityDiagnosticKind::CaptureBudget) if self.fog.is_some() => {
                    self.abilities.reject(AbilityDiagnosticKind::CaptureBudget);
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                    return CastProgress::Settled;
                }
                Err(error) => {
                    self.abilities.reject(error);
                    if TRACE {
                        self.trace_cast_outcome(
                            session.caster.entity().and_then(|e| self.registry.id(e)),
                            session.id,
                            session.stage,
                            CastTraceOutcome::Rejected(error),
                        );
                    }
                    if replaying_inputs || step.admission.requires_approach() {
                        self.finish_session_cast(handle, false, true);
                        return CastProgress::Settled;
                    }
                    self.reopen_cast_selection(handle);
                    if operation.trigger.is_automatic() {
                        self.set_cast_ready(handle, self.frame.saturating_add(1));
                    }
                    return CastProgress::Settled;
                }
            };
            if step.admission.requires_approach()
                && !self.approach_cast(&session, selection, step.admission)
            {
                return CastProgress::Settled;
            }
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
                            session.caster.entity().and_then(|e| self.registry.id(e)),
                            session.id,
                            session.stage,
                            CastTraceOutcome::Rejected(error),
                        );
                    }
                    self.reopen_cast_selection(handle);
                    if operation.trigger.is_automatic() {
                        self.set_cast_ready(handle, self.frame.saturating_add(1));
                    }
                    return CastProgress::Settled;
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
        let pinned = operation.trigger.weapon().map(|weapon| weapon.target);
        let (target, target_cell, target_surface) = if let Some(selection) = session.selection {
            (
                selection.entity,
                Some(selection.cell),
                match selection.public {
                    AbilityTarget::Surface(target) => Some(target),
                    _ => None,
                },
            )
        } else {
            match pinned {
                Some(
                    crate::weapons::ForceTarget::Entity(entity)
                    | crate::weapons::ForceTarget::HostileEntity(entity),
                    // A latched entity order has exactly the same subject as
                    // an immediate shot. Only a point order binds TargetCell.
                ) => (Some(entity), None, None),
                Some(crate::weapons::ForceTarget::Cell(cell)) => (None, Some(cell), None),
                Some(crate::weapons::ForceTarget::Surface(surface)) => {
                    (None, Some(surface.node.cell), Some(surface))
                }
                None => (None, None, None),
            }
        };
        let request = CastExecution {
            previous: session.previous_target,
            burst_index: total_burst.saturating_sub(operation.burst_remaining),
            id: session.id,
            caster: session.caster,
            house: operation.initiator_house,
            ability: operation.ability,
            had_prior_commit: session.shot_committed,
            stage: session.stage,
            target,
            target_cell,
            target_surface,
            captured: &captured,
            pay_on_cast: outstanding.map(|(counter, amount)| {
                (operation.payer.expect("cost has payer"), counter, amount)
            }),
        };
        let result = self.execute_cast_step::<TRACE>(request, frame_derived, frame_fused);
        let Some(actual) = self.operation_store.casts.get_mut(handle) else {
            return CastProgress::Settled;
        };
        actual.captured = captured;
        actual.executing = false;
        let invalidated = actual.invalidated;
        if result.completed()
            && let Some(selection) = session.selection
        {
            actual.previous_target = Some(selection.public);
            if total_burst > 1
                && !operation.trigger.is_automatic()
                && operation.burst_remaining == total_burst
            {
                let mut saved = selection;
                saved.prepared = false;
                match actual
                    .burst_inputs
                    .binary_search_by_key(&session.stage, |(stage, _)| *stage)
                {
                    Ok(index) => actual.burst_inputs[index].1 = saved,
                    Err(index) => actual.burst_inputs.insert(index, (session.stage, saved)),
                }
            }
        }
        let shot_committed = actual.shot_committed;
        if !result.completed()
            && result != CastStepResult::Deferred
            && !invalidated
            && let Some(previous) = previous_capture
        {
            if previous
                .iter()
                .any(|&(member, _, _)| !self.is_alive_slot(member))
            {
                self.finish_session_cast(handle, false, true);
                return CastProgress::Settled;
            }
            // Restoring the prior group cannot exceed the membership limit:
            // no other cast runs while this stage executes.
            self.set_cast_capture(handle, previous)
                .expect("prior capture fits");
        }
        if result.completed() && final_step {
            self.abilities.work.completed += 1;
            if targeted {
                if shot_committed {
                    self.complete_shot(handle);
                } else {
                    self.abilities.reject(AbilityDiagnosticKind::NoEffect);
                    self.suppress_weapon_retrigger(
                        session.caster.entity().expect("entity weapon"),
                        operation.ability,
                    );
                    if operation.trigger.weapon().is_some() {
                        self.cancel_weapon_operation(handle);
                    } else {
                        self.finish_session_cast(handle, false, true);
                    }
                }
            } else {
                if operation.burst_remaining <= 1 {
                    self.start_cast_cooldown(&session, attack_rate);
                }
                self.complete_shot(handle);
            }
            return if targeted && shot_committed {
                CastProgress::WeaponCommitted
            } else {
                CastProgress::Settled
            };
        }
        if invalidated {
            let refund = self
                .operation_store
                .casts
                .get(handle)
                .is_some_and(|s| !self.operation_store.record(s.operation).refund_committed);
            self.finish_session_cast(handle, false, refund);
            return CastProgress::Settled;
        }
        if self.operation_store.record(handle).waiting_on.is_some() {
            return CastProgress::Settled;
        }
        match result {
            CastStepResult::Completed | CastStepResult::CompletedEmpty => {
                let actual = self.operation_store.casts.get_mut(handle).unwrap();
                actual.stage += 1;
                actual.attempt = 0;
                actual.selection = None;
                let next = &self.rules.cast_steps[self.rules.abilities[operation.ability.0 as usize]
                    .cast_steps[usize::from(actual.stage)]
                .0 as usize];
                if next.input.is_none() || operation.trigger.is_automatic() {
                    self.set_cast_ready(handle, self.frame);
                }
            }
            CastStepResult::Deferred => return CastProgress::Deferred,
            CastStepResult::WaitingExit | CastStepResult::Blocked => {
                if result == CastStepResult::WaitingExit
                    && let Some(queue) = &mut self.operation_store.record_mut(handle).queue
                {
                    queue.phase = crate::operation_store::QueuePhase::WaitingExit;
                }
                self.reopen_cast_selection(handle);
                if step.is_none_or(|step| step.input.is_none()) || operation.trigger.is_automatic()
                {
                    self.set_cast_ready(handle, self.frame.saturating_add(1));
                }
            }
            CastStepResult::Rejected => {
                if let Some(weapon) = operation.trigger.weapon() {
                    self.suppress_weapon_retrigger(weapon.shooter, operation.ability);
                }
                if step.is_none_or(|step| step.input.is_none()) || operation.trigger.is_automatic()
                {
                    self.finish_session_cast(handle, false, true);
                } else {
                    self.reopen_cast_selection(handle);
                }
            }
        }
        CastProgress::Settled
    }
}

#[cfg(test)]
mod d1_budget_tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    const INI: &str = "\
[Tag:Victim]
[Counter:Payload]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Credits]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Shots]
Scope=House
Min=0
Max=10
Initial=0
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Victim
[SearchArea:Aim]
Radius=5
TargetFilter=Enemy
[Event:Fired]
Event=OnFire
Condition=Cond_HasTag(Target,Victim)
Effect=Eff_AddCounter(OwnerHouse,Shots,1)
[Entity:Caster]
Counters=Payload
Events=Fired
Abilities=Strike
Vitality.MaxHP=10
[Ability:Strike]
TriggerMode=Active
SearchArea=Aim
ChargeTime=10
Burst=5
BurstDelay=3
Cooldown=76
CostMode=PayOnCast
CostScope=Operation
Cost=Payload(1)
Effects=Eff_DealDamage(Target,1)
[Entity:Enemy]
Vitality.MaxHP=100
Tags=Victim
";

    #[test]
    fn work_budget_failure_before_first_shot_defers_without_firing_or_charging() {
        let compiled = compile_ini("d1-budget.ini", INI).unwrap();
        let caster_type = compiled.symbols.template("Caster").unwrap();
        let enemy_type = compiled.symbols.template("Enemy").unwrap();
        let ability = compiled.symbols.ability("Strike").unwrap();
        let payload = compiled.symbols.counter("Payload").unwrap();
        let credits = compiled.symbols.counter("Credits").unwrap();
        let shots = compiled.symbols.counter("Shots").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .flat_map(|x| {
                        (0..8).map(move |y| {
                            (
                                CellCoord { x, y },
                                TerrainCell {
                                    ramp: 0,
                                    land_type: 0,
                                    height: 0,
                                    blocked: false,
                                    edges: 15,
                                },
                            )
                        })
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ],
            map,
        )
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: caster_type,
                house: HouseId(0),
                position: Position::at_cell_center(CellCoord { x: 1, y: 1 }),
            },
            Command::Spawn {
                template: enemy_type,
                house: HouseId(1),
                position: Position::at_cell_center(CellCoord { x: 4, y: 1 }),
            },
        ])
        .unwrap();
        let (caster, enemy) = {
            let mut ids = sim.entities();
            (ids.next().unwrap(), ids.next().unwrap())
        };
        let shooter = sim.registry.get(caster).unwrap();
        let enemy_slot = sim.registry.get(enemy).unwrap();
        let trigger = crate::operation_store::WeaponTrigger {
            shooter,
            origin: shooter,
            port: None,
            target: crate::weapons::ForceTarget::HostileEntity(enemy_slot),
            target_owner: Some(HouseId(1)),
            automatic: true,
        };
        let _operation = sim.start_weapon_operation(ability, trigger).unwrap();
        let cast = sim.cast_sessions(caster)[0].id;
        sim.area_work_remaining = 0;
        sim.advance_abilities::<false>(&mut 0, &mut false);
        assert_eq!(sim.counter(ScopeTarget::Entity(caster), payload), Some(1));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(100)
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), shots), Some(0));
        assert_eq!(sim.health(enemy), Some((100, 100)));
        assert!(
            sim.cast_session(caster, cast).is_some(),
            "budget exhaustion defers the operation instead of cancelling it"
        );
        for _ in 0..25 {
            if sim.counter(ScopeTarget::House(HouseId(0)), shots) == Some(1) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::Entity(caster), payload), Some(0));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(100)
        );
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), shots), Some(1));
        assert_eq!(sim.health(enemy), Some((99, 100)));
    }
}
