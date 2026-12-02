// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::events) fn collect_leaves(
        &self,
        _event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        // A Set is a single stage, so flatten its named children before area
        // ordering and before collecting any writes from the shared pre-state.
        if writes
            .leaves
            .iter()
            .any(|(_, op, _)| matches!(op, Effect::Ref(_)))
        {
            let roots = std::mem::take(&mut writes.leaves);
            for (rule, root, event) in roots {
                let mut stack = vec![(root, 0usize)];
                while let Some((op, depth)) = stack.pop() {
                    let Effect::Ref(id) = op else {
                        writes.leaves.push((rule, op, event));
                        continue;
                    };
                    if depth >= effects::MAX_REFERENCE_NODES {
                        return Err((rule, DiagnosticKind::EffectWorkLimit));
                    }
                    spend_effect_work(&mut budget.effects, 1, rule)?;
                    let def = &self.rules.effects[id.0 as usize];
                    if let Some(op) = def.op {
                        stack.push((op, depth + 1));
                    } else {
                        spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                        stack.extend(
                            def.set
                                .iter()
                                .rev()
                                .map(|&child| (Effect::Ref(child), depth + 1)),
                        );
                    }
                }
            }
        }
        // Area queries consume shared frame work. Their order must not follow
        // event IDs, which change when a rule section is renamed. Ordinary
        // leaves run afterwards and retain the existing independent budgets.
        let has_area = writes
            .leaves
            .iter()
            .any(|(_, op, _)| matches!(op, Effect::SearchArea(..)));
        if has_area {
            writes
                .leaves
                .sort_unstable_by_key(|(_, op, event)| match *op {
                    Effect::SearchArea(actor, area, child) => {
                        let actor = match actor {
                            ActorSelector::Self_ => 0,
                            ActorSelector::Source => 1,
                            ActorSelector::Target => 2,
                            _ => unreachable!("invalid area selector rejected at initialization"),
                        };
                        (0, actor, area.0, child.0, event.caster_house, event.source)
                    }
                    _ => (1, 0, 0, 0, event.caster_house, event.source),
                });
        }
        // Complete all area and Set expansion before charging leaf budgets.
        // An unsuccessful query discards this entire buffer and consumes no
        // splash or placement work regardless of child declaration order.
        if has_area {
            for &(rule, effect, event) in &writes.leaves {
                let mut stack = Vec::new();
                let mut next = Some((event, effect, 0usize));
                while let Some((event, effect, depth)) = next.take().or_else(|| stack.pop()) {
                    match effect {
                        Effect::SearchArea(actor, id, child) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            let Some(SlotTarget::Entity(origin)) = self.actor_target(event, actor)
                            else {
                                continue;
                            };
                            let area = self.rules.search_areas[id.0 as usize];
                            let targets = self
                                .search_area_targets(origin, event, area, &mut budget.area)
                                .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?;
                            spend_effect_work(&mut budget.effects, targets.len(), rule)?;
                            for target in targets.into_iter().rev() {
                                stack.push((
                                    Event {
                                        target: Some(target),
                                        ..event
                                    },
                                    Effect::Ref(child),
                                    depth + 1,
                                ));
                            }
                        }
                        Effect::Ref(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            spend_effect_work(&mut budget.effects, 1, rule)?;
                            let def = &self.rules.effects[id.0 as usize];
                            if let Some(op) = def.op {
                                stack.push((event, op, depth + 1));
                            } else {
                                spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                                stack.extend(
                                    def.set
                                        .iter()
                                        .rev()
                                        .map(|&child| (event, Effect::Ref(child), depth + 1)),
                                );
                            }
                        }
                        effect => {
                            writes.expanded.push((rule, effect, event));
                        }
                    }
                }
            }
        }
        let leaves = writes
            .expanded
            .iter()
            .copied()
            .chain(writes.leaves.iter().filter(|_| !has_area).copied());
        // Resolve the effect-work gate before any leaf consumes spatial budgets.
        // A rejected bucket must have identical costs after rule renaming.
        for (rule, effect, _) in leaves.clone() {
            let value = match effect {
                Effect::DealDamageValue(_, id, _, _)
                | Effect::Heal(_, id)
                | Effect::AddCounterValue(_, _, id)
                | Effect::SetDamage(id) => Some(id),
                _ => None,
            };
            if let Some(id) = value {
                values::spend_value(&self.rules, id, &mut budget.effects)
                    .map_err(|()| (rule, DiagnosticKind::EffectWorkLimit))?;
            }
        }
        // Charge the independent spatial budgets even when one rejects the bucket.
        let mut splash_failure: Option<EventId> = None;
        let mut placement_failure: Option<EventId> = None;
        for (rule, effect, event) in leaves {
            if let Err((rule, kind)) =
                self.collect_leaf(event, rule, effect, &mut writes.pending, budget)
            {
                let failure = match kind {
                    DiagnosticKind::SplashWorkLimit => &mut splash_failure,
                    DiagnosticKind::TilePlacementLimit => &mut placement_failure,
                    _ => unreachable!("leaf collection only checks its work budgets"),
                };
                *failure = Some(failure.map_or(rule, |previous| previous.min(rule)));
            }
        }
        if let Some(rule) = splash_failure {
            Err((rule, DiagnosticKind::SplashWorkLimit))
        } else if let Some(rule) = placement_failure {
            Err((rule, DiagnosticKind::TilePlacementLimit))
        } else {
            Ok(())
        }
    }

    fn collect_leaf(
        &self,
        event: Event,
        rule: EventId,
        effect: Effect,
        writes: &mut Vec<PendingWrite>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let (effect, damage_origin) = match effect {
            Effect::DealDamageValue(actor, value, warhead, source) => {
                let Some(value) = self.eval_value(event, value) else {
                    return Ok(());
                };
                let origin = if let Some(source) = source {
                    let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                        return Ok(());
                    };
                    let Some(house) = self.owner_slot(source) else {
                        return Ok(());
                    };
                    Some(DamageOrigin { source, house })
                } else {
                    None
                };
                (
                    Effect::DealDamage(actor, values::to_integer(value), warhead),
                    origin,
                )
            }
            Effect::AddCounterValue(actor, counter, value) => {
                let Some(value) = self.eval_value(event, value) else {
                    return Ok(());
                };
                (
                    Effect::AddCounter {
                        actor,
                        counter,
                        delta: values::to_integer(value),
                    },
                    None,
                )
            }
            effect => (effect, None),
        };
        if let Effect::DealDamage(actor, damage, warhead) = effect {
            let Some(SlotTarget::Entity(center)) = self.actor_target(event, actor) else {
                return Ok(());
            };
            let contacts = self
                .damage_contacts(center, damage, warhead, &mut budget.splash)
                .map_err(|()| (rule, DiagnosticKind::SplashWorkLimit))?;
            for (entity, amount) in contacts.into_iter() {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(entity),
                    op: Write::Damage(warhead, i128::from(amount)),
                    rule,
                    event,
                    damage_origin,
                });
            }
            return Ok(());
        }

        let (actor, op) = match effect {
            Effect::Heal(actor, value) => {
                let Some(value) = self.eval_value(event, value) else {
                    return Ok(());
                };
                (
                    actor,
                    Write::Heal(i128::from(values::to_integer(value).max(0))),
                )
            }
            Effect::SetTag {
                actor,
                tag,
                present,
            } => (actor, Write::Tag(tag, present)),
            Effect::AddCounter {
                actor,
                counter,
                delta,
            } => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: i128::from(delta),
                        intercept: None,
                    },
                ),
            ),
            Effect::InterceptDamageToCounter(actor, counter) => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: 0,
                        intercept: Some(Interception::Legacy),
                    },
                ),
            ),
            Effect::RedirectDamageToCounter(actor, counter, armor, cap, penetration, overflow) => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: 0,
                        intercept: Some(Interception::Redirect(armor, cap, penetration, overflow)),
                    },
                ),
            ),
            Effect::SetDamage(value) => {
                let Some(value) = self.eval_value(event, value) else {
                    return Ok(());
                };
                (
                    ActorSelector::Self_,
                    Write::SetDamage(values::to_integer(value)),
                )
            }
            Effect::ApplyTileEffect(actor, id) => (actor, Write::TileEffect(id)),
            Effect::ApplyStatus(actor, id) => (actor, Write::Status(id, true)),
            Effect::RemoveStatus(actor, id) => (actor, Write::Status(id, false)),
            Effect::PreventDeath => (ActorSelector::Self_, Write::PreventDeath),
            Effect::DestroySelf => (ActorSelector::Self_, Write::Destroy),
            Effect::DestroyEntity(actor) => (actor, Write::Destroy),
            Effect::SignalAfter(actor, signal, delay)
            | Effect::ResetTimer(actor, signal, delay) => {
                (actor, Write::Signal(signal, TimerWrite::reset(delay)))
            }
            Effect::SignalAfterIf(actor, signal, delay, condition) => {
                let Some(subject) = self.actor_target(event, actor) else {
                    return Ok(());
                };
                if !self.matches(Event { subject, ..event }, Condition::Ref(condition)) {
                    return Ok(());
                }
                (actor, Write::Signal(signal, TimerWrite::reset(delay)))
            }
            Effect::CancelTimer(actor, signal) => (
                actor,
                Write::Signal(
                    signal,
                    TimerWrite {
                        cancel: true,
                        ..TimerWrite::default()
                    },
                ),
            ),
            Effect::AddTimerDuration(actor, signal, delay) => (
                actor,
                Write::Signal(
                    signal,
                    TimerWrite {
                        extend: delay as u64,
                        ..TimerWrite::default()
                    },
                ),
            ),
            Effect::SetModifier(actor, source, kind, factor) => {
                let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                (
                    actor,
                    Write::Modifier(kind, source, ModifierWrite::Set(factor)),
                )
            }
            Effect::RemoveModifier(actor, source, kind) => {
                let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                (actor, Write::Modifier(kind, source, ModifierWrite::Remove))
            }
            _ => unreachable!("unsupported attached effect rejected by try_new"),
        };
        let Some(target) = self.actor_target(event, actor) else {
            return Ok(());
        };
        match op {
            Write::TileEffect(_) => {
                budget.tile_placements = budget
                    .tile_placements
                    .checked_sub(1)
                    .ok_or((rule, DiagnosticKind::TilePlacementLimit))?;
            }
            Write::Signal(signal, _) => {
                let template = match target {
                    SlotTarget::Entity(entity) => self.template_slot(entity),
                    SlotTarget::Global => None,
                    _ => unreachable!("unsupported timer target rejected by try_new"),
                };
                if !self.event_rules.accepts_signal(template, signal) {
                    return Ok(());
                }
            }
            _ => {}
        }
        writes.push(PendingWrite {
            target,
            op,
            rule,
            event,
            damage_origin: None,
        });
        Ok(())
    }
}
