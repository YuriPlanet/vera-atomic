// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy)]
struct LeafBinding {
    target: Option<SlotHandle>,
    area_rebound: bool,
}

impl Sim {
    pub(in crate::events) fn collect_leaves(
        &self,
        event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        self.collect_leaves_with_group(event, writes, budget, None)
    }

    pub(in crate::events) fn collect_leaves_with_group(
        &self,
        _event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
        captured: Option<&[(SlotHandle, i32, i32)]>,
    ) -> BucketResult {
        budget.ground_impact = false;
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
                            ActorSelector::Child => 3,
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
            writes.expanded_rebound.clear();
            for &(rule, effect, event) in &writes.leaves {
                let mut stack = Vec::new();
                let mut next = Some((event, effect, 0usize, false));
                while let Some((event, effect, depth, rebound)) =
                    next.take().or_else(|| stack.pop())
                {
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
                                    true,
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
                                stack.push((event, op, depth + 1, rebound));
                            } else {
                                spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                                stack.extend(
                                    def.set.iter().rev().map(|&child| {
                                        (event, Effect::Ref(child), depth + 1, rebound)
                                    }),
                                );
                            }
                        }
                        effect => {
                            writes.expanded.push((rule, effect, event));
                            writes.expanded_rebound.push(rebound);
                        }
                    }
                }
            }
        }
        let leaves = if has_area {
            &mut writes.expanded
        } else {
            &mut writes.leaves
        };
        writes.bound_targets.clear();
        if let Some(captured) = captured {
            let original = std::mem::take(leaves);
            let original_rebound = std::mem::take(&mut writes.expanded_rebound);
            for (index, (rule, effect, event)) in original.into_iter().enumerate() {
                let rebound = has_area && original_rebound[index];
                if let Some(effect) = cast::group_leaf(effect) {
                    spend_effect_work(&mut budget.effects, captured.len(), rule)?;
                    for &(member, _, _) in captured {
                        if self.is_alive_slot(member) {
                            leaves.push((rule, effect, event));
                            if has_area {
                                writes.expanded_rebound.push(rebound);
                            }
                            writes.bound_targets.push(Some(member));
                        }
                    }
                } else {
                    leaves.push((rule, effect, event));
                    if has_area {
                        writes.expanded_rebound.push(rebound);
                    }
                    writes.bound_targets.push(None);
                }
            }
        }
        // Resolve the effect-work gate before any leaf consumes spatial budgets.
        // A rejected bucket must have identical costs after rule renaming.
        let mut kept = 0;
        for index in 0..leaves.len() {
            let (rule, mut effect, event) = leaves[index];
            if let Effect::SignalAfterIf(actor, signal, delay, condition) = effect {
                let Some(subject) = self.actor_target(event, actor) else {
                    self.invalid_ordered_value(rule)?;
                    continue;
                };
                if !self
                    .target_condition(
                        Event { subject, ..event },
                        Condition::Ref(condition),
                        &mut budget.effects,
                    )
                    .map_err(|()| {
                        budget.effects = 0;
                        (rule, DiagnosticKind::EffectWorkLimit)
                    })?
                {
                    continue;
                }
                effect = Effect::SignalAfter(actor, signal, delay);
            }
            let value = match effect {
                Effect::DealDamage(_, id, _, _)
                | Effect::Heal(_, id)
                | Effect::AddCounter { delta: id, .. }
                | Effect::SetCounter(_, _, id)
                | Effect::SetDamage(id) => Some(id),
                _ => None,
            };
            if let Some(id) = value {
                self.spend_value_work(event, id, &mut budget.effects)
                    .map_err(|()| (rule, DiagnosticKind::EffectWorkLimit))?;
            }
            leaves[kept] = (rule, effect, event);
            if has_area {
                writes.expanded_rebound[kept] = writes.expanded_rebound[index];
            }
            if !writes.bound_targets.is_empty() {
                writes.bound_targets[kept] = writes.bound_targets[index];
            }
            kept += 1;
        }
        leaves.truncate(kept);
        if has_area {
            writes.expanded_rebound.truncate(kept);
        }
        if !writes.bound_targets.is_empty() {
            writes.bound_targets.truncate(kept);
        }
        // Charge the independent spatial budgets even when one rejects the bucket.
        let mut splash_failure: Option<EffectOrigin> = None;
        let mut placement_failure: Option<EffectOrigin> = None;
        let mut leaf_failure: Option<(EffectOrigin, DiagnosticKind)> = None;
        for (index, &(rule, effect, event)) in leaves.iter().enumerate() {
            if let Err((rule, kind)) = self.collect_leaf(
                event,
                rule,
                effect,
                LeafBinding {
                    target: writes.bound_targets.get(index).copied().flatten(),
                    area_rebound: has_area && writes.expanded_rebound[index],
                },
                &mut writes.pending,
                budget,
            ) {
                let failure = match kind {
                    DiagnosticKind::SplashWorkLimit => &mut splash_failure,
                    DiagnosticKind::TilePlacementLimit => &mut placement_failure,
                    kind => {
                        if leaf_failure.is_none_or(|(previous_rule, previous_kind)| {
                            (kind as u8, rule) < (previous_kind as u8, previous_rule)
                        }) {
                            leaf_failure = Some((rule, kind));
                        }
                        continue;
                    }
                };
                *failure = Some(failure.map_or(rule, |previous| previous.min(rule)));
            }
        }
        if let Some(failure) = leaf_failure {
            Err(failure)
        } else if let Some(rule) = splash_failure {
            Err((rule, DiagnosticKind::SplashWorkLimit))
        } else if let Some(rule) = placement_failure {
            Err((rule, DiagnosticKind::TilePlacementLimit))
        } else {
            Ok(())
        }
    }

    fn invalid_ordered_value(&self, rule: EffectOrigin) -> BucketResult {
        if matches!(rule, EffectOrigin::Event(id) if self.rules.rules()[id.0 as usize].order.is_some())
        {
            Err((rule, DiagnosticKind::InvalidDamageRewrite))
        } else {
            Ok(())
        }
    }

    fn collect_leaf(
        &self,
        event: Event,
        rule: EffectOrigin,
        effect: Effect,
        binding: LeafBinding,
        writes: &mut Vec<PendingWrite>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let bound_target = binding.target;
        use crate::topology::TopologyOp;
        if let Effect::MoveTo(
            ActorSelector::Child,
            engine_schema::DestinationSelector::RallyPoint,
        ) = effect
        {
            let EffectOrigin::Ability(ability, factory) = rule else {
                return Ok(());
            };
            let Some(SlotTarget::Entity(child)) = self.actor_target(event, ActorSelector::Child)
            else {
                return Ok(());
            };
            let cell = if let Some(&cell) = self.entities.rally_points.get(factory.slot) {
                cell
            } else {
                let Some((dx, dy)) = self.rules.abilities[ability.0 as usize]
                    .queue_manager
                    .and_then(|id| self.rules.queue_managers[id.0 as usize].rally_offset)
                else {
                    return Ok(());
                };
                let Some(origin) = self.position_slot(factory).map(Position::cell_floor) else {
                    return Ok(());
                };
                let Some((x, y)) = origin.x.checked_add(dx).zip(origin.y.checked_add(dy)) else {
                    return Err((rule, DiagnosticKind::InvalidTopology));
                };
                CellCoord { x, y }
            };
            writes.push(PendingWrite {
                target: SlotTarget::Entity(child),
                op: Write::Move(cell),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::EnqueueAbility(actor, ability) = effect {
            let Some(SlotTarget::Entity(factory)) = self.actor_target(event, actor) else {
                return Ok(());
            };
            let Some(template) = self.template_slot(factory) else {
                return Ok(());
            };
            if !self.rules.templates()[template.0 as usize]
                .abilities
                .contains(&ability)
            {
                return Ok(());
            }
            let admission = Event {
                bucket: None,
                subject: SlotTarget::Entity(factory),
                source: Some(factory),
                caster_house: self.owner_slot(factory),
                target: Some(factory),
                ..event
            };
            for &condition in &self.rules.abilities[ability.0 as usize].start_conditions {
                match self.target_condition(admission, condition, &mut budget.effects) {
                    Ok(true) => {}
                    Ok(false) => return Ok(()),
                    Err(()) => return Err((rule, DiagnosticKind::EffectWorkLimit)),
                }
            }
            writes.push(PendingWrite {
                target: SlotTarget::Entity(factory),
                op: Write::Enqueue(ability),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        let owner_or_transform = match effect {
            Effect::RecordOwner(actor) => Some((actor, Write::RecordOwner)),
            Effect::RestoreOwner(actor) => Some((actor, Write::RestoreOwner)),
            Effect::TransferOwner(actor, house) => {
                let Some(SlotTarget::House(house)) = self.actor_target(event, house) else {
                    return Ok(());
                };
                Some((actor, Write::TransferOwner(house)))
            }
            Effect::TransformEntity(actor, template, inherit) => {
                Some((actor, Write::Transform(template, inherit)))
            }
            _ => None,
        };
        if let Some((actor, op)) = owner_or_transform {
            let Some(SlotTarget::Entity(entity)) = self.actor_target(event, actor) else {
                return Ok(());
            };
            writes.push(PendingWrite {
                target: SlotTarget::Entity(entity),
                op,
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        let topology = match effect {
            Effect::EnterContainer(actor, host) | Effect::AttachEntity(actor, host) => {
                match (
                    self.actor_target(event, actor),
                    self.actor_target(event, host),
                ) {
                    (Some(SlotTarget::Entity(entity)), Some(SlotTarget::Entity(host))) => {
                        Some(if matches!(effect, Effect::EnterContainer(..)) {
                            TopologyOp::Enter { entity, host }
                        } else {
                            TopologyOp::Attach { entity, host }
                        })
                    }
                    _ => return Ok(()),
                }
            }
            Effect::ExitContainer(actor)
            | Effect::DetachEntity(actor)
            | Effect::PlaceBlueprint(actor) => {
                let Some(SlotTarget::Entity(entity)) = self.actor_target(event, actor) else {
                    return Ok(());
                };
                Some(match effect {
                    Effect::ExitContainer(_) => TopologyOp::Exit { entity },
                    Effect::DetachEntity(_) => TopologyOp::Detach { entity },
                    _ => TopologyOp::Place { entity },
                })
            }
            Effect::PlaceBlueprintAt(actor, engine_schema::DestinationSelector::TargetCell) => {
                let (Some(SlotTarget::Entity(entity)), Some(cell)) =
                    (self.actor_target(event, actor), event.target_cell)
                else {
                    return Ok(());
                };
                Some(TopologyOp::PlaceAt { entity, cell })
            }
            _ => None,
        };
        if let Some(op) = topology {
            writes.push(PendingWrite {
                target: SlotTarget::Entity(op.entity()),
                op: Write::Topology(op),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::DealDamage(actor, input, warhead, source) = effect {
            let mut center = bound_target
                .map(SlotTarget::Entity)
                .or_else(|| self.actor_target(event, actor));
            let ground_impact = event.bucket == Some(Bucket::ReachTarget)
                && event
                    .entity()
                    .is_some_and(|entity| self.is_ground_projectile(entity));
            let ground = event.target_cell.filter(|_| {
                bound_target.is_none()
                    && event.target.is_none()
                    && ((actor == ActorSelector::Target
                        && (matches!(rule, EffectOrigin::Ability(..)) || ground_impact))
                        || (ground_impact
                            && actor == ActorSelector::Self_
                            && warhead.is_some_and(|id| {
                                self.rules.warheads[id.0 as usize].cell_spread > 0
                            })))
            });
            if ground.is_some() {
                center = None;
            }
            let impact_pose = self.projectile_splash_pose(
                event,
                actor,
                warhead,
                binding.area_rebound || bound_target.is_some(),
            );
            if !matches!(center, Some(SlotTarget::Entity(_)))
                && ground.is_none()
                && impact_pose.is_none()
            {
                return Ok(());
            }
            let Some(damage) = self.eval_integer(event, input) else {
                return self.invalid_ordered_value(rule);
            };
            // A ground weapon's zero Target damage has no contacts to apply.
            // Do not spend splash work before trying the next weapon slot.
            if damage == 0
                && ground.is_some()
                && actor == ActorSelector::Target
                && matches!(rule, EffectOrigin::Ability(..))
            {
                return Ok(());
            }
            let damage_origin = if let Some(source) = source {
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
            let contacts = if let (Some(pose), Some(id)) = (impact_pose, warhead) {
                self.pose_damage_contacts(pose, damage, id, &mut budget.splash)
            } else {
                match center {
                    Some(SlotTarget::Entity(center)) => {
                        self.damage_contacts(center, damage, warhead, &mut budget.splash)
                    }
                    _ => self.ground_damage_contacts(
                        Position::at_cell_center(ground.expect("ground center")),
                        damage,
                        warhead,
                        &mut budget.splash,
                    ),
                }
            }
            .map_err(|()| (rule, DiagnosticKind::SplashWorkLimit))?;
            if damage != 0
                && ground.is_some()
                && matches!(rule, EffectOrigin::Ability(..))
                && warhead.is_some_and(|id| self.rules.warheads[id.0 as usize].cell_spread > 0)
            {
                budget.ground_impact = true;
            }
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

        if let Effect::SpawnEntity(template) = effect
            && matches!(rule, EffectOrigin::Ability(..))
            && event.target.is_none()
            && event.target_cell.is_some()
            && bound_target.is_none()
        {
            let Some(SlotTarget::Entity(source)) = self.actor_target(event, ActorSelector::Source)
            else {
                return Ok(());
            };
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::Launch(template, source),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }

        let (actor, op) = match effect {
            Effect::Heal(actor, value) => {
                let Some(amount) = self.eval_integer(event, value) else {
                    return self.invalid_ordered_value(rule);
                };
                (actor, Write::Heal(i128::from(amount.max(0))))
            }
            Effect::TransferCounterScaled(from, source, to, destination, factor, limit) => {
                let Some(target) = self.actor_target(event, to) else {
                    return Ok(());
                };
                (
                    from,
                    Write::Transfer(source, target, destination, factor, limit),
                )
            }
            Effect::TransferTileCounter(resource, actor, counter, factor, limit) => {
                let cell = event.target_cell.or_else(|| {
                    event
                        .entity()
                        .and_then(|entity| self.position_slot(entity).map(Position::cell_floor))
                });
                let Some(cell) = cell else {
                    return Ok(());
                };
                let Some(target) = bound_target
                    .map(SlotTarget::Entity)
                    .or_else(|| self.actor_target(event, actor))
                else {
                    return Ok(());
                };
                if self.tile_resources.amount(cell, resource).is_none()
                    || self.counter_slot(target, counter).is_none()
                {
                    return Ok(());
                }
                (
                    actor,
                    Write::TileTransfer(resource, cell, counter, factor, limit),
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
            } => {
                let Some(amount) = self.eval_amount(event, delta) else {
                    return self.invalid_ordered_value(rule);
                };
                (
                    actor,
                    Write::Counter(counter, CounterWrite { amount, set: None }),
                )
            }
            Effect::SetCounter(actor, counter, value) => {
                let Some(value) = self.eval_integer(event, value) else {
                    return self.invalid_ordered_value(rule);
                };
                (
                    actor,
                    Write::Counter(
                        counter,
                        CounterWrite {
                            amount: 0,
                            set: Some(value),
                        },
                    ),
                )
            }
            Effect::ResetCounter(actor, counter) => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: 0,
                        set: Some(self.rules.counters()[counter.0 as usize].initial),
                    },
                ),
            ),
            Effect::SetDamage(value) => {
                let Some(value) = self.eval_integer(event, value) else {
                    return self.invalid_ordered_value(rule);
                };
                (ActorSelector::Self_, Write::SetDamage(value))
            }
            Effect::SpawnEntity(template) => {
                let Some(SlotTarget::Entity(source)) =
                    self.actor_target(event, ActorSelector::Source)
                else {
                    return Ok(());
                };
                (ActorSelector::Target, Write::Launch(template, source))
            }
            Effect::ApplyTileEffect(actor, id) => (actor, Write::TileEffect(id)),
            Effect::ApplyStatus(actor, id) => (actor, Write::Status(id, true)),
            Effect::RemoveStatus(actor, id) => (actor, Write::Status(id, false)),
            Effect::ApplyImpulse {
                actor,
                origin,
                vector,
                radial,
                locomotor,
            } => {
                let target = bound_target.or_else(|| match self.actor_target(event, actor) {
                    Some(SlotTarget::Entity(entity)) => Some(entity),
                    _ => None,
                });
                let origin = match self.actor_target(event, origin) {
                    Some(SlotTarget::Entity(entity)) => Some(entity),
                    _ => None,
                };
                let Some((target, origin)) = target.zip(origin) else {
                    return Ok(());
                };
                let profile = self
                    .impulse_profile(target, locomotor)
                    .map_err(|kind| (rule, kind))?;
                let Some(impulse) = self.resolve_impulse(target, origin, vector, radial) else {
                    return Ok(());
                };
                (
                    actor,
                    Write::Impulse(
                        impulse.0,
                        impulse.1,
                        impulse.2,
                        profile,
                        locomotor.is_some(),
                    ),
                )
            }
            Effect::PreventDeath => (ActorSelector::Self_, Write::PreventDeath),
            Effect::DestroyEntity(actor) => (actor, Write::Destroy),
            Effect::DefeatHouse(actor) => {
                (actor, Write::HouseOutcome(crate::HouseOutcome::Defeated))
            }
            Effect::VictoryHouse(actor) => {
                (actor, Write::HouseOutcome(crate::HouseOutcome::Victorious))
            }
            Effect::SignalAfter(actor, signal, delay)
            | Effect::ResetTimer(actor, signal, delay) => {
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
        let Some(target) = bound_target
            .map(SlotTarget::Entity)
            .or_else(|| self.actor_target(event, actor))
        else {
            return self.invalid_ordered_value(rule);
        };
        match op {
            Write::HouseOutcome(crate::HouseOutcome::Victorious)
                if target == SlotTarget::Global =>
            {
                spend_effect_work(&mut budget.effects, self.house_outcomes.len(), rule)?;
                for (index, outcome) in self.house_outcomes.iter().enumerate() {
                    if *outcome == crate::HouseOutcome::Active {
                        writes.push(PendingWrite {
                            target: SlotTarget::House(HouseId(index as u32)),
                            op,
                            rule,
                            event,
                            damage_origin: None,
                        });
                    }
                }
                return Ok(());
            }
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
                    return self.invalid_ordered_value(rule);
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
