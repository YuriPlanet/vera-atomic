// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn execute_cast_step_in_bucket<const TRACE: bool>(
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
                                                    surface: engine_map::SurfaceId(0),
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
