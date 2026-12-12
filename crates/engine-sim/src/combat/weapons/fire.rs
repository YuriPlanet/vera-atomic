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
        let cursor = self.collect_weapons::<TRACE, OBSERVE>(
            &mut shots,
            &mut observations,
            &mut expired_orders,
            &mut diagnostics,
            stats,
        );
        self.weapons.cursor = cursor;
        self.weapons.diagnostics = diagnostics;
        crate::frame_observer::detail::<OBSERVE>(observer, crate::FramePhase::WeaponCommit, stats);
        for (shooter, target) in observations.drain(..) {
            self.combat_move_observe(shooter, target);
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
            let Some(source_pose) = self.spatial_pose_slot(shot.source) else {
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
            };
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shot.source),
                source: Some(shot.source),
                caster_house: self.owner_slot(shot.source),
                target,
                target_cell: match shot.target {
                    ForceTarget::Cell(cell) => Some(cell),
                    _ => None,
                },
                depth: 0,
                sequence_parent: None,
            };
            let ability = &self.rules.abilities[shot.ability.0 as usize];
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
            let readiness = self.ability_in_flight_bounded(shot.source, shot.ability, &mut work);
            let immediate = match readiness {
                Ok(false) => self.weapon_is_immediate(shot.source, shot.ability),
                Ok(true) => {
                    let spent = allowance - work;
                    if OBSERVE {
                        stats.weapon_budget_units += spent as u64;
                        stats.weapon_recheck_units += spent as u64;
                    }
                    recheck_frame -= spent;
                    recheck_remaining -= spent;
                    continue;
                }
                Err(()) => {
                    if OBSERVE {
                        stats.weapon_budget_units += (allowance - work) as u64;
                        stats.weapon_recheck_units += (allowance - work) as u64;
                    }
                    recheck_frame -= allowance - work;
                    recheck_remaining -= allowance - work;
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
            };
            if !immediate {
                let trigger = crate::operation_store::WeaponTrigger {
                    shooter: shot.source,
                    target: shot.target,
                    target_owner: shot.target_owner,
                    automatic: shot.automatic,
                };
                let valid = self
                    .validate_mounted_weapon_trigger(
                        trigger,
                        shot.ability,
                        shot.source_owner,
                        &mut work,
                    )
                    .and_then(|valid| {
                        if valid {
                            self.weapon_trigger_start_allowed(
                                trigger,
                                shot.ability,
                                shot.source_owner,
                                &mut work,
                            )
                        } else {
                            Ok(false)
                        }
                    });
                let spent = allowance - work;
                if OBSERVE {
                    stats.weapon_budget_units += spent as u64;
                    stats.weapon_recheck_units += spent as u64;
                }
                recheck_frame -= spent;
                recheck_remaining -= spent;
                match valid {
                    Ok(true) => {
                        let def = &self.rules.abilities[shot.ability.0 as usize];
                        let ready_now = def.burst > 1
                            && def.charge_time.unwrap_or(0) == 0
                            && def.queue_manager.is_none()
                            && def.cast_steps.is_empty()
                            && def.produce_entity.is_none();
                        if let Some(operation) = self.start_weapon_operation(shot.ability, trigger)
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
                                    );
                                }
                            }
                            if committed || self.operation_store.get(operation).is_some() {
                                finished_shooter = Some(shot.source);
                            }
                        }
                    }
                    Ok(false) => {}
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
                    }
                }
                continue;
            }
            let allowed = self.check_operation_admission(
                OperationAdmission {
                    ability: shot.ability,
                    event,
                    payment: ability
                        .cost()
                        .map(|cost| (self.resolve_ability_payer(shot.source, shot.ability), cost)),
                    payment_work: true,
                    order: AdmissionOrder::PaymentFirst,
                },
                &mut work,
            );
            let spent = allowance - work;
            if OBSERVE {
                stats.weapon_budget_units += spent as u64;
                stats.weapon_recheck_units += spent as u64;
            }
            recheck_frame -= spent;
            recheck_remaining -= spent;
            match allowed {
                AdmissionResult::Allowed => {}
                AdmissionResult::InsufficientFunds | AdmissionResult::ConditionDenied => {
                    continue;
                }
                AdmissionResult::WorkLimit => {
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
            let accepted = match shot.target {
                ForceTarget::Entity(_) | ForceTarget::HostileEntity(_) => self
                    .dispatch_ability_effects_result::<TRACE>(
                        shot.ability,
                        event,
                        shot.firepower,
                        frame_derived,
                        fused,
                    ),
                ForceTarget::Cell(cell) => self.dispatch_ground_weapon_result::<TRACE>(
                    shot.source,
                    cell,
                    shot.ability,
                    shot.firepower,
                    frame_derived,
                    fused,
                ),
            };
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
            ForceTarget::Cell(_) => None,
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
