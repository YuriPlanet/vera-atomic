// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Drain event roots and dispatch derived work in deterministic order.

use super::*;

impl Sim {
    #[cfg(test)]
    pub(crate) fn dispatch_ground_weapon(
        &mut self,
        shooter: SlotHandle,
        cell: CellCoord,
        ability: AbilityId,
        firepower: i64,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) -> bool {
        self.dispatch_ground_weapon_result::<false>(
            shooter,
            cell,
            ability,
            firepower,
            frame_derived,
            fused,
        )
        .unwrap_or(false)
    }

    /// `Ok(false)` is an empty ground effect; `Err` is a rejected bucket.
    pub(crate) fn dispatch_ground_weapon_result<const TRACE: bool>(
        &mut self,
        shooter: SlotHandle,
        cell: CellCoord,
        ability: AbilityId,
        firepower: i64,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) -> Result<bool, ()> {
        let Some(house) = self.owner_slot(shooter) else {
            return Err(());
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: Some(house),
            target: None,
            target_cell: Some(cell),
            depth: 0,
            sequence_parent: None,
        };
        self.dispatch_ability_effects_result::<TRACE>(
            ability,
            event,
            firepower,
            frame_derived,
            fused,
        )
    }

    pub(crate) fn drain<const TRACE: bool>(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.drain_root::<TRACE>(root, elapsed, frame_derived, frame_fused, false);
    }

    pub(crate) fn drain_immediate<const TRACE: bool>(
        &mut self,
        root: Event,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.drain_root::<TRACE>(root, &[], frame_derived, frame_fused, true);
    }

    fn drain_root<const TRACE: bool>(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        settle_hits: bool,
    ) {
        // A sequence is a barrier for this root's writes, not for hits accepted
        // by earlier roots which are still waiting for the normal frame phase.
        let pending_before = self.damage.pending.len();
        let chains_before = self.damage.chains.len();
        self.drain_chain::<TRACE>(
            root,
            elapsed,
            frame_derived,
            frame_fused,
            &mut ChainProgress::default(),
        );
        if settle_hits || !self.sequences.is_empty() {
            self.settle_own_hits::<TRACE>(
                pending_before,
                chains_before,
                None,
                frame_derived,
                frame_fused,
            );
        }
    }

