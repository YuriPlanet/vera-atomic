// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::validation::primitives::{EffectContext, ability_timer_supported, effect_supported};
use super::*;
use crate::abilities::{CastExecution, CastStepResult};
use engine_schema::{CastInput, DestinationSelector, ModifierKind};

pub(super) fn group_leaf(effect: Effect) -> Option<Effect> {
    match effect {
        Effect::SetTag {
            actor: ActorSelector::TargetGroup,
            tag,
            present,
        } => Some(Effect::SetTag {
            actor: ActorSelector::Target,
            tag,
            present,
        }),
        Effect::AddCounter {
            actor: ActorSelector::TargetGroup,
            counter,
            delta,
        } => Some(Effect::AddCounter {
            actor: ActorSelector::Target,
            counter,
            delta,
        }),
        Effect::Heal(ActorSelector::TargetGroup, value) => {
            Some(Effect::Heal(ActorSelector::Target, value))
        }
        Effect::ApplyStatus(ActorSelector::TargetGroup, id) => {
            Some(Effect::ApplyStatus(ActorSelector::Target, id))
        }
        Effect::ApplyImpulse {
            actor: ActorSelector::TargetGroup,
            origin,
            vector,
            radial,
            locomotor,
        } => Some(Effect::ApplyImpulse {
            actor: ActorSelector::Target,
            origin,
            vector,
            radial,
            locomotor,
        }),
        Effect::RemoveStatus(ActorSelector::TargetGroup, id) => {
            Some(Effect::RemoveStatus(ActorSelector::Target, id))
        }
        Effect::DealDamage(ActorSelector::TargetGroup, value, warhead, source) => Some(
            Effect::DealDamage(ActorSelector::Target, value, warhead, source),
        ),
        Effect::DestroyEntity(ActorSelector::TargetGroup) => {
            Some(Effect::DestroyEntity(ActorSelector::Target))
        }
        _ => None,
    }
}

/// Session-specific leaves may bind captured members directly at the stage.
/// Named effect graphs have the ordinary event bindings.
pub(super) fn cast_effect_problem(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    ability: AbilityId,
    validation: &mut effects::EventValidation,
) -> Option<(AbilityEffectSite, RuntimeUnsupportedEffect)> {
    cast_effect_problem_for(rules, event_rules, template, ability, validation, false)
}

pub(super) fn weapon_cast_effect_problem(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    ability: AbilityId,
    validation: &mut effects::EventValidation,
) -> Option<(AbilityEffectSite, RuntimeUnsupportedEffect)> {
    cast_effect_problem_for(rules, event_rules, template, ability, validation, true)
}

fn cast_effect_problem_for(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    ability: AbilityId,
    validation: &mut effects::EventValidation,
    weapon: bool,
) -> Option<(AbilityEffectSite, RuntimeUnsupportedEffect)> {
    let def = rules.abilities.get(ability.0 as usize)?;
    let validate = |stage: (AbilityEffectSite, &[Effect]),
                    ending: &[Effect],
                    input: Option<CastInput>,
                    validation: &mut effects::EventValidation| {
        let lists = [stage, (AbilityEffectSite::Effects, ending)];
        let mut relocates = false;
        for (site, list) in lists {
            for &effect in list {
                if let Effect::Relocate(actor, destination) = effect {
                    if actor != ActorSelector::TargetGroup
                        || destination != DestinationSelector::TargetCell
                        || input != Some(CastInput::Cell)
                        || relocates
                    {
                        return Some((
                            site,
                            RuntimeUnsupportedEffect::Operation {
                                operation: effect,
                                named: None,
                            },
                        ));
                    }
                    relocates = true;
                }
            }
        }
        let context = EffectContext {
            has_map: true,
            entity_subject: true,
            damage_values: false,
            self_damage_source: true,
            launch: input == Some(CastInput::Entity) || weapon,
            target_entity: input == Some(CastInput::Entity)
                || (input.is_none() && (weapon || def.cast_steps.is_empty())),
            bound_target: false,
            weapon_ground: weapon && input == Some(CastInput::Cell),
            owner_change: false,
        };
        let timer_ok =
            |actor, id, delay| ability_timer_supported(event_rules, template, actor, id, delay);
        let supports = |effect, staged: bool, in_area: bool| {
            let group = group_leaf(effect);
            let effect = group.unwrap_or(effect);
            let context = EffectContext {
                target_entity: context.target_entity || in_area,
                bound_target: group.is_some(),
                ..context
            };
            if let Effect::PlaceBlueprintAt(actor, destination) = effect {
                return !relocates
                    && !staged
                    && matches!(actor, ActorSelector::Self_ | ActorSelector::Source)
                    && destination == DestinationSelector::TargetCell
                    && input == Some(CastInput::Cell);
            }
            (!relocates
                || staged
                || !matches!(
                    effect,
                    Effect::DestroyEntity(_)
                        | Effect::EnterContainer(..)
                        | Effect::ExitContainer(_)
                        | Effect::AttachEntity(..)
                        | Effect::DetachEntity(_)
                        | Effect::PlaceBlueprint(_)
                        | Effect::TransformEntity(..)
                        | Effect::TransferOwner(..)
                        | Effect::RestoreOwner(_)
                        | Effect::ApplyImpulse { .. }
                ))
                && effect_supported(rules, event_rules, context, effect, timer_ok)
        };
        let mut ordinary = Vec::new();
        for (site, list) in lists {
            let list = if relocates {
                ordinary.clear();
                ordinary.extend(
                    list.iter()
                        .copied()
                        .filter(|e| !matches!(e, Effect::Relocate(..))),
                );
                ordinary.as_slice()
            } else {
                list
            };
            if let Some(problem) = validation.event_problem(rules, list, &supports) {
                return Some((site, problem));
            }
        }
        None
    };
    if def.cast_steps.is_empty() {
        return validate(
            (AbilityEffectSite::Effects, &[]),
            &def.effects,
            None,
            validation,
        );
    }
    for (index, id) in def.cast_steps.iter().enumerate() {
        let step = rules.cast_steps.get(id.0 as usize)?;
        let ending = if index + 1 == def.cast_steps.len() {
            &def.effects[..]
        } else {
            &[]
        };
        if let Some(problem) = validate(
            (AbilityEffectSite::CastStep(*id), &step.effects),
            ending,
            step.input,
            validation,
        ) {
            return Some(problem);
        }
    }
    None
}

