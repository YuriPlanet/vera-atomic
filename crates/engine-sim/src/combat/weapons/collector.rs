// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Snapshot-only automatic target selection with ordered, budget-preserving collection.
use super::*;
use crate::operations::{AdmissionOrder, OperationAdmission};
use std::sync::mpsc::{self, Receiver, SyncSender};

#[cfg(test)]
#[path = "collector_cache_tests.rs"]
mod cache_tests;

struct ResultItem {
    selected: Result<WeaponSelection, ()>,
    spent: usize,
    candidates: u64,
}

struct Crew {
    jobs: Vec<SyncSender<SlotHandle>>,
    results: Vec<Receiver<ResultItem>>,
}

struct Collected<'a> {
    shots: &'a mut Vec<FireIntent>,
    observations: &'a mut Vec<(SlotHandle, Option<SlotHandle>)>,
    expired: &'a mut Vec<SlotHandle>,
    diagnostics: &'a mut Vec<WeaponDiagnostic>,
    stats: &'a mut crate::FrameStats,
    cursor: Option<u32>,
    remaining: usize,
    reserved: usize,
    exhausted: bool,
}

impl Sim {
    pub(super) fn collect_weapons<const TRACE: bool, const OBSERVE: bool>(
        &self,
        shots: &mut Vec<FireIntent>,
        observations: &mut Vec<(SlotHandle, Option<SlotHandle>)>,
        expired: &mut Vec<SlotHandle>,
        diagnostics: &mut Vec<WeaponDiagnostic>,
        stats: &mut crate::FrameStats,
    ) -> (Option<u32>, usize) {
        let mut output = Collected {
            shots,
            observations,
            expired,
            diagnostics,
            stats,
            cursor: self.weapons.cursor,
            remaining: PER_FRAME,
            reserved: 0,
            exhausted: false,
        };
        let workers = self
            .weapons
            .selection_workers
            .min(self.weapons.active_count);
        if TRACE || workers < 2 {
            self.collect_weapon_order::<TRACE, OBSERVE>(&mut output, None);
        } else {
            std::thread::scope(|scope| {
                let mut jobs = Vec::with_capacity(workers);
                let mut results = Vec::with_capacity(workers);
                for _ in 0..workers {
                    let (send, receive) = mpsc::sync_channel::<SlotHandle>(1);
                    let (done, result) = mpsc::sync_channel::<ResultItem>(1);
                    jobs.push(send);
                    results.push(result);
                    scope.spawn(move || {
                        while let Ok(shooter) = receive.recv() {
                            let mut work = PER_SHOOTER;
                            let mut local = crate::FrameStats::default();
                            let selected = self
                                .select_weapon::<false, OBSERVE>(shooter, &mut work, &mut local);
                            let result = ResultItem {
                                selected,
                                spent: PER_SHOOTER - work,
                                candidates: local.weapon_candidates,
                            };
                            if done.send(result).is_err() {
                                break;
                            }
                        }
                    });
                }
                let crew = Crew { jobs, results };
                self.collect_weapon_order::<TRACE, OBSERVE>(&mut output, Some(&crew));
                drop(crew);
            });
        }
        (output.cursor, output.remaining + output.reserved)
    }