    /// Submit a selected ability through the same bucket as an event's effects.
    /// Callers bind the source and target once, before action arbitration.
    pub(crate) fn dispatch_ability_effects_result<const TRACE: bool>(
        &mut self,
        ability: AbilityId,
        event: Event,
        firepower: i64,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> Result<bool, ()> {
        let weapon_diagnostics = self.weapon_diagnostics().len();
        let event_diagnostics = self.diagnostics.len();
        let accepted = self.dispatch_ability_effect_list::<TRACE>(
            ability,
            event,
            Some(firepower),
            false,
            frame_derived,
            frame_fused,
        );
        if !accepted
            && (*frame_fused
                || weapon_diagnostics != self.weapon_diagnostics().len()
                || event_diagnostics != self.diagnostics.len())
        {
            Err(())
        } else {
            Ok(accepted)
        }
    }

    pub(crate) fn dispatch_eject_effects<const TRACE: bool>(
        &mut self,
        ability: AbilityId,
        event: Event,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> bool {
        self.dispatch_ability_effect_list::<TRACE>(
            ability,
            event,
            None,
            true,
            frame_derived,
            frame_fused,
        )
    }

    fn dispatch_ability_effect_list<const TRACE: bool>(
        &mut self,
        ability: AbilityId,
        event: Event,
        firepower: Option<i64>,
        eject: bool,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> bool {
        let context = if TRACE {
            self.trace_open_bucket(event, true)
        } else {
            RuleTraceContext::default()
        };
        let source = event.source.expect("ability source is bound");
        let pending_before = self.damage.pending.len();
        let chains_before = self.damage.chains.len();
        let mut writes = std::mem::take(&mut self.event_writes);
        let mut queue = std::mem::take(&mut self.chain);
        let mut budget = self.write_budget();
        let mut lanes = Vec::new();
        let mut chain = ChainProgress::default();
        let origin = EffectOrigin::Ability(ability, source);
        let def = &self.rules.abilities[ability.0 as usize];
        let requested = if eject {
            &def.eject_effect
        } else {
            &def.effects
        };
        let result = self
            .collect_effect_list(
                event,
                origin,
                requested,
                &mut writes.leaves,
                &mut lanes,
                &mut budget.effects,
            )
            .and_then(|()| self.collect_leaves(event, &mut writes, &mut budget));
        let ground = !eject && event.target.is_none() && event.target_cell.is_some();
        let ground_impact = ground && result.is_ok() && budget.ground_impact;
        self.save_write_budget(budget);
        let mut no_effect = false;
        let accepted = result.and_then(|()| {
            if !eject && let Some(cost) = self.rules.abilities[ability.0 as usize].cost {
                let Some(payer) = self.resolve_ability_payer(source, ability) else {
                    no_effect = true;
                    return Ok(false);
                };
                let debit = PendingWrite::ability_debit(
                    event,
                    origin,
                    payer.target(),
                    cost.counter,
                    cost.amount,
                );
                if !self.attach_ability_debit(
                    event,
                    &mut writes,
                    &mut lanes,
                    debit,
                    ground_impact,
                    (chain.status.derived, *frame_derived),
                )? {
                    no_effect = true;
                    return Ok(false);
                }
            }
            self.commit_bucket::<TRACE>(
                EventContext { event, firepower },
                &mut writes,
                lanes,
                &mut queue,
                &mut chain,
                frame_derived,
            )
        });
        let weapon_committed = ground_impact || !writes.pending.is_empty();
        writes.clear();
        self.event_writes = writes;
        let immediate = match accepted {
            Ok(committed) if !no_effect => {
                if eject {
                    committed
                } else {
                    weapon_committed
                }
            }
            Ok(_) => false,
            Err(error) => {
                self.fail_bucket::<TRACE>(error, &mut chain, frame_fused);
                self.chain = queue;
                if TRACE {
                    self.trace_context(context);
                }
                return false;
            }
        };
        self.drain_queue::<TRACE>(&mut queue, &[], frame_derived, frame_fused, &mut chain);
        queue.clear();
        self.chain = queue;
        let staged = self.settle_after_root::<TRACE>(
            pending_before,
            chains_before,
            chain.token,
            frame_derived,
            frame_fused,
        );
        if TRACE {
            self.trace_context(context);
        }
        immediate || staged
    }

    pub(super) fn settle_after_root<const TRACE: bool>(
        &mut self,
        pending_before: usize,
        chains_before: usize,
        action_token: Option<usize>,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> bool {
        if self.sequences.is_empty() {
            return false;
        }
        self.settle_own_hits::<TRACE>(
            pending_before,
            chains_before,
            action_token,
            frame_derived,
            frame_fused,
        )
    }

    pub(super) fn settle_own_hits<const TRACE: bool>(
        &mut self,
        pending_before: usize,
        chains_before: usize,
        action_token: Option<usize>,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> bool {
        self.damage
            .root_hits
            .extend(self.damage.pending.drain(pending_before..));
        std::mem::swap(&mut self.damage.pending, &mut self.damage.root_hits);
        let staged = self.settle_root_effects::<TRACE>(frame_derived, frame_fused, action_token);
        debug_assert!(self.damage.pending.is_empty());
        std::mem::swap(&mut self.damage.pending, &mut self.damage.root_hits);
        self.damage.chains.truncate(chains_before);
        staged
    }
    pub(crate) fn drain_chain<const TRACE: bool>(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        let mut queue = std::mem::take(&mut self.chain);
        queue.push(root);
        self.drain_queue::<TRACE>(&mut queue, elapsed, frame_derived, frame_fused, chain);
        queue.clear();
        self.chain = queue;
    }
    pub(super) fn drain_queue<const TRACE: bool>(
        &mut self,
        queue: &mut Vec<Event>,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        let mut writes = std::mem::take(&mut self.event_writes);
        let mut cursor = 0;
        while cursor < queue.len() && !*frame_fused && !chain.status.stopped {
            let event = queue[cursor];
            cursor += 1;
            if event
                .entity()
                .is_some_and(|entity| !self.is_alive_slot(entity))
            {
                continue;
            }
            if event.bucket == Some(Bucket::CellContact)
                && event
                    .source
                    .is_none_or(|source| !self.is_alive_slot(source))
            {
                continue;
            }
            let context = if TRACE {
                self.trace_open_bucket(
                    event,
                    event.bucket.is_some() || cursor != 1 || elapsed.is_empty(),
                )
            } else {
                RuleTraceContext::default()
            };
            writes.clear();
            let mut lanes = Vec::new();
            let mut budget = self.write_budget();
            let collected = (|| {
                let damage_responses = match (event.bucket, event.entity()) {
                    (Some(Bucket::Damage(phase)), Some(entity)) if phase != Phase::PostDeal => self
                        .entities
                        .statuses
                        .responses(&self.rules, entity, phase, &mut budget.effects)
                        .map_err(|id| (EffectOrigin::Event(id), DiagnosticKind::EffectWorkLimit))?,
                    _ => Vec::new(),
                };
                if matches!(
                    event.bucket,
                    Some(Bucket::Damage(
                        Phase::PreArmor | Phase::PreTake | Phase::PreFatal
                    ))
                ) {
                    let mut derived =
                        DerivedBudget::new(event.depth, chain.status.derived, *frame_derived);
                    self.prepare_damage_stages::<TRACE>(
                        event,
                        &damage_responses,
                        &mut writes,
                        &mut budget,
                        &mut derived,
                    )?;
                    chain.status.derived += derived.reserved;
                    *frame_derived += derived.reserved;
                    self.commit_damage_stages::<TRACE>(
                        &mut writes,
                        self.event_context(event),
                        queue,
                        chain,
                    );
                }
                self.event_writes::<TRACE>(
                    event,
                    elapsed,
                    &damage_responses,
                    &mut writes,
                    &mut lanes,
                    &mut budget,
                )
            })();
            self.save_write_budget(budget);
            let result = collected.and_then(|()| {
                self.commit_bucket::<TRACE>(
                    self.event_context(event),
                    &mut writes,
                    lanes,
                    queue,
                    chain,
                    frame_derived,
                )
            });
            if let Err(error) = result {
                self.fail_bucket::<TRACE>(error, chain, frame_fused);
            }
            if TRACE {
                self.trace_context(context);
            }
        }
        writes.clear();
        self.event_writes = writes;
        if let Some(token) = chain.token {
            self.damage.chains[token] = chain.status;
        }
    }

    pub(crate) fn drain_due_events<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let mut elapsed = std::mem::take(&mut self.elapsed_timers);
        self.cooldowns.expire(self.frame);
        self.timers.take_due(self.frame, &mut elapsed);
        for occurrences in elapsed.chunk_by(|first, next| first.target == next.target) {
            if *frame_fused {
                break;
            }
            let root = Event {
                bucket: None,
                subject: occurrences[0].target.subject(),
                source: None,
                caster_house: None,
                target: None,
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            };
            if root
                .entity()
                .is_some_and(|entity| !self.is_alive_slot(entity))
            {
                continue;
            }
            for occurrence in occurrences {
                if let TimerKind::Signal(id) = occurrence.kind {
                    self.timers.record_dispatch(occurrence.target, id);
                }
            }
            self.drain::<TRACE>(root, occurrences, frame_derived, frame_fused);
        }
        elapsed.clear();
        self.elapsed_timers = elapsed;
    }

    pub(crate) fn dispatch_tile_signal<const TRACE: bool>(
        &mut self,
        target: SlotHandle,
        source: Option<SlotHandle>,
        caster_house: Option<HouseId>,
        signal: EventId,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let Some(template) = self.template_slot(target) else {
            return;
        };
        if !self.event_rules.accepts_signal(None, signal)
            && !self.event_rules.accepts_signal(Some(template), signal)
        {
            return;
        }
        self.timers
            .record_dispatch(TimerTarget::Entity(target), signal);
        self.drain::<TRACE>(
            Event {
                bucket: Some(Bucket::TilePulse(signal)),
                subject: SlotTarget::Entity(target),
                source,
                caster_house,
                target: Some(target),
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            },
            &[],
            frame_derived,
            frame_fused,
        );
    }
}