impl Sim {
    pub(super) fn weapon_cast_operation(
        &self,
        event: Event,
        origin: EffectOrigin,
    ) -> Option<crate::operation_store::OperationHandle> {
        let EffectOrigin::Cast(id, stage) = origin else {
            return None;
        };
        self.find_executing_weapon_cast(event.source?, id, stage)
    }

    /// Attach a fee only when the action has an effect, preserving sequence
    /// barriers and charging preview work to the current topology budget.
    pub(super) fn attach_ability_debit(
        &mut self,
        event: Event,
        writes: &mut BucketWrites,
        lanes: &mut [sequence::Lane],
        debit: PendingWrite,
        external_gameplay: bool,
        derived: (usize, usize),
    ) -> BucketResult<bool> {
        let has_gameplay = if external_gameplay {
            true
        } else {
            let mut preview = DerivedBudget::new(event.depth, derived.0, derived.1);
            preview.topology_remaining = self.topology_work_remaining;
            let result = writes.preview_gameplay_writes(self, &mut preview, Some(debit), false);
            self.topology_work_remaining = preview.topology_remaining;
            result?
        };
        if has_gameplay {
            writes.pending.push(debit);
        } else if let Some(first) = lanes.first_mut() {
            first.initial_debit = Some(debit);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn reject_cast_no_effect<const TRACE: bool>(&mut self, cast: CastId, stage: u16) {
        self.reject_ability(AbilityDiagnosticKind::NoEffect);
        if TRACE {
            self.trace_cast_outcome(
                None,
                cast,
                stage,
                CastTraceOutcome::Rejected(AbilityDiagnosticKind::NoEffect),
            );
        }
    }

    pub(crate) fn execute_cast_step<const TRACE: bool>(
        &mut self,
        request: CastExecution<'_>,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> CastStepResult {
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(request.caster),
            source: Some(request.caster),
            caster_house: Some(request.house),
            target: request.target,
            target_cell: request.target_cell,
            depth: 0,
            sequence_parent: None,
        };
        let context = if TRACE {
            let previous = self.trace_open_bucket(event, true);
            self.trace_cast_stage(&request);
            previous
        } else {
            RuleTraceContext::default()
        };
        let result =
            self.execute_cast_step_in_bucket::<TRACE>(request, event, frame_derived, frame_fused);
        if TRACE {
            self.trace_context(context);
        }
        result
    }

    fn execute_cast_step_in_bucket<const TRACE: bool>(
        &mut self,
        request: CastExecution<'_>,
        event: Event,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> CastStepResult {
        if request.trigger.weapon().is_none()
            && let Some((payer, counter, amount)) = request.pay_on_cast
        {
            let target = payer.target();
            let Some(old) = self.counter_slot(target, counter) else {
                return CastStepResult::Rejected;
            };
            let Some(def) = self.rules.counters().get(counter.0 as usize) else {
                return CastStepResult::Rejected;
            };
            if amount <= 0 || i128::from(old) - i128::from(amount) < i128::from(def.min) {
                if TRACE {
                    self.trace_cast_outcome(
                        None,
                        request.id,
                        request.stage,
                        CastTraceOutcome::Blocked,
                    );
                }
                return CastStepResult::Blocked;
            }
        }
        let stage = usize::from(request.stage);
        let ability = &self.rules.abilities[request.ability.0 as usize];
        let final_stage = stage + 1 >= ability.cast_steps.len();
        let creates_product = final_stage && ability.produce_entity.is_some();
        let birth = if creates_product {
            match self.plan_ability_birth(
                request.caster,
                request.house,
                request.ability,
                request.target_cell,
                request.trigger,
            ) {
                Ok(Some(plan)) => Some(plan),
                Ok(None) | Err(()) => return CastStepResult::Blocked,
            }
        } else {
            None
        };
        let origin = EffectOrigin::Cast(request.id, request.stage);
        let mut writes = std::mem::take(&mut self.event_writes);
        let mut queue = std::mem::take(&mut self.chain);
        let mut budget = self.write_budget();
        let mut chain = ChainProgress::default();
        let mut lanes = Vec::new();
        let pending_before = self.damage.pending.len();
        let chains_before = self.damage.chains.len();
        let mut plan = None;
        let mut relocation_contacts = Vec::new();
        let mut blocked = false;
        let ability = &self.rules.abilities[request.ability.0 as usize];
        let local = ability
            .cast_steps
            .get(stage)
            .map_or(&[][..], |id| &self.rules.cast_steps[id.0 as usize].effects);
        let ending = if stage + 1 >= ability.cast_steps.len() {
            &ability.effects[..]
        } else {
            &[]
        };
        let needs_firepower = request.target.is_some()
            || request.trigger.weapon().is_some() && request.target_cell.is_some()
            || (!request.captured.is_empty() && (!local.is_empty() || !ending.is_empty()));
        let result = needs_firepower
            .then(|| {
                self.combined_modifier_bounded(
                    request.caster,
                    ModifierKind::WeaponDamage,
                    &mut budget.effects,
                )
                .map_err(|()| (origin, DiagnosticKind::EffectWorkLimit))
            })
            .transpose()
            .and_then(|firepower| {
                for effects in [local, ending] {
                    self.collect_effect_list(
                        event,
                        origin,
                        effects,
                        &mut writes.leaves,
                        &mut lanes,
                        &mut budget.effects,
                    )?;
                }
                if !lanes.is_empty() {
                    let captured = std::sync::Arc::from(request.captured);
                    for lane in &mut lanes {
                        lane.captured = Some(std::sync::Arc::clone(&captured));
                    }
                }
                Ok(firepower)
            })
            .and_then(|firepower| {
                let original = std::mem::take(&mut writes.leaves);
                for (rule, effect, context) in original {
                    if matches!(effect, Effect::Relocate(..)) {
                        let Some(cell) = request.target_cell else {
                            blocked = true;
                            continue;
                        };
                        let mut birth_leases = Vec::new();
                        if let Some(birth) = &birth
                            && let Some(lease) = birth.lease
                        {
                            let access =
                                self.ground_access_for_template(birth.template, request.house);
                            birth_leases.push((lease, access));
                            if let Some(cells) = self.template_cells(birth.template, lease.cell) {
                                birth_leases.extend(
                                    cells.into_iter().filter(|cell| *cell != lease.cell).map(
                                        |cell| {
                                            (
                                                crate::movement::CellLease {
                                                    cell,
                                                    slot: crate::movement::SubSlot::Whole,
                                                },
                                                access,
                                            )
                                        },
                                    ),
                                );
                            }
                        }
                        plan =
                            self.plan_relocation_with_birth(request.captured, cell, &birth_leases);
                        blocked |= plan.as_ref().is_none_or(Vec::is_empty);
                    } else {
                        writes.leaves.push((rule, effect, context));
                    }
                }
                if blocked {
                    return Ok(firepower);
                }
                self.collect_leaves_with_group(
                    event,
                    &mut writes,
                    &mut budget,
                    Some(request.captured),
                )?;
                if plan.is_some()
                    && let Some(rule) = writes.pending.iter().find_map(|write| write.impulse_rule())
                {
                    return Err((rule, DiagnosticKind::InvalidTopology));
                }
                let mut claims = Vec::new();
                for write in &writes.pending {
                    let Some((entity, cell, rule)) = write.place_at_target() else {
                        continue;
                    };
                    let mut remaining = self.topology_work_remaining;
                    let preview = self.check_place_at_bounded(entity, cell, &mut remaining);
                    self.topology_work_remaining = remaining;
                    match preview {
                        Ok(Some(cells)) => claims.extend(cells),
                        Ok(None) => blocked = true,
                        Err(crate::topology::preflight::TopologyPreflightError::Budget) => {
                            return Err((rule, DiagnosticKind::TopologyWorkLimit));
                        }
                        Err(crate::topology::preflight::TopologyPreflightError::Invalid) => {
                            return Err((rule, DiagnosticKind::InvalidTopology));
                        }
                    }
                }
                claims.sort_unstable();
                blocked |= claims.windows(2).any(|cells| cells[0] == cells[1]);
                Ok(firepower)
            });
        let ground_impact = request.trigger.weapon().is_some()
            && request.target.is_none()
            && request.target_cell.is_some()
            && budget.ground_impact;
        self.save_write_budget(budget);
        if blocked && result.is_ok() {
            writes.clear();
            self.event_writes = writes;
            self.chain = queue;
            if TRACE {
                self.trace_cast_outcome(None, request.id, request.stage, CastTraceOutcome::Blocked);
            }
            return CastStepResult::Blocked;
        }
        let mut no_effect = false;
        let mut waiting_funds = false;
        let mut weapon_gameplay = false;
        let weapon_operation = self.weapon_cast_operation(event, origin);
        let snapshot = weapon_operation.and_then(|op| self.capture_weapon_commit(op));
        let result = result.and_then(|firepower| {
            let debit = request.pay_on_cast.map(|(payer, counter, amount)| {
                PendingWrite::ability_debit(event, origin, payer.target(), counter, amount)
            });
            if request.trigger.weapon().is_some() {
                let can_pay = weapon_operation.is_none_or(|op| self.weapon_cast_can_pay(op));
                let mut preview =
                    DerivedBudget::new(event.depth, chain.status.derived, *frame_derived);
                preview.topology_remaining = self.topology_work_remaining;
                let effective = if plan.is_some() || birth.is_some() || ground_impact {
                    Ok(true)
                } else {
                    writes.preview_gameplay_writes(
                        self,
                        &mut preview,
                        if can_pay { debit } else { None },
                        true,
                    )
                };
                self.topology_work_remaining = preview.topology_remaining;
                weapon_gameplay = effective?;
                if weapon_gameplay {
                    if let Some(op) = weapon_operation
                        && debit.is_some()
                        && !can_pay
                        && self.wait_weapon_cast_payment(op)
                    {
                        waiting_funds = true;
                        return Ok(None);
                    }
                    if let Some(debit) = debit {
                        writes.pending.push(debit);
                    }
                } else {
                    writes.pending.clear();
                    if let (Some(debit), Some(first)) = (debit, lanes.first_mut()) {
                        first.initial_debit = Some(debit);
                    }
                }
            } else if let Some(debit) = debit {
                let attached = self.attach_ability_debit(
                    event,
                    &mut writes,
                    &mut lanes,
                    debit,
                    plan.is_some()
                        || birth.is_some()
                        || ground_impact
                        || request.had_prior_weapon_effect,
                    (chain.status.derived, *frame_derived),
                )?;
                if !attached {
                    no_effect = true;
                    return Ok(None);
                }
            }
            if let Some(relocation) = &plan {
                let arrivals: Vec<_> = relocation
                    .iter()
                    .copied()
                    .filter(|&(entity, cell, _)| {
                        self.position_slot(entity)
                            .is_some_and(|position| position.cell_floor() != cell)
                    })
                    .map(|(entity, cell, _)| (entity, cell))
                    .collect();
                let departures: Vec<_> = arrivals.iter().map(|&(entity, _)| entity).collect();
                let mut remaining = self.topology_work_remaining;
                let contacts =
                    self.cell_contact_batch(&departures, &arrivals, Some(event), &mut remaining);
                self.topology_work_remaining = remaining;
                relocation_contacts =
                    contacts.map_err(|()| (origin, DiagnosticKind::TopologyWorkLimit))?;
            }
            self.commit_operation::<TRACE>(super::operation::OperationBucket {
                context: EventContext { event, firepower },
                writes: &mut writes,
                lanes,
                queue: &mut queue,
                chain: &mut chain,
                frame_derived,
                relocation_contacts: Some((relocation_contacts.len(), origin)),
                relocation_cells: plan.as_deref().unwrap_or(&[]),
                birth: birth.as_ref().map(|plan| super::operation::OperationBirth {
                    caster: request.caster,
                    house: request.house,
                    ability: request.ability,
                    target: request.target,
                    plan,
                }),
            })
        });
        let effective_writes = if request.trigger.weapon().is_some() {
            weapon_gameplay
        } else {
            !writes.pending.is_empty()
        };
        writes.clear();
        self.event_writes = writes;
        if waiting_funds {
            self.chain = queue;
            return CastStepResult::Blocked;
        }
        if no_effect {
            self.chain = queue;
            self.reject_cast_no_effect::<TRACE>(request.id, request.stage);
            return CastStepResult::Rejected;
        }
        let (immediate, born) = match result {
            Ok(Some((committed, born))) => {
                let immediate = if request.trigger.weapon().is_some() {
                    effective_writes || ground_impact || plan.is_some() || born.is_some()
                } else {
                    committed || plan.is_some() || born.is_some()
                };
                (immediate, born)
            }
            Ok(None) => {
                self.chain = queue;
                return CastStepResult::Blocked;
            }
            Err(error) => {
                self.fail_bucket::<TRACE>(error, &mut chain, frame_fused);
                self.chain = queue;
                return CastStepResult::Rejected;
            }
        };
        let did_relocate = plan.is_some();
        if let Some(plan) = plan {
            self.commit_relocation(&plan);
            queue.extend(relocation_contacts);
        }
        if immediate && let Some(op) = weapon_operation {
            self.commit_weapon_cast_effect(op);
        }
        if let Some(child) = born {
            self.complete_queued_birth_before_notify(request.caster, request.id);
            self.notify_ability_birth::<TRACE>(
                crate::production::ProducedNotice::new(
                    request.caster,
                    child,
                    request.house,
                    request.ability,
                    request.trigger.weapon().is_none(),
                ),
                frame_derived,
                frame_fused,
            );
        }
        if TRACE && immediate {
            self.trace_cast_outcome(None, request.id, request.stage, CastTraceOutcome::Committed);
        }
        let diagnostics_before = self.ability_diagnostics().len();
        self.drain_queue::<TRACE>(&mut queue, &[], frame_derived, frame_fused, &mut chain);
        queue.clear();
        self.chain = queue;
        let simple_weapon = request.trigger.weapon().is_some()
            && self.rules.abilities[request.ability.0 as usize]
                .cast_steps
                .is_empty();
        let staged = if simple_weapon {
            self.settle_after_root::<TRACE>(
                pending_before,
                chains_before,
                chain.token,
                frame_derived,
                frame_fused,
            )
        } else {
            self.settle_own_hits::<TRACE>(
                pending_before,
                chains_before,
                chain.token,
                frame_derived,
                frame_fused,
            )
        };
        if !request.had_prior_weapon_effect
            && let Some(op) = weapon_operation
            && self.weapon_cast_effectful(op)
        {
            self.finish_weapon_operation::<TRACE>(op, snapshot, frame_derived, frame_fused);
        }
        if weapon_operation.is_some_and(|op| {
            self.operation_store
                .get(op)
                .is_some_and(|r| r.waiting_for_funds)
        }) {
            return CastStepResult::Blocked;
        }
        if !immediate {
            if !staged {
                if request.trigger.weapon().is_some()
                    && (!final_stage || request.had_prior_weapon_effect)
                    && !*frame_fused
                    && self.ability_diagnostics().len() == diagnostics_before
                {
                    return CastStepResult::CompletedEmpty;
                }
                if (request.pay_on_cast.is_some() || request.trigger.weapon().is_some())
                    && !*frame_fused
                    && self.ability_diagnostics().len() == diagnostics_before
                {
                    self.reject_cast_no_effect::<TRACE>(request.id, request.stage);
                }
                return CastStepResult::Rejected;
            }
            if TRACE {
                self.trace_cast_outcome(
                    None,
                    request.id,
                    request.stage,
                    CastTraceOutcome::Committed,
                );
            }
        }
        if request.trigger.weapon().is_some()
            && !effective_writes
            && !did_relocate
            && born.is_none()
            && !ground_impact
            && !staged
        {
            CastStepResult::CompletedEmpty
        } else {
            CastStepResult::Completed
        }
    }
}

#[cfg(test)]
mod tests;
