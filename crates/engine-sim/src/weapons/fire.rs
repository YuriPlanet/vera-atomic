// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::operations::{AdmissionOrder, AdmissionResult, OperationAdmission};

impl Sim {
    pub(crate) fn auto_weapons<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.weapons.active_count == 0 {
            return;
        }
        let start = self.weapons.cursor.map_or(0, |slot| slot as usize + 1);
        let mut remaining = PER_FRAME;
        let mut shots = std::mem::take(&mut self.weapons.shots);
        let mut observations = std::mem::take(&mut self.weapons.observations);
        let mut expired_orders = std::mem::take(&mut self.weapons.expired_orders);
        let mut cancelled_bursts = Vec::new();
        let active = &self.weapons.active;
        for slot in active
            .iter_from(start)
            .chain(active.iter_from(0).take_while(|&slot| slot < start))
        {
            let slot = slot as u32;
            let shooter = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if remaining == 0 {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                break;
            }
            let allowance = remaining.min(PER_SHOOTER);
            let mut work = allowance;
            let forced = self.entities.force_attack.get(shooter.slot).copied();
            let burst = self.weapons.bursts.get(slot).copied();
            let selected = match (burst, forced) {
                (Some(burst), _)
                    if !self.ordered_attack_target_valid(shooter, burst.target)
                        || self.owner_slot(shooter) != Some(burst.source_owner)
                        || match burst.target {
                            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                                self.owner_slot(target) != burst.target_owner
                            }
                            ForceTarget::Cell(_) => false,
                        } =>
                {
                    cancelled_bursts.push(shooter);
                    Ok(WeaponSelection {
                        shot: None,
                        threat: None,
                    })
                }
                (Some(burst), _) if burst.next_due > self.frame => Ok(WeaponSelection {
                    shot: None,
                    threat: match burst.target {
                        ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                            Some(target)
                        }
                        ForceTarget::Cell(_) => None,
                    },
                }),
                (Some(burst), _) => {
                    let previous_shots = shots.len();
                    let result = self.select_forced_weapon::<TRACE>(
                        shooter,
                        burst.target,
                        &mut work,
                        &mut shots,
                        Some((burst.weapon_index, burst.automatic)),
                    );
                    match result {
                        Ok(ForcedSelection::Ready(None)) if shots.len() == previous_shots => {
                            cancelled_bursts.push(shooter);
                            if burst.automatic && forced.is_none() {
                                self.select_weapon::<TRACE>(shooter, &mut work)
                            } else {
                                Ok(WeaponSelection {
                                    shot: None,
                                    threat: None,
                                })
                            }
                        }
                        Ok(selection) => Ok(WeaponSelection {
                            shot: match selection {
                                ForcedSelection::Ready(shot) => shot,
                                ForcedSelection::Disabled => None,
                            },
                            threat: match burst.target {
                                ForceTarget::Entity(target)
                                | ForceTarget::HostileEntity(target) => Some(target),
                                ForceTarget::Cell(_) => None,
                            },
                        }),
                        Err(()) => Err(()),
                    }
                }
                (None, Some(target)) if !self.ordered_attack_target_valid(shooter, target) => {
                    expired_orders.push(shooter);
                    if TRACE {
                        self.trace_weapon(
                            self.registry.id(shooter),
                            None,
                            None,
                            TraceWeaponOutcome::NoTarget,
                        );
                    }
                    Ok(WeaponSelection {
                        shot: None,
                        threat: None,
                    })
                }
                (None, Some(target)) => self
                    .select_forced_weapon::<TRACE>(shooter, target, &mut work, &mut shots, None)
                    .map(|selection| WeaponSelection {
                        shot: match selection {
                            ForcedSelection::Ready(shot) => shot,
                            ForcedSelection::Disabled => None,
                        },
                        threat: None,
                    }),
                (None, None) => self.select_weapon::<TRACE>(shooter, &mut work),
            };
            remaining -= allowance - work;
            self.weapons.cursor = Some(slot);
            match selected {
                Ok(selection) => {
                    if forced.is_none() && self.combat_move_enabled(shooter) {
                        observations.push((shooter, selection.threat));
                    }
                    if let Some(shot) = selection.shot {
                        shots.push(shot);
                    }
                }
                Err(()) => {
                    // Ground intents already appended are a fully checked
                    // priority prefix; only this and later slots are unknown.
                    self.weapons.diagnostics.push(WeaponDiagnostic {
                        entity: self.registry.id(shooter),
                        kind: if remaining == 0 {
                            WeaponDiagnosticKind::FrameBudget
                        } else {
                            WeaponDiagnosticKind::ShooterBudget
                        },
                    });
                }
            }
        }
        for (shooter, target) in observations.drain(..) {
            self.combat_move_observe(shooter, target);
        }
        self.weapons.observations = observations;
        for shooter in expired_orders.drain(..) {
            self.clear_force_attack(shooter);
        }
        self.weapons.expired_orders = expired_orders;
        for shooter in cancelled_bursts {
            self.weapons.bursts.remove(shooter.slot);
        }
        // Arbitrate in stable entity order after all decisions use the same snapshot.
        shots.sort_unstable_by_key(|shot| (shot.source, shot.weapon_index));
        let mut finished_shooter = None;
        // Selection can exhaust its budget after earlier intents were chosen.
        // Keep rechecks bounded independently so those intents are not starved.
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
            let allowed = self.check_operation_admission(
                OperationAdmission {
                    ability: shot.ability,
                    event,
                    payment: ability
                        .cost
                        .map(|cost| (self.resolve_ability_payer(shot.source, shot.ability), cost)),
                    payment_work: true,
                    order: AdmissionOrder::PaymentFirst,
                },
                &mut work,
            );
            let spent = allowance - work;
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
            let observation = self.presentation.as_ref().map(|_| {
                let source_template = self.entities.templates[shot.source.slot as usize];
                let weapon_slot = self.rules.templates()[source_template.0 as usize].weapon_slots
                    [shot.weapon_index as usize];
                PresentationEvent::WeaponFired {
                    source: self.registry.id(shot.source).expect("validated shooter"),
                    source_template,
                    weapon_slot,
                    weapon_index: shot.weapon_index,
                    ability: shot.ability,
                    source_pose,
                    facing: self
                        .facing_slot(shot.source)
                        .expect("validated shooter facing"),
                    target: target
                        .map(|target| self.registry.id(target).expect("validated target")),
                    aim,
                }
            });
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
                Ok(false) => {
                    self.weapons.bursts.remove(shot.source.slot);
                    false
                }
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
            if accepted && let Some(observation) = observation {
                self.record_presentation(observation);
            }
            if accepted && self.is_alive_slot(shot.source) {
                let slot = &self.rules.weapon_slots[self.rules.templates()
                    [self.entities.templates[shot.source.slot as usize].0 as usize]
                    .weapon_slots[shot.weapon_index as usize]
                    .0 as usize];
                let old_burst = self.weapons.bursts.get(shot.source.slot).copied();
                let remaining = old_burst.map_or(slot.burst.saturating_sub(1), |burst| {
                    burst.remaining.saturating_sub(1)
                });
                let delay = if remaining > 0 {
                    u64::from(slot.burst_delay)
                } else {
                    shot.cooldown
                };
                if remaining > 0 {
                    self.weapons.bursts.insert(
                        shot.source.slot,
                        Burst {
                            target: shot.target,
                            source_owner: shot.source_owner,
                            target_owner: shot.target_owner,
                            weapon_index: shot.weapon_index,
                            remaining,
                            next_due: self.frame.saturating_add(delay),
                            automatic: shot.automatic,
                        },
                    );
                } else {
                    self.weapons.bursts.remove(shot.source.slot);
                }
                self.set_weapon_cooldown(
                    shot.source,
                    shot.weapon_index,
                    self.frame.saturating_add(delay),
                );
                let template = self.entities.templates[shot.source.slot as usize];
                if self.event_rules.accepts_fire(template) {
                    self.drain::<TRACE>(
                        Event {
                            bucket: Some(events::Bucket::Fire),
                            target_cell: match shot.target {
                                ForceTarget::Cell(cell) => Some(cell),
                                _ => None,
                            },
                            ..event
                        },
                        &[],
                        frame_derived,
                        fused,
                    );
                }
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
            DiagnosticKind::SplashWorkLimit => WeaponDiagnosticKind::SplashWorkLimit,
            reason => WeaponDiagnosticKind::EffectRejected(reason),
        };
        self.weapons.diagnostics.push(WeaponDiagnostic {
            entity: self.registry.id(source),
            kind,
        });
    }
}
