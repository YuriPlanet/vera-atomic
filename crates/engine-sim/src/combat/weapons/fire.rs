// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operations::{AdmissionOrder, AdmissionResult, OperationAdmission};

impl Sim {
    pub(crate) fn auto_weapons<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        stats: &mut crate::FrameStats,
        observer: &mut dyn crate::FrameObserver,
    ) {
        while self.weapons.first_scan.pop_due(self.frame).is_some() {}
        self.weapons.clear_engaged();
        if self.weapons.active_count == 0 {
            crate::frame_observer::detail::<OBSERVE>(
                observer,
                crate::FramePhase::WeaponCommit,
                stats,
            );
            return;
        }
        let mut shots = std::mem::take(&mut self.weapons.shots);
        let mut observations = std::mem::take(&mut self.weapons.observations);
        let mut expired_orders = std::mem::take(&mut self.weapons.expired_orders);
        let mut diagnostics = std::mem::take(&mut self.weapons.diagnostics);
        let mut engaged = std::mem::take(&mut self.weapons.engaged);
        let cursor = self.collect_weapons::<TRACE, OBSERVE>(
            &mut shots,
            &mut observations,
            &mut expired_orders,
            &mut diagnostics,
            &mut engaged,
            stats,
        );
        self.weapons.cursor = cursor;
        self.weapons.diagnostics = diagnostics;
        self.weapons.engaged = engaged;
        crate::frame_observer::detail::<OBSERVE>(observer, crate::FramePhase::WeaponCommit, stats);
        for observation in observations.drain(..) {
            match observation {
                WeaponObservation::Threat(shooter, target) => {
                    self.combat_move_observe(shooter, target)
                }
                WeaponObservation::Track(trigger) => {
                    self.track_during_reload(trigger);
                }
                WeaponObservation::Release(shooter) => self.release_aim(shooter),
            }
        }
        self.weapons.observations = observations;
        for shooter in expired_orders.drain(..) {
            self.clear_force_attack(shooter);
        }
        self.weapons.expired_orders = expired_orders;
        // Arbitrate in stable entity order after all decisions use the same snapshot.
        shots.sort_unstable_by_key(|shot| (shot.source, shot.priority));
        let mut finished_shooter = None;
        // Rechecks have their own frame budget so collection cannot starve selected intents.
        let mut recheck_frame = PER_FRAME;
        let mut recheck_shooter = None;
        let mut recheck_remaining = PER_SHOOTER;
        for shot in shots.drain(..) {
            if *fused {
                if TRACE {
                    if finished_shooter != Some(shot.source) {
                        self.trace_shot(shot, TraceWeaponOutcome::FrameFused);
                        finished_shooter = Some(shot.source);
                    }
                    continue;
                }
                break;
            }
            if finished_shooter == Some(shot.source) {
                continue;
            }
            let (origin, port) = self.weapon_origin_and_port(shot.source);
            if (origin != shot.origin || port != shot.port)
                || (shot.port.is_some() && !self.port_ready(shot.source))
            {
                if TRACE {
                    self.trace_shot(shot, TraceWeaponOutcome::SourceChanged);
                }
                continue;
            }
            let Some(source_pose) = self.weapon_muzzle_pose(shot.source) else {
                if TRACE {
                    self.trace_shot(shot, TraceWeaponOutcome::SourceChanged);
                }
                continue;
            };
            if self.owner_slot(shot.source) != Some(shot.source_owner) {
                if TRACE {
                    self.trace_shot(shot, TraceWeaponOutcome::SourceChanged);
                }
                continue;
            }
            if self
                .ability_cooldown_due(shot.source, shot.ability)
                .is_some()
            {
                continue;
            }
            let (target, aim) = match shot.target {
                ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                    let Some(pose) = self.spatial_pose_slot(target) else {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    };
                    if self.owner_slot(target) != shot.target_owner
                        || (matches!(shot.target, ForceTarget::HostileEntity(_))
                            && !self.hostile_attack_pair(shot.source, target))
                    {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    }
                    (Some(target), pose)
                }
                ForceTarget::Cell(cell) => {
                    let Some(pose) = self.ground_pose_at_cell(cell) else {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    };
                    (None, pose)
                }
                ForceTarget::Surface(target) => {
                    let Some(pose) = self.surface_target_pose(target) else {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    };
                    (None, pose)
                }
            };
            let event = shot.target.event(shot.source, self.owner_slot(shot.source));
            if recheck_shooter != Some(shot.source) {
                recheck_shooter = Some(shot.source);
                recheck_remaining = PER_SHOOTER;
            }
            let allowance = recheck_frame.min(recheck_remaining);
            let mut work = allowance;
            // Priority is the original index in Entity.abilities, including ordinary skills.
            // A live generation and current template check validates the mounted ability
            // without rescanning every entry after earlier effects have committed.
            let mounted = self.template_slot(shot.source).is_some_and(|template| {
                self.rules.templates()[template.0 as usize]
                    .abilities
                    .get(shot.priority as usize)
                    .copied()
                    == Some(shot.ability)
            });
            if !mounted {
                continue;
            }
            // Collection observes a common snapshot. Earlier commits can invalidate
            // the target regardless of whether this cast needs a persistent record.
            let trigger = shot.trigger();
            let immediate = self.weapon_is_immediate(shot.source, shot.ability);
            let mut duration = 0;
            let admission = (|| {
                if self.ability_in_flight_bounded(shot.source, shot.ability, &mut work)?
                    || !self.validate_mounted_weapon_trigger(
                        trigger,
                        shot.ability,
                        shot.source_owner,
                        None,
                        &mut work,
                    )?
                {
                    return Ok(false);
                }
                if !immediate {
                    if !self.weapon_trigger_start_allowed(
                        trigger,
                        shot.ability,
                        shot.source_owner,
                        &mut work,
                    )? {
                        return Ok(false);
                    }
                    duration = self.sampled_charge_duration(shot.ability, event, &mut work)?;
                    return Ok(true);
                }
                let ability = &self.rules.abilities[shot.ability.0 as usize];
                match self.check_operation_admission(
                    OperationAdmission {
                        ability: shot.ability,
                        event,
                        payment: ability.costs().first().copied().map(|cost| {
                            (self.resolve_ability_payer(shot.source, shot.ability), cost)
                        }),
                        payment_work: true,
                        order: AdmissionOrder::PaymentFirst,
                    },
                    &mut work,
                ) {
                    AdmissionResult::Allowed => Ok(true),
                    AdmissionResult::InsufficientFunds | AdmissionResult::ConditionDenied => {
                        Ok(false)
                    }
                    AdmissionResult::WorkLimit => Err(()),
                }
            })();
            let spent = allowance - work;
            if OBSERVE {
                stats.weapon_budget_units += spent as u64;
                stats.weapon_recheck_units += spent as u64;
            }
            recheck_frame -= spent;
            recheck_remaining -= spent;
            match admission {
                Ok(true) => {}
                Ok(false) => continue,
                Err(()) => {
                    self.weapons.diagnostics.push(WeaponDiagnostic {
                        entity: self.registry.id(shot.source),
                        kind: if recheck_frame == 0 {
                            WeaponDiagnosticKind::FrameBudget
                        } else {
                            WeaponDiagnosticKind::ShooterBudget
                        },
                    });
                    finished_shooter = Some(shot.source);
                    continue;
                }
            }
            if !self.steer_axis(shot.source, source_pose.position, aim.position) {
                finished_shooter = Some(shot.source);
                continue;
            }
            if !immediate {
                let def = &self.rules.abilities[shot.ability.0 as usize];
                let ready_now = def.instant_operation(duration);
                if let Some(operation) =
                    self.start_weapon_operation(shot.ability, trigger, duration)
                {
                    let mut committed = false;
                    if ready_now {
                        self.advance_charge::<TRACE>(operation);
                        if self
                            .operation_store
                            .get(operation)
                            .is_some_and(|record| record.charge_complete)
                        {
                            self.remove_cast_ready(operation);
                            committed = self.advance_one_cast::<TRACE>(
                                operation,
                                self.frame,
                                frame_derived,
                                fused,
                            ) == crate::abilities::CastProgress::WeaponCommitted;
                        }
                    }
                    if committed || self.operation_store.get(operation).is_some() {
                        finished_shooter = Some(shot.source);
                    }
                }
                continue;
            }
            // Capture before dispatch: a successful effect can destroy either
            // endpoint before the accepted shot is reported.
            let commit = self.capture_immediate_weapon_commit(shot, source_pose, aim);
            let (source_id, target_id) = if TRACE {
                (
                    self.registry.id(shot.source),
                    target.and_then(|target| self.registry.id(target)),
                )
            } else {
                (None, None)
            };
            let accepted = self.dispatch_ability_effects_result::<TRACE>(
                shot.ability,
                event,
                shot.firepower,
                frame_derived,
                fused,
            );
            let accepted = match accepted {
                Ok(true) => {
                    finished_shooter = Some(shot.source);
                    true
                }
                Ok(false) => false,
                Err(()) => {
                    finished_shooter = Some(shot.source);
                    false
                }
            };
            if TRACE {
                if *fused {
                    finished_shooter = Some(shot.source);
                }
                self.trace_weapon(
                    source_id,
                    target_id,
                    Some(shot.ability),
                    if accepted {
                        TraceWeaponOutcome::Fired
                    } else {
                        TraceWeaponOutcome::Rejected
                    },
                );
            }
            if accepted {
                self.finish_weapon_shot::<TRACE>(
                    commit,
                    super::operations::WeaponFinish::Immediate(shot, event),
                    frame_derived,
                    fused,
                );
            }
        }
        self.weapons.shots = shots;
    }

    fn trace_shot(&self, shot: FireIntent, outcome: TraceWeaponOutcome) {
        let target = match shot.target {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                self.registry.id(target)
            }
            ForceTarget::Cell(_) | ForceTarget::Surface(_) => None,
        };
        self.trace_weapon(
            self.registry.id(shot.source),
            target,
            Some(shot.ability),
            outcome,
        );
    }

    pub(crate) fn reject_weapon_effect(&mut self, source: SlotHandle, reason: DiagnosticKind) {
        let kind = match reason {
            DiagnosticKind::EntityCapacity => WeaponDiagnosticKind::EntityCapacity,
            DiagnosticKind::EventLimit => WeaponDiagnosticKind::EventLimit,
            DiagnosticKind::FrameEventLimit => WeaponDiagnosticKind::FrameEventLimit,
            reason => WeaponDiagnosticKind::EffectRejected(reason),
        };
        self.weapons.diagnostics.push(WeaponDiagnostic {
            entity: self.registry.id(source),
            kind,
        });
    }
}
