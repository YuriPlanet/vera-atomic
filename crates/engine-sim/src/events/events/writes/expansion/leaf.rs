// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn collect_leaf(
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
        let fog = match effect {
            Effect::RevealArea {
                center,
                radius,
                duration_frames,
            } => Some((center, radius, duration_frames, None)),
            Effect::ShroudArea {
                center,
                radius,
                relation,
            } => Some((center, radius, 0, Some(relation))),
            _ => None,
        };
        if let Some((selector, radius, duration, relation)) = fog {
            if self.fog_mode().is_none() {
                return Ok(());
            }
            let Some(center) = self.resolve_cell_selector(event, selector, bound_target) else {
                return Ok(());
            };
            if self.map.as_ref().and_then(|map| map.cell(center)).is_none() {
                return Ok(());
            }
            let Some(owner) = event.house(self).or(event.caster_house) else {
                return Ok(());
            };
            let house_mask = if let Some(relation) = relation {
                self.house_setup
                    .iter()
                    .enumerate()
                    .fold(0_u32, |mask, (index, setup)| {
                        let other = HouseId(index as u32);
                        let actual = if other == owner {
                            engine_schema::Relation::Self_
                        } else if setup.alliance == self.house_setup[owner.0 as usize].alliance {
                            engine_schema::Relation::Ally
                        } else {
                            engine_schema::Relation::Enemy
                        };
                        if actual == relation {
                            mask | (1_u32 << index)
                        } else {
                            mask
                        }
                    })
            } else {
                1_u32 << owner.0
            };
            if house_mask != 0 {
                writes.push(PendingWrite {
                    target: SlotTarget::Global,
                    op: Write::Fog(crate::FogOp {
                        house_mask,
                        center,
                        radius,
                        duration,
                        reveal: relation.is_none(),
                    }),
                    rule,
                    event,
                    damage_origin: None,
                });
            }
            return Ok(());
        }
        if let Effect::ApplyTileEffect(selector, id) = effect {
            let Some(cell) = self.resolve_cell_selector(event, selector, bound_target) else {
                return Ok(());
            };
            let target = match selector {
                engine_schema::CellSelector::TargetCell => SlotTarget::Global,
                engine_schema::CellSelector::Actor(actor) => {
                    let bound = (actor == ActorSelector::Target)
                        .then_some(bound_target)
                        .flatten();
                    let Some(target) = bound
                        .map(SlotTarget::Entity)
                        .or_else(|| self.actor_target(event, actor))
                    else {
                        return Ok(());
                    };
                    target
                }
            };
            if self.map.as_ref().and_then(|map| map.cell(cell)).is_none() {
                return Ok(());
            }
            budget.tile_placements = budget
                .tile_placements
                .checked_sub(1)
                .ok_or((rule, DiagnosticKind::TilePlacementLimit))?;
            writes.push(PendingWrite {
                target,
                op: Write::TileEffect(id, cell),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::AddTileResource(selector, id, amount) = effect {
            let Some(cell) = self.resolve_cell_selector(event, selector, bound_target) else {
                return Ok(());
            };
            if self.map.as_ref().and_then(|map| map.cell(cell)).is_none() {
                return Ok(());
            }
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::TileAdd(id, cell, i128::from(amount)),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::SetSurfaceSpan(id, enabled, policy) = effect {
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::SurfaceSpan(id, enabled, policy),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::PlaceEntity(id) = effect {
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::PlaceEntity(id, None),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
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
                op: Write::Enqueue(ability, None),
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
            let weapon_action = matches!(rule, EffectOrigin::Ability(..))
                || self.weapon_cast_operation(event, rule).is_some();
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
                    && ((actor == ActorSelector::Target && (weapon_action || ground_impact))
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
            if damage == 0 && ground.is_some() && actor == ActorSelector::Target && weapon_action {
                return Ok(());
            }
            let damage_origin = if let Some(source) = source {
                let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                let Some(house) = self.owner_slot(source) else {
                    return Ok(());
                };
                Some(DamageOrigin {
                    source,
                    house,
                    weapon_cast: weapon_action && matches!(rule, EffectOrigin::Cast(..)),
                })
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
                && weapon_action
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
            && (matches!(rule, EffectOrigin::Ability(..))
                || self.weapon_cast_operation(event, rule).is_some())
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
