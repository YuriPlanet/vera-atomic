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
    fn reject_cast_no_effect(&mut self, cast: CastId, stage: u16) {
        self.reject_ability(AbilityDiagnosticKind::NoEffect);
        self.trace_cast_outcome(
            cast,
            stage,
            CastTraceOutcome::Rejected(AbilityDiagnosticKind::NoEffect),
        );
    }

    pub(crate) fn execute_cast_step(
        &mut self,
        request: CastExecution<'_>,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> CastStepResult {
        self.trace_cast_stage(&request);
        if let Some((counter, amount)) = request.pay_on_cast {
            let target = SlotTarget::House(request.house);
            let Some(old) = self.counter_slot(target, counter) else {
                return CastStepResult::Rejected;
            };
            let Some(def) = self.rules.counters().get(counter.0 as usize) else {
                return CastStepResult::Rejected;
            };
            if amount <= 0 || i128::from(old) - i128::from(amount) < i128::from(def.min) {
                self.trace_cast_outcome(request.id, request.stage, CastTraceOutcome::Blocked);
                return CastStepResult::Blocked;
            }
        }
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
        let stage = usize::from(request.stage);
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
                self.collect_leaves_with_group(
                    event,
                    &mut writes,
                    &mut budget,
                    Some(request.captured),
                )?;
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
            self.trace_cast_outcome(request.id, request.stage, CastTraceOutcome::Blocked);
            return CastStepResult::Blocked;
        }
        let mut no_effect = false;
        let result = result.and_then(|firepower| {
            if let Some((counter, amount)) = request.pay_on_cast {
                let debit = PendingWrite::cast_debit(event, origin, request.house, counter, amount);
                let has_gameplay = if plan.is_some() {
                    true
                } else {
                    let mut preview =
                        DerivedBudget::new(event.depth, chain.status.derived, *frame_derived);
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
                    no_effect = true;
                    return Ok(false);
                }
            }
            self.commit_bucket(
                EventContext { event, firepower },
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
            self.reject_cast_no_effect(request.id, request.stage);
            return CastStepResult::Rejected;
        }
        let immediate = match result {
            Ok(committed) => committed || plan.is_some(),
            Err(error) => {
                self.fail_bucket(error, &mut chain, frame_fused);
                self.chain = queue;
                return CastStepResult::Rejected;
            }
        };
        if let Some(plan) = plan {
            self.commit_relocation(&plan);
        }
        if immediate {
            self.trace_cast_outcome(request.id, request.stage, CastTraceOutcome::Committed);
        }
        let diagnostics_before = self.ability_diagnostics().len();
        self.drain_queue(&mut queue, &[], frame_derived, frame_fused, &mut chain);
        queue.clear();
        self.chain = queue;
        let staged = self.settle_own_hits(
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
                    self.reject_cast_no_effect(request.id, request.stage);
                }
                return CastStepResult::Rejected;
            }
            self.trace_cast_outcome(request.id, request.stage, CastTraceOutcome::Committed);
        }
        CastStepResult::Completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_budget_exhaustion_is_an_error_and_does_not_charge() {
        let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAbilities=Use\n\
[Ability:Use]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(5)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)\n";
        let compiled = engine_schema::compile_ini("placement-budget.ini", ini).unwrap();
        let template = compiled.symbols.template("Plan").unwrap();
        let ability = compiled.symbols.ability("Use").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let map = std::sync::Arc::new(
            engine_map::StaticMap::from_cells(
                (0..2)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            engine_map::TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        let caster = sim.registry.get(entity).unwrap();
        sim.topology_work_remaining = 0;
        let mut derived = 0;
        let mut fused = false;
        assert_eq!(
            sim.execute_cast_step(
                CastExecution {
                    id: CastId(0),
                    caster,
                    house: HouseId(0),
                    ability,
                    stage: 0,
                    target: None,
                    target_cell: Some(CellCoord { x: 1, y: 0 }),
                    captured: &[],
                    pay_on_cast: Some((money, 5)),
                },
                &mut derived,
                &mut fused
            ),
            CastStepResult::Rejected
        );
        assert!(!fused);
        assert!(
            sim.ability_diagnostics().iter().any(|d| d.kind
                == AbilityDiagnosticKind::EffectFailure(DiagnosticKind::TopologyWorkLimit))
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), money),
            Some(100)
        );
        assert_eq!(sim.is_blueprint_pending(entity), Some(true));
    }

    #[test]
    fn paid_topology_preflight_charges_shared_frame_work_on_success_and_failure() {
        for sequence in [false, true] {
            for (op, work, expected, remaining) in [
                ("Eff_RecordOwner(Self)", 1, CastStepResult::Rejected, 0),
                ("Eff_RecordOwner(Self)", 2, CastStepResult::Completed, 0),
                ("Eff_RestoreOwner(Self)", 2, CastStepResult::Rejected, 1),
            ] {
                let effect = if sequence { "Chain" } else { op };
                let ini = format!(
                    "\
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Entity:Caster]
Abilities=Use
[Ability:Use]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects={effect}
[Effect:Chain]
Sequence=Leaf
[Effect:Leaf]
Op={op}
"
                );
                let compiled = engine_schema::compile_ini("paid-topology.ini", &ini).unwrap();
                let template = compiled.symbols.template("Caster").unwrap();
                let ability = compiled.symbols.ability("Use").unwrap();
                let money = compiled.symbols.counter("Money").unwrap();
                let map = std::sync::Arc::new(
                    engine_map::StaticMap::from_cells(vec![(
                        CellCoord { x: 0, y: 0 },
                        engine_map::TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )])
                    .unwrap(),
                );
                let mut sim = Sim::try_new_on_map(
                    compiled.rules,
                    vec![HouseSetup {
                        side: 0,
                        alliance: 0,
                    }],
                    map,
                )
                .unwrap();
                sim.step(&[Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: Position {
                        x: SimFixed::from_bits(1 << 31),
                        y: SimFixed::from_bits(1 << 31),
                    },
                }])
                .unwrap();
                let entity = sim.entities().next().unwrap();
                let caster = sim.registry.get(entity).unwrap();
                sim.topology_work_remaining = work;
                let mut derived = 0;
                let mut fused = false;
                assert_eq!(
                    sim.execute_cast_step(
                        CastExecution {
                            id: CastId(0),
                            caster,
                            house: HouseId(0),
                            ability,
                            stage: 0,
                            target: None,
                            target_cell: None,
                            captured: &[],
                            pay_on_cast: Some((money, 5)),
                        },
                        &mut derived,
                        &mut fused
                    ),
                    expected,
                    "{sequence} {op} {work}"
                );
                assert_eq!(
                    sim.topology_work_remaining, remaining,
                    "{sequence} {op} {work}"
                );
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(0)), money),
                    Some(if expected == CastStepResult::Completed {
                        95
                    } else {
                        100
                    })
                );
                assert_eq!(
                    sim.saved_owner(caster),
                    (expected == CastStepResult::Completed).then_some(HouseId(0))
                );
                if op == "Eff_RestoreOwner(Self)" {
                    assert_eq!(
                        sim.execute_cast_step(
                            CastExecution {
                                id: CastId(1),
                                caster,
                                house: HouseId(0),
                                ability,
                                stage: 0,
                                target: None,
                                target_cell: None,
                                captured: &[],
                                pay_on_cast: Some((money, 5)),
                            },
                            &mut derived,
                            &mut fused
                        ),
                        CastStepResult::Rejected
                    );
                    assert_eq!(sim.topology_work_remaining, 0);
                    assert_eq!(
                        sim.counter(ScopeTarget::House(HouseId(0)), money),
                        Some(100)
                    );
                }
            }
        }
    }

    #[test]
    fn group_expansion_budget_failure_discards_the_whole_stage() {
        let ini = "\
[Tag:Mark]
[Entity:Caster]
Abilities=Use
[Entity:Victim]
[Ability:Use]
TriggerMode=Active
Effects=Eff_SetTag(Self,Mark,true),Eff_SetTag(TargetGroup,Mark,true)
";
        let compiled = engine_schema::compile_ini("group-budget.ini", ini).unwrap();
        let caster_type = compiled.symbols.template("Caster").unwrap();
        let victim_type = compiled.symbols.template("Victim").unwrap();
        let ability = compiled.symbols.ability("Use").unwrap();
        let tag = compiled.symbols.tag("Mark").unwrap();
        let map = std::sync::Arc::new(
            engine_map::StaticMap::from_cells(
                (0..3)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            engine_map::TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        };
        sim.step(&[
            spawn(caster_type, 0),
            spawn(victim_type, 1),
            spawn(victim_type, 2),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let caster = sim.registry.get(ids[0]).unwrap();
        let captured: Vec<_> = ids[1..]
            .iter()
            .map(|&id| (sim.registry.get(id).unwrap(), 0, 0))
            .collect();
        sim.effect_work_remaining = 2;
        let mut derived = 0;
        let mut fused = false;
        assert_eq!(
            sim.execute_cast_step(
                CastExecution {
                    id: CastId(0),
                    caster,
                    house: HouseId(0),
                    ability,
                    stage: 0,
                    target: None,
                    target_cell: None,
                    captured: &captured,
                    pay_on_cast: None,
                },
                &mut derived,
                &mut fused
            ),
            CastStepResult::Rejected
        );
        assert!(!fused);
        assert!(sim.ability_diagnostics().iter().any(|diagnostic| matches!(
            diagnostic.kind,
            AbilityDiagnosticKind::EffectFailure(DiagnosticKind::EffectWorkLimit)
        )));
        for entity in ids {
            assert!(!sim.has_tag(ScopeTarget::Entity(entity), tag));
        }
    }

    #[test]
    fn cast_with_no_effective_root_writes_charges_in_its_first_committed_stage() {
        let ini = "\
[Entity:Caster]
Components=Abilities,Counters,Vitality
Abilities=Use,HealOnly
Counters=Fired
Vitality.MaxHP=10
[Counter:Fired]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Money]
Scope=House
Min=0
Max=10
Initial=10
[Ability:Use]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects=Eff_Heal(Self,1),Fire
[Effect:Fire]
Sequence=Mark
[Effect:Mark]
Op=Eff_AddCounter(Self,Fired,1)
[Ability:HealOnly]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(5)
Effects=Eff_Heal(Self,1)";
        let compiled = engine_schema::compile_ini("sequence-cost.ini", ini).unwrap();
        let template = compiled.symbols.template("Caster").unwrap();
        let ability = compiled.symbols.ability("Use").unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let fired = compiled.symbols.counter("Fired").unwrap();
        let house = HouseId(0);
        let map = std::sync::Arc::new(
            engine_map::StaticMap::from_cells(vec![(
                CellCoord { x: 0, y: 0 },
                engine_map::TerrainCell {
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )])
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template,
            house,
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let caster = sim.entities().next().unwrap();
        let handle = sim.registry.get(caster).unwrap();
        let request = || CastExecution {
            id: CastId(0),
            caster: handle,
            house,
            ability,
            stage: 0,
            target: None,
            target_cell: None,
            captured: &[],
            pay_on_cast: Some((money, 5)),
        };
        sim.set_rule_trace_enabled(true);
        let mut derived = MAX_FRAME_DERIVED_EVENTS - 2;
        let mut fused = false;
        assert_eq!(
            sim.execute_cast_step(request(), &mut derived, &mut fused),
            CastStepResult::Rejected
        );
        assert!(fused);
        assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(10));
        assert_eq!(sim.counter(ScopeTarget::Entity(caster), fired), Some(0));
        assert!(sim.rule_trace().iter().any(|record| matches!(
            record.event,
            RuleTraceEvent::Outcome {
                outcome: CastTraceOutcome::Rejected(AbilityDiagnosticKind::EffectFailure(
                    DiagnosticKind::FrameEventLimit
                )),
                ..
            }
        )));

        derived = 0;
        fused = false;
        assert_eq!(
            sim.execute_cast_step(request(), &mut derived, &mut fused),
            CastStepResult::Completed
        );
        assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(5));
        assert_eq!(sim.counter(ScopeTarget::Entity(caster), fired), Some(1));
        let heal = compiled.symbols.ability("HealOnly").unwrap();
        assert_eq!(
            sim.execute_cast_step(
                CastExecution {
                    id: CastId(1),
                    ability: heal,
                    ..request()
                },
                &mut derived,
                &mut fused,
            ),
            CastStepResult::Rejected
        );
        assert_eq!(sim.counter(ScopeTarget::House(house), money), Some(5));
        assert!(
            sim.ability_diagnostics()
                .iter()
                .any(|d| d.kind == AbilityDiagnosticKind::NoEffect)
        );
    }
}
