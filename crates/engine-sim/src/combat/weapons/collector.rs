// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Snapshot-only automatic target selection with ordered, budget-preserving collection.
use super::*;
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
    observations: &'a mut Vec<WeaponObservation>,
    expired: &'a mut Vec<SlotHandle>,
    diagnostics: &'a mut Vec<WeaponDiagnostic>,
    engaged: &'a mut DenseSparseSet<u32>,
    stats: &'a mut crate::FrameStats,
    cursor: Option<u32>,
    remaining: usize,
}

impl Sim {
    pub(super) fn collect_weapons<const TRACE: bool, const OBSERVE: bool>(
        &self,
        shots: &mut Vec<FireIntent>,
        observations: &mut Vec<WeaponObservation>,
        expired: &mut Vec<SlotHandle>,
        diagnostics: &mut Vec<WeaponDiagnostic>,
        engaged: &mut DenseSparseSet<u32>,
        stats: &mut crate::FrameStats,
    ) -> Option<u32> {
        let mut output = Collected {
            shots,
            observations,
            expired,
            diagnostics,
            engaged,
            stats,
            cursor: self.weapons.cursor,
            remaining: PER_FRAME,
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
        output.cursor
    }

    // A through-flight may execute its assigned attack, never acquire
    // another target. Dropped cargo remains inert even with a saved order.
    fn delivery_blocks_fire(&self, entity: SlotHandle) -> bool {
        self.on_exit_track(entity)
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| {
                    body.resume_on_landing
                        || (body.waypoints().is_some_and(|w| w.pass.is_some())
                            && self.entities.force_attack.get(entity.slot).is_none())
                })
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
            if !self.service_weapon_ready(shooter, &mut output.remaining)
                || self.is_attachment(shooter)
                || self.delivery_blocks_fire(shooter)
                || (!self.is_spatial(shooter) && !self.port_ready(shooter))
                || self.weapons.interrupted.get(shooter.slot) == Some(&shooter.generation)
            {
                continue;
            }
            if output.remaining == 0 {
                output.diagnostics.push(WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                break;
            }
            let forced = self.weapon_order(shooter);
            if forced.is_none() && self.weapons.first_scan.get(shooter).is_some() {
                continue;
            }
            if let Some(crew) =
                crew.filter(|_| forced.is_none() && output.remaining >= 2 * PER_SHOOTER)
            {
                // Reserve a full worst-case allowance for every task. Therefore
                // each receives exactly the budget its serial visit would see.
                // Smaller tails and forced orders use the original serial path.
                let limit = crew.jobs.len().min(output.remaining / PER_SHOOTER);
                let mut group = [shooter; 8];
                let mut count = 1;
                while count < limit {
                    let Some(&slot) = slots.peek() else { break };
                    let next = SlotHandle {
                        slot: slot as u32,
                        generation: self.entities.generations[slot],
                    };
                    if self
                        .entities
                        .vector_bodies
                        .get(next.slot)
                        .is_some_and(|body| body.service.is_some())
                    {
                        break;
                    }
                    if self.is_attachment(next)
                        || self.delivery_blocks_fire(next)
                        || (!self.is_spatial(next) && !self.port_ready(next))
                        || self.weapons.interrupted.get(next.slot) == Some(&next.generation)
                    {
                        slots.next();
                        continue;
                    }
                    if self.weapon_order(next).is_some() {
                        break;
                    }
                    slots.next();
                    if self.weapons.first_scan.get(next).is_some() {
                        continue;
                    }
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
                        self.collect_result::<OBSERVE>(
                            shooter,
                            None,
                            result.selected,
                            result.spent,
                            output,
                        );
                    }
                    continue;
                }
            }
            let allowance = output.remaining.min(PER_SHOOTER);
            let mut work = allowance;
            let inherited = forced.is_some() && !self.is_spatial(shooter);
            let mut effective_forced = forced;
            let selected = match forced {
                Some(target) => {
                    let before = output.shots.len();
                    match self.ordered_attack_target_valid(shooter, target, &mut work) {
                        Ok(false) if inherited => {
                            effective_forced = None;
                            self.select_weapon::<TRACE, OBSERVE>(shooter, &mut work, output.stats)
                        }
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
                        Ok(true) => {
                            let selected = self
                                .select_forced_weapon::<TRACE>(
                                    shooter,
                                    target,
                                    &mut work,
                                    output.shots,
                                )
                                .map(|selection| match selection {
                                    ForcedSelection::Ready(shot) => shot,
                                    ForcedSelection::Disabled => None,
                                });
                            let queued = output.shots.len() > before;
                            if inherited && !queued && matches!(selected, Ok(None)) {
                                // The root order is a preference for same-owner
                                // passengers, never their own order. If it cannot
                                // apply to this shooter's weapon, select
                                // independently without disturbing the root.
                                effective_forced = None;
                                self.select_weapon::<TRACE, OBSERVE>(
                                    shooter,
                                    &mut work,
                                    output.stats,
                                )
                            } else {
                                selected.map(|shot| WeaponSelection { shot, threat: None })
                            }
                        }
                        Err(()) => Err(()),
                    }
                }
                None => self.select_weapon::<TRACE, OBSERVE>(shooter, &mut work, output.stats),
            };
            self.collect_result::<OBSERVE>(
                shooter,
                effective_forced,
                selected,
                allowance - work,
                output,
            );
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
        let mut spent = spent;
        let result = selected.and_then(|selection| {
            let mut weapon_engaged = selection.shot.is_some();
            if forced.is_none() && self.combat_move_enabled(shooter) {
                output
                    .observations
                    .push(WeaponObservation::Threat(shooter, selection.threat));
            }
            if let Some(shot) = selection.shot {
                output.shots.push(shot);
            }
            // Ground shots are already queued by select_forced_weapon. Any
            // new shot takes precedence over tracking the previous contact.
            if output
                .shots
                .last()
                .is_some_and(|shot| shot.source == shooter)
            {
                // Forced stage weapons queue their shot directly instead of
                // returning it; the queued round still proves engagement.
                output.engaged.insert(shooter.slot, shooter.generation);
                return Ok(());
            }
            if let Some((ability, trigger)) = self
                .entities
                .aim_axes
                .get(shooter.slot)
                .and_then(|a| a.tracking)
            {
                // Parallel jobs reserve PER_SHOOTER each. Spend only the
                // same job's remainder, in the original collection order.
                let allowance = output.remaining.min(PER_SHOOTER) - spent;
                let mut work = allowance;
                let lock = self.observe_lock(trigger, ability, forced, &mut work);
                spent += allowance - work;
                if matches!(lock, Ok(WeaponObservation::Track(_))) {
                    weapon_engaged = true;
                }
                output.observations.push(lock?);
            }
            if !weapon_engaged {
                let template = self.entities.templates[shooter.slot as usize];
                if self.weapons.observes_engagement(template) {
                    let allowance = output.remaining.min(PER_SHOOTER) - spent;
                    let mut work = allowance;
                    weapon_engaged = self.weapon_engaged_for_shooter(shooter, &mut work)?;
                    spent += allowance - work;
                }
            }
            if weapon_engaged {
                output.engaged.insert(shooter.slot, shooter.generation);
            }
            Ok(())
        });
        if OBSERVE {
            output.stats.weapon_budget_units += spent as u64;
        }
        output.remaining -= spent;
        output.cursor = Some(shooter.slot);
        if result.is_err() {
            output.diagnostics.push(WeaponDiagnostic {
                entity: self.registry.id(shooter),
                kind: if output.remaining == 0 {
                    WeaponDiagnosticKind::FrameBudget
                } else {
                    WeaponDiagnosticKind::ShooterBudget
                },
            });
        }
    }
}
