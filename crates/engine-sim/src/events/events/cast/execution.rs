// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::operation::Settlement;
use super::*;

impl Sim {
    pub(super) fn execute_cast_step_in_bucket<const TRACE: bool>(
        &mut self,
        request: CastExecution<'_>,
        event: Event,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) -> CastStepResult {
        let targeted = self.rules.abilities[request.ability.0 as usize]
            .search_area
            .is_some();
        let cast_operation = self.operation_store.casts.find(request.caster, request.id);
        if !targeted
            && cast_operation.is_none()
            && let Some((payer, counter, amount)) = request.pay_on_cast
            && (amount <= 0
                || !self.can_fund_ability(
                    request.ability,
                    Some(payer),
                    engine_schema::AbilityCost { counter, amount },
                ))
        {
            if TRACE {
                self.trace_cast_outcome(None, request.id, request.stage, CastTraceOutcome::Blocked);
            }
            return CastStepResult::Blocked;
        }
        let stage = usize::from(request.stage);
        let ability = &self.rules.abilities[request.ability.0 as usize];
        let final_stage = stage + 1 >= ability.cast_steps.len();
        let creates_product = final_stage && ability.produce_entity.is_some();
        let birth = if creates_product {
            match self.plan_ability_birth(
                request.caster.entity().expect("entity product"),
                request.house,
                request.ability,
                request.target_cell,
                request.target_surface,
                cast_operation.map(|op| self.operation_store.record(op).trigger),
            ) {
                Ok(Some(plan)) => Some(plan),
                Ok(None) => return CastStepResult::WaitingExit,
                Err(()) => return CastStepResult::Deferred,
            }
        } else {
            None
        };
        let origin = EffectOrigin::Cast(request.id, request.stage, request.ability);
        let mut writes = std::mem::take(&mut self.event_writes);
        let mut queue = std::mem::take(&mut self.chain);
        let mut budget = self.write_budget();
        let mut chain = ChainProgress::default();
        let mut lanes = Vec::new();
        let pending_before = self.damage.pending.len();
        let chains_before = self.damage.chains.len();
        let mut plan = None;
        let mut terminal_landings = Vec::new();
        let first_observation = self.presentation_events().len();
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
            || request.target_cell.is_some()
                && (targeted || !local.is_empty() || !ending.is_empty())
            || (!request.captured.is_empty() && (!local.is_empty() || !ending.is_empty()));
        let result = request
            .caster
            .entity()
            .filter(|_| needs_firepower)
            .map(|shooter| {
                self.combined_modifier_bounded(
                    shooter,
                    ModifierKind::WeaponDamage,
                    &mut budget.effects,
                )
                .map(|base| self.weapon_firepower(shooter, base))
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
                    if let Effect::SearchArea(ActorSelector::PreviousCell, area, child) = effect {
                        let mut origin_event = context;
                        let (cell, surface) = match request.previous {
                            Some(crate::AbilityTarget::Cell(cell)) => (cell, None),
                            Some(crate::AbilityTarget::Surface(target)) => {
                                (target.node.cell, Some(target))
                            }
                            _ => {
                                blocked = true;
                                continue;
                            }
                        };
                        origin_event.target_cell = Some(cell);
                        origin_event.target_surface = surface;
                        writes.leaves.push((
                            rule,
                            Effect::SearchArea(ActorSelector::TargetCell, area, child),
                            origin_event,
                        ));
                    } else if let Effect::Relocate(_, _, mode) = effect {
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
                                                    surface: lease.surface,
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
                        let node = engine_map::SurfaceNode {
                            cell,
                            surface: request
                                .target_surface
                                .map_or(engine_map::SurfaceId(0), |target| target.node.surface),
                        };
                        plan = match mode {
                            engine_schema::RelocationMode::Atomic => {
                                let all =
                                    self.plan_relocation(request.captured, node, &birth_leases);
                                blocked |= all.as_ref().is_none_or(Vec::is_empty);
                                all
                            }
                            policy => {
                                let mut rejected = Vec::new();
                                let callback = match policy {
                                    engine_schema::RelocationMode::AvailableOnMismatch(id) => {
                                        Some(id)
                                    }
                                    _ => None,
                                };
                                let plan = self
                                    .plan_available_relocation(
                                        request.captured,
                                        node,
                                        &birth_leases,
                                        &mut budget.effects,
                                        callback.map(|_| &mut rejected),
                                    )
                                    .map_err(|()| (origin, DiagnosticKind::EffectWorkLimit))?;
                                if let Some(id) = callback {
                                    for (entity, landing) in rejected {
                                        let mut member = context;
                                        member.target = Some(entity);
                                        member.target_cell = Some(landing.cell);
                                        let surface = crate::SurfaceTarget {
                                            node: landing,
                                            position: Position::at_cell_center(landing.cell),
                                        };
                                        member.target_surface = Some(surface);
                                        if self.presentation.is_some()
                                            && let Some(public_id) = self.registry.id(entity)
                                            && let Some(pose) = self.surface_target_pose(surface)
                                        {
                                            terminal_landings.push((public_id, pose));
                                        }
                                        writes.leaves.push((rule, Effect::Ref(id), member));
                                    }
                                }
                                plan
                            }
                        };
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
        let ground_impact = targeted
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
        let mut settlement = Settlement::Effective;
        let weapon_operation = self.weapon_cast_operation(event, origin);
        let snapshot = weapon_operation
            .and_then(|op| self.capture_weapon_commit(op, event, request.burst_index));
        let result = result.and_then(|firepower| {
            let debit = request.pay_on_cast.map(|(payer, counter, amount)| {
                PendingWrite::ability_debit(event, origin, payer.target(), counter, amount)
            });
            {
                let payment = super::operation::PaymentContext {
                    event,
                    debit,
                    operation: cast_operation,
                    external_gameplay: plan.is_some() || birth.is_some() || ground_impact,
                };
                settlement = self.settle_operation_root(
                    payment,
                    &mut writes,
                    &mut lanes,
                    (chain.status.derived, *frame_derived),
                )?;
                if settlement == Settlement::WaitingForFunds
                    || (settlement == Settlement::Empty && !targeted && lanes.is_empty())
                {
                    return Ok(None);
                }
            }
            if let Some(relocation) = &plan {
                let arrivals: Vec<_> = relocation
                    .iter()
                    .copied()
                    .filter(|&(entity, node, _)| {
                        self.spatial_pose_slot(entity).is_some_and(|pose| {
                            pose.position.cell_floor() != node.cell
                                || pose.surface_id != node.surface.0
                        })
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
                context: EventContext {
                    burst_index: request.burst_index,
                    event,
                    firepower,
                },
                writes: &mut writes,
                lanes,
                queue: &mut queue,
                chain: &mut chain,
                frame_derived,
                relocation_contacts: Some((relocation_contacts.len(), origin)),
                relocation_cells: plan.as_deref().unwrap_or(&[]),
                birth: birth.as_ref().map(|plan| super::operation::OperationBirth {
                    caster: request.caster.entity().expect("entity product"),
                    house: request.house,
                    ability: request.ability,
                    target: request.target,
                    plan,
                }),
            })
        });
        writes.clear();
        self.event_writes = writes;
        let (immediate, born) = match result {
            Ok(Some((committed, born))) => {
                // Settlement already includes ground impacts, births and relocations.
                let immediate = if targeted {
                    settlement == Settlement::Effective
                } else {
                    committed || plan.is_some() || born.is_some()
                };
                (immediate, born)
            }
            Ok(None) if !targeted && settlement == Settlement::Empty => {
                self.chain = queue;
                if !final_stage {
                    // A pure selection or capture stage carries the fee forward
                    // to the next stage without locking or rejecting it.
                    return CastStepResult::CompletedEmpty;
                }
                self.reject_cast_no_effect::<TRACE>(request.id, request.stage);
                return CastStepResult::Rejected;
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
        if let Some(plan) = plan {
            self.commit_relocation(&plan);
            queue.extend(relocation_contacts);
        }
        if immediate && let Some(op) = cast_operation {
            self.commit_cast_effect(op);
        }
        if let Some(child) = born {
            let producer = request.caster.entity().expect("entity product");
            // Capture the physical release before the lane is removed or
            // OnSpawn can destroy the product. A blocked exit never gets here.
            if let (Some(op), Some(watches)) = (cast_operation, &mut self.watches) {
                watches.receipts.released(op, child);
            }
            self.complete_queued_birth_before_notify(producer, request.id);
            self.notify_ability_birth::<TRACE>(
                crate::production::ProducedNotice::new(
                    producer,
                    child,
                    request.house,
                    request.ability,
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
        let simple_weapon = targeted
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
        if !terminal_landings.is_empty() {
            self.present_terminal_landings(first_observation, &mut terminal_landings);
        }
        if !request.had_prior_commit
            && let Some(op) = weapon_operation
            && self.cast_effectful(op)
        {
            self.finish_weapon_operation::<TRACE>(op, snapshot, event, frame_derived, frame_fused);
        }
        if cast_operation.is_some_and(|op| {
            self.operation_store
                .get(op)
                .is_some_and(|r| r.waiting_on.is_some())
        }) {
            return CastStepResult::Blocked;
        }
        if !immediate {
            if !staged {
                if (!final_stage || targeted && request.had_prior_commit)
                    && !*frame_fused
                    && self.ability_diagnostics().len() == diagnostics_before
                {
                    return CastStepResult::CompletedEmpty;
                }
                if (request.pay_on_cast.is_some() || targeted)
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
