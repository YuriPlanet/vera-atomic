// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble effects from event subscriptions against a shared pre-state.

use super::*;

impl Sim {
    pub(super) fn collect_effects<const TRACE: bool>(
        &self,
        event: Event,
        indexes: &[usize],
        leaves: &mut Vec<(EffectOrigin, Effect, Event)>,
        lanes: &mut Vec<sequence::Lane>,
        effects_remaining: &mut usize,
        order: Option<i32>,
    ) -> BucketResult {
        'rules: for &index in indexes {
            let rule: &RuleDef = &self.rules.rules()[index];
            if rule.order != order {
                continue;
            }
            let origin = EffectOrigin::Event(EventId(index as u32));
            // An edge consumes the sampled predicate. Requiring it to be
            // true here a second time would discard every falling edge.
            let predicates = if matches!(event.bucket, Some(Bucket::Watch(..))) {
                &[][..]
            } else {
                rule.conditions.as_slice()
            };
            for &condition in predicates {
                match self.target_condition(event, condition, effects_remaining) {
                    Ok(true) => {}
                    Ok(false) => {
                        if TRACE {
                            self.trace_rule(
                                event,
                                EventId(index as u32),
                                order,
                                TraceRuleOutcome::False(condition),
                            );
                        }
                        continue 'rules;
                    }
                    Err(()) => {
                        if TRACE {
                            self.trace_rule(
                                event,
                                EventId(index as u32),
                                order,
                                TraceRuleOutcome::Budget(condition),
                            );
                        }
                        *effects_remaining = 0;
                        return Err((origin, DiagnosticKind::EffectWorkLimit));
                    }
                }
            }
            if TRACE {
                self.trace_rule(
                    event,
                    EventId(index as u32),
                    order,
                    TraceRuleOutcome::Matched,
                );
            }
            self.collect_effect_list(
                event,
                origin,
                &rule.effects,
                leaves,
                lanes,
                effects_remaining,
            )?;
        }
        Ok(())
    }

    pub(super) fn collect_effect_list(
        &self,
        event: Event,
        origin: EffectOrigin,
        requested: &[Effect],
        leaves: &mut Vec<(EffectOrigin, Effect, Event)>,
        lanes: &mut Vec<sequence::Lane>,
        effects_remaining: &mut usize,
    ) -> BucketResult {
        let bound_direct = match origin {
            EffectOrigin::Event(id) => self.rules.rules()[id.0 as usize].order.is_some(),
            EffectOrigin::Ability(..) | EffectOrigin::Cast(..) | EffectOrigin::Retirement => true,
        };
        for &effect in requested {
            if bound_direct && !matches!(effect, Effect::Ref(_)) {
                *effects_remaining = effects_remaining
                    .checked_sub(1)
                    .ok_or((origin, DiagnosticKind::EffectWorkLimit))?;
            }
            match effects::resolve_event(&self.rules, effect, effects_remaining)
                .map_err(|()| (origin, DiagnosticKind::EffectWorkLimit))?
            {
                effects::ResolvedEffect::Leaf(effect) => leaves.push((origin, effect, event)),
                effects::ResolvedEffect::Set(id) => leaves.push((origin, Effect::Ref(id), event)),
                effects::ResolvedEffect::Sequence(id) => {
                    lanes.push(sequence::Lane::new(id, origin, event));
                }
            }
        }
        Ok(())
    }
    pub(super) fn event_writes<const TRACE: bool>(
        &self,
        event: Event,
        elapsed: &[TimerOccurrence],
        damage_responses: &[usize],
        writes: &mut BucketWrites,
        lanes: &mut Vec<sequence::Lane>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let template = event
            .entity()
            .and_then(|entity| self.template_slot(entity))
            .map(|id| &self.event_rules.templates[id.0 as usize]);
        if event.bucket == Some(Bucket::StatusPulse) {
            for occurrence in elapsed {
                let TimerKind::Signal(id) = occurrence.kind else {
                    unreachable!("status pulses select event IDs");
                };
                self.collect_effects::<TRACE>(
                    event,
                    &[id.0 as usize],
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                    None,
                )?;
            }
        } else if let Some(bucket) = event.bucket {
            self.collect_effects::<TRACE>(
                event,
                damage_responses,
                &mut writes.leaves,
                lanes,
                &mut budget.effects,
                None,
            )?;
            let bucket = match bucket {
                Bucket::TilePulse(id) => Bucket::Timer(TimerKind::Signal(id)),
                bucket => bucket,
            };
            if bucket != Bucket::Damage(Phase::PostDeal) {
                self.collect_effects::<TRACE>(
                    event,
                    self.event_rules.global.get(bucket),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                    None,
                )?;
            }
            if let Some(template) = template {
                self.collect_effects::<TRACE>(
                    event,
                    template.get(bucket),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                    None,
                )?;
            }
        } else {
            let buckets = template.unwrap_or(&self.event_rules.global);
            for occurrence in elapsed {
                if TRACE {
                    self.trace_timer(occurrence.kind, occurrence.source, event.depth);
                }
                self.collect_effects::<TRACE>(
                    Event {
                        source: occurrence.source,
                        caster_house: occurrence.caster_house.or_else(|| match occurrence.kind {
                            TimerKind::Periodic(_) => {
                                event.entity().and_then(|entity| self.owner_slot(entity))
                            }
                            _ => None,
                        }),
                        ..event
                    },
                    buckets.get(Bucket::Timer(occurrence.kind)),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                    None,
                )?;
            }
        }
        self.collect_leaves(event, writes, budget)
    }
}
