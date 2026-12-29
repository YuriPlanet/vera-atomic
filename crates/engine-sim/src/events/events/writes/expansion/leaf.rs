// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
mod fog;
mod topology;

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

        if matches!(
            effect,
            Effect::ExploreMap(..) | Effect::RevealArea { .. } | Effect::ShroudArea { .. }
        ) {
            return self.collect_fog(event, rule, effect, bound_target, writes);
        }
        if let Effect::Notify(audience, anchor, tag) = effect {
            use engine_schema::NoticeAudience;
            let Some(SlotTarget::Entity(entity)) = (anchor == ActorSelector::Target)
                .then_some(bound_target)
                .flatten()
                .map(SlotTarget::Entity)
                .or_else(|| self.actor_target(event, anchor))
            else {
                return Ok(());
            };
            let receiver = match audience {
                NoticeAudience::Observed => None,
                NoticeAudience::AnchorOwner => self.owner_slot(entity),
                NoticeAudience::CasterHouse => event.caster_house,
            };
            if receiver.is_some() || audience == NoticeAudience::Observed {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(entity),
                    op: Write::Notice(tag, receiver),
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
        if let Effect::AddField(selector, id, input, radius) = effect {
            let Some(cell) = self.resolve_cell_selector(event, selector, bound_target) else {
                return Ok(());
            };
            if self.map.as_ref().and_then(|m| m.cell(cell)).is_none() {
                return Ok(());
            }
            let Some(level) = self
                .eval_integer_in_area(event, input, binding.area_distance)
                .and_then(|n| u16::try_from(n).ok())
                .filter(|&v| v != 0)
            else {
                return self.invalid_ordered_value(rule);
            };
            budget.tile_placements = budget
                .tile_placements
                .checked_sub(self.fields.placement_cost(cell, id, radius).div_ceil(4))
                .ok_or((rule, DiagnosticKind::TilePlacementLimit))?;
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::AddField(id, cell, level.into(), radius),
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
        if let Effect::SetLinkedSurface(actor, enabled, policy) = effect {
            let Some(cell) = self.resolve_cell_selector(
                event,
                engine_schema::CellSelector::Actor(actor),
                bound_target,
            ) else {
                return Err((rule, DiagnosticKind::InvalidTopology));
            };
            let start = writes.len();
            for id in self.surface_passability.linked(cell) {
                if self.surface_passability.span_enabled(id) == enabled {
                    continue;
                }
                spend_effect_work(&mut budget.effects, 1, rule)?;
                writes.push(PendingWrite {
                    target: SlotTarget::Global,
                    op: Write::SurfaceSpan(id, enabled, policy),
                    rule,
                    event,
                    damage_origin: None,
                });
            }
            if writes.len() == start {
                return Err((rule, DiagnosticKind::InvalidTopology));
            }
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
        if let Effect::ReconcileSpan(id) = effect {
            return self.reconcile_span(event, rule, id, writes, budget);
        }
        if let Effect::EmitAt(a, t, r, n, g, from) = effect {
            return self.emit_at(event, rule, (a, t, r, n, g, from), writes, budget);
        }
        if let Effect::SendFlight(host, member, count, passes) = effect {
            let Some(target) = event.target_cell.or_else(|| {
                event
                    .target
                    .and_then(|id| self.position_slot(id))
                    .map(Position::cell_floor)
            }) else {
                return Err((rule, DiagnosticKind::InvalidAbilityTarget));
            };
            let Some(owner @ SlotTarget::House(_)) =
                self.actor_target(event, ActorSelector::OwnerHouse)
            else {
                return Err((rule, DiagnosticKind::InvalidAbilityTarget));
            };
            writes.push(PendingWrite {
                target: owner,
                op: Write::Flight(super::super::sortie::Flight {
                    host,
                    member,
                    count,
                    passes,
                    target,
                    entry: target,
                    exit: target,
                }),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::SetAppearance(actor, source) = effect {
            if let Some((target, face)) = self.sample_appearance(event, actor, source, bound_target)
            {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(target),
                    op: Write::Appearance(face),
                    rule,
                    event,
                    damage_origin: None,
                });
            }
            return Ok(());
        }
        if let Effect::LinkEntities(source_actor, child_actor, link) = effect {
            if let (Some(SlotTarget::Entity(source)), Some(SlotTarget::Entity(child))) = (
                self.actor_target(event, source_actor),
                self.actor_target(event, child_actor),
            ) {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(child),
                    op: Write::LinkEntities(source, child, link),
                    rule,
                    event,
                    damage_origin: None,
                });
            }
            return Ok(());
        }
        if let Effect::PlaceEntity(id) = effect {
            use engine_schema::PlacementHouse;
            let Some(target @ SlotTarget::House(_)) =
                (match self.rules.cell_placements[id.0 as usize].house {
                    PlacementHouse::Fixed(n) => Some(SlotTarget::House(HouseId(u32::from(n)))),
                    PlacementHouse::Owner => self.actor_target(event, ActorSelector::OwnerHouse),
                    PlacementHouse::Caster => self.actor_target(event, ActorSelector::CasterHouse),
                })
            else {
                return Err((rule, DiagnosticKind::InvalidAbilityTarget));
            };
            writes.push(PendingWrite {
                target,
                op: Write::PlaceEntity(id, None),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        if let Effect::MoveTo(actor, engine_schema::DestinationSelector::TargetCell) = effect {
            if let Some(SlotTarget::Entity(unit)) = self.actor_target(event, actor)
                && let Some(cell) = event.target_cell
            {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(unit),
                    op: Write::Move(cell),
                    rule,
                    event,
                    damage_origin: None,
                });
            }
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
            let cell = if self.rules.abilities[ability.0 as usize]
                .exit_track()
                .is_some()
            {
                let Some(cell) = event.target_cell else {
                    return Ok(());
                };
                cell
            } else if let Some(&cell) = self.entities.rally_points.get(factory.slot) {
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
            let Some(caster) = self
                .actor_target(event, actor)
                .and_then(crate::CastActor::from_target)
            else {
                return Ok(());
            };
            let Some(house) = caster.owner(self) else {
                return Ok(());
            };
            if self.rules.abilities[ability.0 as usize]
                .queue_manager
                .is_none()
            {
                let (payer, duration) =
                    match self.direct_ability_check(house, caster, ability, &mut budget.effects) {
                        Ok(payer) => payer,
                        Err(AbilityDiagnosticKind::AdmissionWorkLimit) => {
                            return Err((rule, DiagnosticKind::EffectWorkLimit));
                        }
                        Err(_) => return Ok(()),
                    };
                writes.push(PendingWrite {
                    target: caster.target(),
                    op: Write::Enqueue(ability, enqueue::Request::Direct(house, payer, duration)),
                    rule,
                    event,
                    damage_origin: None,
                });
                return Ok(());
            }
            let Some(factory) = caster.entity() else {
                return Ok(());
            };
            if !self.has_cast_authority(caster, ability) {
                return Ok(());
            }
            if !self.queue_target_input_supported(
                ability,
                crate::operation_store::TriggerContext::Enqueue,
            ) {
                return Err((rule, DiagnosticKind::InvalidAbilityTarget));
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
                op: Write::Enqueue(ability, enqueue::Request::Queue),
                rule,
                event,
                damage_origin: None,
            });
            return Ok(());
        }
        let owner_or_transform = match effect {
            Effect::RecordOwner(actor) => Some((actor, Write::RecordOwner)),
            Effect::RestoreOwner(actor) => Some((actor, Write::RestoreOwner)),
            Effect::TransferToTaggedHouse(actor, tag) => {
                // Only direct house tags count. Do not infer a recipient from its units.
                spend_effect_work(&mut budget.effects, self.houses.len(), rule)?;
                let mut houses = (0..self.houses.len())
                    .map(|i| HouseId(i as u32))
                    .filter(|&id| self.has_tag_slot(SlotTarget::House(id), tag));
                let Some(house) = houses.next().filter(|_| houses.next().is_none()) else {
                    return Err((rule, DiagnosticKind::InvalidAbilityTarget));
                };
                Some((actor, Write::TransferOwner(house)))
            }
            Effect::BindOwner(actor, source, n, replace) => {
                let Some(SlotTarget::Entity(id)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                Some((actor, Write::BindOwner(id, n, replace)))
            }
            Effect::ReleaseOwners(a) => Some((a, Write::ReleaseOwners)),
            Effect::ClaimOwner(actor, house) => {
                let Some(SlotTarget::House(id)) = self.actor_target(event, house) else {
                    return Ok(());
                };
                Some((actor, Write::ClaimOwner(id)))
            }
            Effect::TransferOwner(actor, house) => {
                let Some(SlotTarget::House(house)) = self.actor_target(event, house) else {
                    return Ok(());
                };
                Some((actor, Write::TransferOwner(house)))
            }
            Effect::TransformEntity(actor, template, inherit, offset) => {
                Some((actor, Write::Transform(template, inherit, offset)))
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
        if self.collect_topology(event, rule, effect, writes) {
            return Ok(());
        }
        if let Effect::DealDamage(actor, input, warhead, source) = effect {
            let weapon_action = matches!(rule, EffectOrigin::Ability(..))
                || self.weapon_cast_operation(event, rule).is_some();
            let center = bound_target
                .map(SlotTarget::Entity)
                .or_else(|| self.actor_target(event, actor));
            let Some(SlotTarget::Entity(entity)) = center else {
                return Ok(());
            };
            let Some(damage) = self.eval_integer_in_area(event, input, binding.area_distance)
            else {
                return self.invalid_ordered_value(rule);
            };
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
            writes.push(PendingWrite {
                target: SlotTarget::Entity(entity),
                op: Write::Damage(warhead, i128::from(damage)),
                rule,
                event,
                damage_origin,
            });
            return Ok(());
        }

        if let Effect::SpawnEntity(template) = effect
            && matches!(rule, EffectOrigin::Ability(..) | EffectOrigin::Cast(..))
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
                let Some(amount) = self.eval_integer_in_area(event, value, binding.area_distance)
                else {
                    return self.invalid_ordered_value(rule);
                };
                (actor, Write::Heal(i128::from(amount.max(0))))
            }
            Effect::TransferCounterScaled(from, source, to, destination, factor, terms) => {
                let scale = if let Some((id, carry)) = terms.scale {
                    let Some(bits) = self
                        .factor_at(
                            event,
                            binding.area_distance,
                            engine_schema::ModifierFactor::Expr(id),
                        )
                        .filter(|v| *v > 0)
                    else {
                        return Ok(());
                    };
                    Some((bits, carry))
                } else {
                    None
                };
                let Some(target) = self.actor_target(event, to) else {
                    return Ok(());
                };
                (
                    from,
                    Write::Transfer(
                        source,
                        target,
                        destination,
                        factor,
                        TransferTerms {
                            limit: terms.limit,
                            share: terms.share,
                            scale,
                        },
                    ),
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
            Effect::SetMapSight(actor, present) => (actor, Write::MapSight(present)),
            Effect::SetMapShroud(actor, radius, present) => {
                (actor, Write::MapShroud(radius, present))
            }
            Effect::AddCounter {
                actor,
                counter,
                delta,
            } => {
                let Some(amount) = self.eval_amount_in_area(event, delta, binding.area_distance)
                else {
                    return self.invalid_ordered_value(rule);
                };
                (
                    actor,
                    Write::Counter(
                        counter,
                        CounterWrite {
                            prior: None,
                            attributable: true,
                            amount,
                            set: None,
                        },
                    ),
                )
            }
            Effect::SetCounter(actor, counter, value) => {
                let Some(value) = self.eval_integer_in_area(event, value, binding.area_distance)
                else {
                    return self.invalid_ordered_value(rule);
                };
                (
                    actor,
                    Write::Counter(
                        counter,
                        CounterWrite {
                            prior: None,
                            attributable: false,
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
                        prior: None,
                        attributable: false,
                        amount: 0,
                        set: Some(self.rules.counters()[counter.0 as usize].initial),
                    },
                ),
            ),
            Effect::SetDamage(value) => {
                let Some(value) = self.eval_integer_in_area(event, value, binding.area_distance)
                else {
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
            Effect::SetTimerPaused(actor, signal, paused) => (
                actor,
                Write::Signal(
                    signal,
                    TimerWrite {
                        paused: Some(paused),
                        ..Default::default()
                    },
                ),
            ),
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
                let Some(factor) = self.factor_at(event, binding.area_distance, factor) else {
                    return Ok(());
                };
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
                    SlotTarget::Global | SlotTarget::House(_) => None,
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