    fn collect_weapon_order<const TRACE: bool, const OBSERVE: bool>(
        &self,
        output: &mut Collected<'_>,
        crew: Option<&Crew>,
    ) {
        let start = self.weapons.cursor.map_or(0, |slot| slot as usize + 1);
        let active = &self.weapons.active;
        let mut slots = active
            .iter_from(start)
            .chain(active.iter_from(0).take_while(|&slot| slot < start))
            .peekable();
        while let Some(slot) = slots.next() {
            let shooter = SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            };
            if self.weapons.interrupted.get(shooter.slot) == Some(&shooter.generation) {
                continue;
            }
            if output.remaining == 0 {
                output.diagnostics.push(WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                break;
            }
            let forced = self.entities.force_attack.get(shooter.slot).copied();
            if let Some(crew) =
                crew.filter(|_| forced.is_none() && output.remaining >= 2 * PER_SHOOTER)
            {
                // Reserve a full worst-case allowance for every task. Therefore
                // each receives exactly the budget its serial visit would see.
                // Smaller tails and forced orders use the original serial path.
                let limit = crew.jobs.len().min(output.remaining / (3 * PER_SHOOTER));
                let mut group = [shooter; 8];
                let mut count = 1;
                while count < limit {
                    let Some(&slot) = slots.peek() else { break };
                    let next = SlotHandle {
                        slot: slot as u32,
                        generation: self.entities.generations[slot],
                    };
                    if self.weapons.interrupted.get(next.slot) == Some(&next.generation) {
                        slots.next();
                        continue;
                    }
                    if self.entities.force_attack.get(next.slot).is_some() {
                        break;
                    }
                    slots.next();
                    group[count] = next;
                    count += 1;
                }
                if count > 1 {
                    for (index, shooter) in group[..count].iter().copied().enumerate() {
                        crew.jobs[index]
                            .send(shooter)
                            .expect("weapon worker stopped");
                    }
                    if OBSERVE {
                        output.stats.weapon_selection_parallel_batches += 1;
                        output.stats.weapon_selection_parallel_shooters += count as u64;
                        output.stats.weapon_selection_peak_workers =
                            output.stats.weapon_selection_peak_workers.max(count as u64);
                    }
                    for (index, shooter) in group[..count].iter().copied().enumerate() {
                        let result = crew.results[index].recv().expect("weapon worker stopped");
                        if OBSERVE {
                            output.stats.weapon_candidates += result.candidates;
                        }
                        let initial_shots = output.shots.len();
                        self.collect_result::<OBSERVE>(
                            shooter,
                            None,
                            result.selected,
                            result.spent,
                            output,
                        );
                        self.reserve_weapon_rechecks::<OBSERVE>(initial_shots, output);
                        if output.exhausted {
                            break;
                        }
                    }
                    if output.exhausted {
                        break;
                    }
                    continue;
                }
            }
            let initial_shots = output.shots.len();
            let allowance = output.remaining.min(PER_SHOOTER);
            let mut work = allowance;
            let selected = match forced {
                Some(target) => {
                    match self.ordered_attack_target_valid(shooter, target, &mut work) {
                        Ok(false) => {
                            output.expired.push(shooter);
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
                        Ok(true) => self
                            .select_forced_weapon::<TRACE>(shooter, target, &mut work, output.shots)
                            .map(|selection| WeaponSelection {
                                shot: match selection {
                                    ForcedSelection::Ready(shot) => shot,
                                    ForcedSelection::Disabled => None,
                                },
                                threat: None,
                            }),
                        Err(()) => Err(()),
                    }
                }
                None => self.select_weapon::<TRACE, OBSERVE>(shooter, &mut work, output.stats),
            };
            self.collect_result::<OBSERVE>(shooter, forced, selected, allowance - work, output);
            self.reserve_weapon_rechecks::<OBSERVE>(initial_shots, output);
            if output.exhausted {
                break;
            }
        }
    }

    fn collect_result<const OBSERVE: bool>(
        &self,
        shooter: SlotHandle,
        forced: Option<ForceTarget>,
        selected: Result<WeaponSelection, ()>,
        spent: usize,
        output: &mut Collected<'_>,
    ) {
        if OBSERVE {
            output.stats.weapon_budget_units += spent as u64;
        }
        output.remaining -= spent;
        output.cursor = Some(shooter.slot);
        match selected {
            Ok(selection) => {
                if forced.is_none() && self.combat_move_enabled(shooter) {
                    output.observations.push((shooter, selection.threat));
                }
                if let Some(shot) = selection.shot {
                    output.shots.push(shot);
                }
            }
            Err(()) => output.diagnostics.push(WeaponDiagnostic {
                entity: self.registry.id(shooter),
                kind: if output.remaining == 0 {
                    WeaponDiagnosticKind::FrameBudget
                } else {
                    WeaponDiagnosticKind::ShooterBudget
                },
            }),
        }
    }
    fn reserve_weapon_rechecks<const OBSERVE: bool>(
        &self,
        start: usize,
        output: &mut Collected<'_>,
    ) {
        for index in start..output.shots.len() {
            let shot = output.shots[index];
            let allowance = output.remaining.min(PER_SHOOTER);
            let mut budget = allowance;
            self.preview_weapon_recheck(shot, &mut budget);
            let spent = allowance - budget;
            output.remaining -= spent;
            if OBSERVE {
                output.stats.weapon_budget_units += spent as u64;
            }
            if output.remaining < spent || spent == 0 {
                output.shots.truncate(index);
                output.exhausted = true;
                output.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shot.source),
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                output.diagnostics.push(WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                return;
            }
            output.remaining -= spent;
            output.reserved += spent;
        }
    }

    // Charge a bounded read-only preview and reserve the work it actually used.
    // Commit repeats every dynamic check because earlier intents can change state.
    fn preview_weapon_recheck(&self, shot: FireIntent, budget: &mut usize) {
        if !self.template_slot(shot.source).is_some_and(|template| {
            self.rules.templates()[template.0 as usize]
                .abilities
                .get(shot.priority as usize)
                .copied()
                == Some(shot.ability)
        }) {
            return;
        }
        if self.ability_in_flight_bounded(shot.source, shot.ability, budget) != Ok(false) {
            return;
        }
        let target = match shot.target {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => Some(target),
            ForceTarget::Cell(_) => None,
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shot.source),
            source: Some(shot.source),
            caster_house: Some(shot.source_owner),
            target,
            target_cell: match shot.target {
                ForceTarget::Cell(cell) => Some(cell),
                _ => None,
            },
            depth: 0,
            sequence_parent: None,
        };
        if self.weapon_is_immediate(shot.source, shot.ability) {
            let ability = &self.rules.abilities[shot.ability.0 as usize];
            self.check_operation_admission(
                OperationAdmission {
                    ability: shot.ability,
                    event,
                    payment: ability
                        .cost
                        .map(|cost| (self.resolve_ability_payer(shot.source, shot.ability), cost)),
                    payment_work: true,
                    order: AdmissionOrder::PaymentFirst,
                },
                budget,
            );
        } else {
            let trigger = crate::operation_store::WeaponTrigger {
                shooter: shot.source,
                target: shot.target,
                target_owner: shot.target_owner,
                automatic: shot.automatic,
            };
            if self.validate_mounted_weapon_trigger(
                trigger,
                shot.ability,
                shot.source_owner,
                budget,
            ) == Ok(true)
            {
                let _ = self.weapon_trigger_start_allowed(
                    trigger,
                    shot.ability,
                    shot.source_owner,
                    budget,
                );
            }
        }
    }
}
