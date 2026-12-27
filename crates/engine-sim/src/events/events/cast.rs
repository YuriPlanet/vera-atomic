// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod execution;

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
    cast_effect_problem_for(
        rules,
        event_rules,
        Some(template),
        ability,
        validation,
        false,
    )
}

pub(super) fn weapon_cast_effect_problem(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    ability: AbilityId,
    validation: &mut effects::EventValidation,
) -> Option<(AbilityEffectSite, RuntimeUnsupportedEffect)> {
    cast_effect_problem_for(
        rules,
        event_rules,
        Some(template),
        ability,
        validation,
        true,
    )
}

pub(super) fn cast_effect_problem_for(
    rules: &Rules,
    event_rules: &EventRules,
    template: Option<TemplateId>,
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
        let mut previous = false;
        for (site, list) in lists {
            for &effect in list {
                if let Effect::SearchArea(ActorSelector::PreviousCell, _, _) = effect {
                    previous = true;
                    if !matches!(site, AbilityEffectSite::CastStep(id) if matches!(rules.cast_steps[id.0 as usize].capture,engine_schema::CapturePlan::Previous(_)))
                    {
                        return Some((
                            site,
                            RuntimeUnsupportedEffect::Operation {
                                operation: effect,
                                named: None,
                            },
                        ));
                    }
                }
                if let Effect::Relocate(actor, destination, mode) = effect {
                    let missing_group = mode != engine_schema::RelocationMode::Atomic
                        && !matches!(site,AbilityEffectSite::CastStep(id) if rules.cast_steps[id.0 as usize].capture.area().is_some());
                    if actor != ActorSelector::TargetGroup
                        || destination != DestinationSelector::TargetCell
                        || input != Some(CastInput::Cell)
                        || relocates
                        || missing_group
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
            entity_subject: template.is_some(),
            target_point: template.is_some() || input.is_some(),
            damage_values: false,
            self_damage_source: template.is_some(),
            launch: template.is_some() && (input.is_some() || weapon),
            target_entity: input == Some(CastInput::Entity)
                || (input.is_none() && (weapon || template.is_some() && def.cast_steps.is_empty())),
            bound_target: false,
            in_area: false,
            owner_change: false,
        };
        let timer_ok =
            |actor, id, delay| ability_timer_supported(event_rules, template, actor, id, delay);
        let supports = |effect, staged: bool, in_area: bool, mismatch: bool| {
            let group = group_leaf(effect);
            if mismatch && (staged || group.is_some()) {
                return false;
            }
            let effect = group.unwrap_or(effect);
            let context = EffectContext {
                target_entity: context.target_entity || in_area || mismatch,
                bound_target: group.is_some(),
                in_area,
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
                        | Effect::ExitContainer(..)
                        | Effect::AttachEntity(..)
                        | Effect::DetachEntity(..)
                        | Effect::PlaceBlueprint(_)
                        | Effect::TransformEntity(..)
                        | Effect::TransferToTaggedHouse(..)
                        | Effect::BindOwner(..)
                        | Effect::ClaimOwner(..)
                        | Effect::ReleaseOwners(_)
                        | Effect::TransferOwner(..)
                        | Effect::RestoreOwner(_)
                        | Effect::ApplyImpulse { .. }
                ))
                && effect_supported(rules, event_rules, context, effect, timer_ok)
        };
        let mut ordinary = Vec::new();
        for (site, list) in lists {
            for &op in list {
                if let Effect::Relocate(
                    _,
                    _,
                    engine_schema::RelocationMode::AvailableOnMismatch(id),
                ) = op
                    && let Some(problem) =
                        validation.event_problem(rules, &[Effect::Ref(id)], &|op, staged, area| {
                            supports(op, staged, area, true)
                        })
                {
                    return Some((site, problem));
                }
            }
            let list = if relocates || previous {
                ordinary.clear();
                ordinary.extend(
                    list.iter()
                        .copied()
                        .filter(|e| !matches!(e, Effect::Relocate(..)))
                        .map(|e| match e {
                            Effect::SearchArea(ActorSelector::PreviousCell, area, child) => {
                                Effect::SearchArea(ActorSelector::TargetCell, area, child)
                            }
                            other => other,
                        }),
                );
                ordinary.as_slice()
            } else {
                list
            };
            if let Some(problem) = validation.event_problem(rules, list, &|op, staged, area| {
                supports(op, staged, area, false)
            }) {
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
    pub(super) fn cast_operation(
        &self,
        event: Event,
        origin: EffectOrigin,
    ) -> Option<crate::operation_store::OperationHandle> {
        let EffectOrigin::Cast(id, stage, _) = origin else {
            return None;
        };
        let actor = match event.subject {
            SlotTarget::House(h) => CastActor::House(h),
            _ => CastActor::Entity(event.source?),
        };
        self.find_executing_cast(actor, id, stage)
    }
    pub(super) fn weapon_cast_operation(
        &self,
        event: Event,
        origin: EffectOrigin,
    ) -> Option<crate::operation_store::OperationHandle> {
        self.cast_operation(event, origin).filter(|&op| {
            self.rules.abilities[self.operation_store.record(op).ability.0 as usize]
                .search_area
                .is_some()
        })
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
            subject: request.caster.target(),
            source: request.caster.entity(),
            caster_house: Some(request.house),
            target: request.target,
            target_cell: request.target_cell,
            target_surface: request.target_surface,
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
}

#[cfg(test)]
mod tests;
