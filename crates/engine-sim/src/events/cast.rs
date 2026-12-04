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
    let def = rules.abilities.get(ability.0 as usize)?;
    let validate = |stage: (AbilityEffectSite, &[Effect]),
                    ending: &[Effect],
                    input,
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
            launch: input == Some(CastInput::Entity),
        };
        let timer_ok =
            |actor, id, delay| ability_timer_supported(event_rules, template, actor, id, delay);
        let supports = |effect, staged: bool| {
            let effect = group_leaf(effect).unwrap_or(effect);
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

struct CastBucket<'a, 'b> {
    request: &'a CastExecution<'b>,
    birth: Option<&'a crate::production::AbilityBirthPlan>,
    event: EventContext,
}

impl Sim {
    fn commit_cast_bucket_with_birth<const TRACE: bool>(
        &mut self,
        cast: CastBucket<'_, '_>,
        writes: &mut BucketWrites,
        lanes: Vec<sequence::Lane>,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
        frame_derived: &mut usize,
    ) -> BucketResult<Option<(bool, Option<SlotHandle>)>> {
        let CastBucket {
            request,
            birth,
            event: context,
        } = cast;
        let Some(birth) = birth else {
            return self
                .commit_bucket::<TRACE>(context, writes, lanes, queue, chain, frame_derived)
                .map(|committed| Some((committed, None)));
        };
        let mut budget =
            DerivedBudget::new(context.event.depth, chain.status.derived, *frame_derived);
        budget.topology_remaining = self.topology_work_remaining;
        if let Some(lane) = lanes.first() {
            budget.reserve(lane.rule)?;
        }
        let prepared = self.prepare_writes(&mut writes.pending, &mut budget, context.firepower);
        self.topology_work_remaining = budget.topology_remaining;
        let prepared = prepared?;
        let fits = writes.birth_fits(
            self,
            birth,
            &prepared.topology,
            &mut budget,
            EffectOrigin::Cast(request.id, request.stage),
        );
        self.topology_work_remaining = budget.topology_remaining;
        if !fits? {
            return Ok(None);
        }
        let committed = lanes.is_empty() || !writes.pending.is_empty();
        chain.status.derived += budget.reserved;
        *frame_derived += budget.reserved;
        self.damage.remaining = prepared.remaining;
        let mut authorized = self.authorize_prepared_writes(prepared);
        let child = self.materialize_ability_birth(
            request.caster,
            request.house,
            request.ability,
            birth,
            request.target,
        );
        let mut commit_context = context;
        if !lanes.is_empty() {
            let token = chain.token(&mut self.damage);
            let id = self.sequences.push(
                sequence::Group::new(context, lanes, token),
                context.event.sequence_parent,
            );
            commit_context.event.sequence_parent = Some(id);
        }
        authorized.retired.push(child);
        self.commit_writes::<TRACE>(
            &writes.pending,
            &mut authorized,
            commit_context,
            queue,
            chain,
        );
        Ok(Some((committed, Some(child))))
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
            let result = writes.preview_gameplay_writes(self, &mut preview, debit);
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
        if let Some((counter, amount)) = request.pay_on_cast {
            let target = SlotTarget::House(request.house);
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
        let creates_product =
            stage + 1 >= ability.cast_steps.len() && ability.produce_entity.is_some();
        let birth = if creates_product {
            match self.plan_ability_birth(request.caster, request.ability, request.target_cell) {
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
                        plan = self.plan_relocation(request.captured, cell);
                        blocked |= plan.as_ref().is_none_or(Vec::is_empty);
                    } else {
                        writes.leaves.push((rule, effect, context));
                    }
                }
                if blocked {
                    return Ok(firepower);
                }
                if let (Some(relocation), Some(birth)) = (&plan, &birth)
                    && relocation
                        .iter()
                        .any(|(_, cell)| birth.claims.contains(cell))
                {
                    blocked = true;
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
        let result = result.and_then(|firepower| {
            if let Some((counter, amount)) = request.pay_on_cast {
                let debit = PendingWrite::ability_debit(
                    event,
                    origin,
                    SlotTarget::House(request.house),
                    counter,
                    amount,
                );
                if !self.attach_ability_debit(
                    event,
                    &mut writes,
                    &mut lanes,
                    debit,
                    plan.is_some() || birth.is_some(),
                    (chain.status.derived, *frame_derived),
                )? {
                    no_effect = true;
                    return Ok(None);
                }
            }
            self.commit_cast_bucket_with_birth::<TRACE>(
                CastBucket {
                    request: &request,
                    birth: birth.as_ref(),
                    event: EventContext { event, firepower },
                },
                &mut writes,
                lanes,
                &mut queue,
                &mut chain,
                frame_derived,
            )
        });
        writes.clear();
        self.event_writes = writes;
        if no_effect {
            self.chain = queue;
            self.reject_cast_no_effect::<TRACE>(request.id, request.stage);
            return CastStepResult::Rejected;
        }
        let (immediate, born) = match result {
            Ok(Some((committed, born))) => (committed || plan.is_some() || born.is_some(), born),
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
        if let Some(plan) = plan {
            self.commit_relocation(&plan);
        }
        if let Some(child) = born {
            self.complete_queued_birth_before_notify(request.caster, request.id);
            self.notify_ability_birth::<TRACE>(
                request.caster,
                child,
                request.house,
                request.ability,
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
        let staged = self.settle_own_hits::<TRACE>(
            pending_before,
            chains_before,
            chain.token,
            frame_derived,
            frame_fused,
        );
        if !immediate {
            if !staged {
                if request.pay_on_cast.is_some()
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
        CastStepResult::Completed
    }
}

#[cfg(test)]
mod tests;
