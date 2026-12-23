// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::frame_observer::{NoFrameObserver, detail, transition};
use engine_schema::LinkOrders;

/// Per-frame observations in command and stable receiver order. Only admitted
/// requests produce entries. These are not inputs and never enter the hash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbilityReceipts(Vec<(usize, OperationId)>);

impl AbilityReceipts {
    pub fn for_command(&self, index: usize) -> impl ExactSizeIterator<Item = OperationId> + '_ {
        let start = self.0.partition_point(|(i, _)| *i < index);
        let end = self.0.partition_point(|(i, _)| *i <= index);
        self.0[start..end].iter().map(|&(_, operation)| operation)
    }

    /// Callers tracking one targeting session cannot adopt a different actor
    /// when multiple independent requests were admitted.
    pub fn single(&self, index: usize) -> Option<OperationId> {
        let mut it = self.for_command(index);
        if it.len() == 1 { it.next() } else { None }
    }

    pub fn retain_prefix(&mut self, command_count: usize) {
        self.0
            .truncate(self.0.partition_point(|(i, _)| *i < command_count));
    }
}

impl Sim {
    pub(crate) fn issue_ability<const TRACE: bool, const RECEIPT: bool>(
        &mut self,
        house: HouseId,
        caster: crate::AbilityCaster,
        ability: engine_schema::AbilityId,
        command: usize,
    ) -> Option<OperationId> {
        if TRACE {
            self.trace_entity(
                caster.entity(),
                RuleTraceEvent::Request {
                    house,
                    caster,
                    ability,
                },
            );
        }
        let (id, handle) = if let Some(caster) = caster.entity()
            && self
                .rules
                .abilities
                .get(ability.0 as usize)
                .is_some_and(|def| def.queue_manager.is_some())
        {
            self.request_production::<RECEIPT>(house, caster, ability)
        } else {
            let admitted = self.request_active_ability(house, caster, ability);
            if admitted.is_some()
                && let Some(actor) = caster.entity().and_then(|e| self.registry.get(e))
            {
                self.note_orders(&[actor]);
            }
            admitted.map(|(cast, op)| (OperationId::Cast { caster, cast }, op))
        }?;
        if let Some(observations) = &mut self.presentation {
            observations.watch_request(handle, house, self.frame, command, id);
        }
        Some(id)
    }

    /// Only accepted commands publish a root. Internal effect movement and
    /// periodic task updates must not cancel the intent they just installed.
    pub(crate) fn note_orders(&mut self, entities: &[SlotHandle]) {
        self.entities.data_links.observe_orders(entities);
        if !self.event_rules.tracks_orders {
            return;
        }
        let bucket = crate::events::Bucket::OrderAccepted;
        for &id in entities {
            if let Some(template) = self.template_slot(id)
                && self.event_rules.listens(bucket, template)
            {
                self.roots.push(crate::events::Event {
                    bucket: Some(bucket),
                    subject: SlotTarget::Entity(id),
                    source: None,
                    caster_house: self.owner_slot(id),
                    target: None,
                    target_cell: None,
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                });
            }
        }
    }

    /// Advances one frame. The first successful step returns frame 1.
    pub fn step(&mut self, commands: &[Command]) -> Result<u64, StepError> {
        self.step_with_receipt_inner::<false, false>(commands, &mut NoFrameObserver, &[], &mut None)
            .map(|(frame, _)| frame)
    }

    /// Advance the same simulation frame while reporting phase boundaries.
    pub fn step_observed(
        &mut self,
        commands: &[Command],
        observer: &mut dyn FrameObserver,
    ) -> Result<u64, StepError> {
        self.step_with_receipt_inner::<false, true>(commands, observer, &[], &mut None)
            .map(|(frame, _)| frame)
    }

    /// Return admitted operations indexed by the original command.
    /// Admission is reported even if a later command or frame phase ends it.
    pub fn step_with_ability_receipts(
        &mut self,
        commands: &[Command],
    ) -> Result<(u64, AbilityReceipts), StepError> {
        self.step_with_receipt_inner::<true, false>(commands, &mut NoFrameObserver, &[], &mut None)
    }

    pub(crate) fn step_with_receipt_inner<const RECEIPT: bool, const OBSERVE: bool>(
        &mut self,
        commands: &[Command],
        observer: &mut dyn FrameObserver,
        initial: &[InitialEntitySpawn],
        failed_spawn: &mut Option<(usize, StepError)>,
    ) -> Result<(u64, AbilityReceipts), StepError> {
        if self.halted {
            return Err(StepError::Halted);
        }
        if OBSERVE && let Some(fog) = &mut self.fog {
            fog.probe = observer.fog_probe();
        }
        let mut stats = FrameStats::default();
        transition::<OBSERVE>(observer, FramePhase::Commands, &stats);
        let result = if self.rule_trace.is_some() {
            self.begin_rule_trace();
            let result = self.step_inner::<true, RECEIPT, OBSERVE>(
                commands,
                observer,
                &mut stats,
                initial,
                failed_spawn,
            );
            self.publish_rule_trace();
            result
        } else {
            self.step_inner::<false, RECEIPT, OBSERVE>(
                commands,
                observer,
                &mut stats,
                initial,
                failed_spawn,
            )
        };
        if result.is_err() {
            self.halted = true;
            if let Some(capture) = &mut self.presentation {
                capture.begin_frame();
            }
        }
        if OBSERVE && let Some(fog) = &mut self.fog {
            fog.probe = None;
        }
        transition::<OBSERVE>(observer, FramePhase::End, &stats);
        result
    }

    fn step_inner<const TRACE: bool, const RECEIPT: bool, const OBSERVE: bool>(
        &mut self,
        commands: &[Command],
        observer: &mut dyn FrameObserver,
        stats: &mut FrameStats,
        initial: &[InitialEntitySpawn],
        failed_spawn: &mut Option<(usize, StepError)>,
    ) -> Result<(u64, AbilityReceipts), StepError> {
        if let Some(capture) = &mut self.presentation {
            capture.begin_frame();
        }
        self.diagnostics.clear();
        self.cell_contact_work_remaining = nonexclusive::CONTACT_WORK_PER_FRAME;
        self.cell_contact_budget_exhausted = false;
        self.vector_collision_budget_exhausted = false;
        self.effect_work_remaining = MAX_FRAME_EFFECT_WORK;
        self.topology_work_remaining = topology::preflight::MAX_TOPOLOGY_WORK;
        self.area_work_remaining = MAX_FRAME_AREA_WORK;
        self.tile_placements_remaining = TILE_PLACEMENTS_PER_FRAME;
        self.movement.clear_diagnostics();
        self.tile_effects.clear_diagnostic();
        self.weapons.clear_diagnostics();
        self.entities.network.begin();
        self.reset_production_work();
        self.reset_operation_admission_work();
        self.reset_ability_diagnostics();
        self.roots.clear();
        self.frame = self.frame.checked_add(1).ok_or(StepError::FrameOverflow)?;
        self.advance_fields::<TRACE>();
        self.expire_retained_places();
        detail::<OBSERVE>(observer, FramePhase::FogExpiry, stats);
        if let Some(fog) = &mut self.fog {
            fog.expire(self.frame);
        }
        detail::<OBSERVE>(observer, FramePhase::CommandDispatch, stats);
        self.begin_data_link_frame();
        self.finish_transits();
        self.remove_expired_statuses::<TRACE>();
        let mut operation_diagnostics = (0, 0);
        let mut receipt = AbilityReceipts::default();
        for (command_index, command) in commands.iter().enumerate() {
            let root = match *command {
                Command::Spawn {
                    template,
                    house,
                    position,
                } => Some(self.spawn_root(template, house, position, None, 0)?),
                Command::SpawnOnSurface {
                    template,
                    house,
                    position,
                    surface_id,
                } => Some(self.spawn_root(template, house, position, None, surface_id)?),
                Command::Despawn { entity } => {
                    let entity = self
                        .registry
                        .get(entity)
                        .ok_or(StepError::InvalidEntity(entity))?;
                    self.despawn_entity::<TRACE>(entity);
                    None
                }
                Command::AddCounter {
                    target,
                    counter,
                    delta,
                } => {
                    let target = match self.resolve_target(target) {
                        Some(SlotTarget::House(h)) if h.0 as usize >= self.houses.len() => {
                            return Err(StepError::InvalidHouse(h));
                        }
                        Some(target) => target,
                        None => {
                            let ScopeTarget::Entity(id) = target else {
                                unreachable!("only entity targets need registry resolution");
                            };
                            return Err(StepError::InvalidEntity(id));
                        }
                    };
                    if self.rules.counters().get(counter.0 as usize).is_none() {
                        return Err(StepError::InvalidCounter(counter));
                    }
                    if self.counter_slot(target, counter).is_none() {
                        return Err(StepError::CounterScopeMismatch(counter));
                    }
                    self.add_counter(target, counter, delta)
                        .then(|| Event::counter(target, counter, 0))
                }
                Command::SetAlliance { house, alliance } => {
                    let Some(setup) = self.house_setup.get_mut(house.0 as usize) else {
                        return Err(StepError::InvalidHouse(house));
                    };
                    let old_alliance = setup.alliance;
                    setup.alliance = alliance;
                    scopes::ensure_group(&mut self.alliances, alliance);
                    if old_alliance != alliance
                        && !self.house_setup.iter().any(|h| h.alliance == old_alliance)
                    {
                        scopes::remove_empty_group(&mut self.alliances, old_alliance);
                    }
                    if old_alliance != alliance {
                        self.fog_refresh_alliances();
                    }
                    None
                }
                Command::RequestAbility {
                    house,
                    caster,
                    ability,
                } => {
                    let admitted =
                        self.issue_ability::<TRACE, RECEIPT>(house, caster, ability, command_index);
                    if RECEIPT && let Some(id) = admitted {
                        receipt.0.push((command_index, id));
                    }
                    None
                }
                Command::DispatchAbility {
                    house,
                    ref entities,
                    ability,
                    target,
                } => {
                    self.dispatch_ability::<TRACE>(
                        house,
                        entities,
                        ability,
                        target,
                        command_index,
                        |id| {
                            if RECEIPT {
                                receipt.0.push((command_index, id));
                            }
                        },
                    );
                    None
                }
                Command::CancelOperation { house, operation } => {
                    self.cancel_operation::<TRACE>(house, operation);
                    None
                }
                Command::SetOperationHold {
                    house,
                    operation,
                    held,
                } => {
                    match operation {
                        OperationId::Cast { caster, cast } => {
                            self.set_cast_hold(house, caster, cast, held);
                        }
                        _ => self.set_production_hold(house, operation, held),
                    }
                    None
                }
                Command::SelectAbilityTarget {
                    house,
                    caster,
                    cast,
                    stage,
                    attempt,
                    target,
                } => {
                    if TRACE {
                        self.trace_entity(
                            caster.entity(),
                            RuleTraceEvent::Select {
                                house,
                                caster,
                                cast,
                                stage,
                                attempt,
                                target,
                            },
                        );
                    }
                    self.select_active_target(house, caster, cast, stage, attempt, target);
                    None
                }
                Command::Move {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    self.manual_order(house, entities, LinkOrders::MOVE, |sim, members| {
                        sim.issue_combined_movement(house, members, &[target], append, false);
                    });
                    None
                }
                Command::MoveWithThreatAvoidance {
                    house,
                    ref entities,
                    target,
                    append,
                    attack_move,
                    coefficient,
                } => {
                    self.manual_order(
                        house,
                        entities,
                        if attack_move {
                            LinkOrders::ATTACK_MOVE
                        } else {
                            LinkOrders::MOVE
                        },
                        |sim, members| {
                            if attack_move {
                                sim.issue_attack_move_with_threat(
                                    house,
                                    members,
                                    target,
                                    append,
                                    Some(coefficient),
                                );
                            } else {
                                sim.issue_combined_movement_with_threat(
                                    house,
                                    members,
                                    &[target],
                                    (append, false, Some(coefficient)),
                                );
                            }
                        },
                    );
                    None
                }
                Command::MoveOnSurface {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    self.manual_order(house, entities, LinkOrders::MOVE, |sim, members| {
                        if sim.issue_surface_movement(house, members, target, append) {
                            sim.finish_movement_order(members, false);
                        }
                    });
                    None
                }
                Command::Patrol {
                    house,
                    ref entities,
                    ref points,
                    append,
                } => {
                    self.manual_order(house, entities, LinkOrders::PATROL, |sim, members| {
                        sim.issue_combined_movement(house, members, points, append, true);
                    });
                    None
                }
                Command::AttackMove {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    self.manual_order(house, entities, LinkOrders::ATTACK_MOVE, |sim, members| {
                        sim.issue_attack_move(house, members, target, append);
                    });
                    None
                }
                Command::Stop {
                    house,
                    ref entities,
                } => {
                    self.manual_order(house, entities, LinkOrders::STOP, |sim, members| {
                        sim.issue_combined_stop(house, members);
                    });
                    None
                }
                Command::Guard {
                    house,
                    ref entities,
                    target,
                } => {
                    self.manual_order(house, entities, LinkOrders::GUARD, |sim, members| {
                        sim.issue_guard(house, members, target);
                    });
                    None
                }
                Command::Attack {
                    house,
                    ref entities,
                    target,
                } => {
                    self.manual_order(house, entities, LinkOrders::ATTACK, |sim, members| {
                        sim.issue_attack_order(house, members, target);
                    });
                    None
                }
                Command::ForceAttack {
                    house,
                    ref entities,
                    target,
                } => {
                    self.manual_order(house, entities, LinkOrders::FORCE_ATTACK, |sim, members| {
                        sim.issue_force_attack(house, members, target);
                    });
                    None
                }
                Command::SetRallyPoint {
                    house,
                    ref factories,
                    target,
                } => {
                    let factories = self.movement_entities(factories);
                    self.issue_rally(house, &factories, target);
                    None
                }
                Command::Gather {
                    house,
                    ref entities,
                    resource,
                    target,
                } => {
                    let entities = self.movement_entities(entities);
                    self.issue_gather(house, &entities, resource, target);
                    None
                }
                Command::SignalUi { house, slot } => {
                    self.record_ui_signal(house, slot);
                    None
                }
                Command::Scatter {
                    house,
                    ref entities,
                } => {
                    let entities = self.movement_entities(entities);
                    self.issue_scatter(house, &entities);
                    None
                }
            };
            if let Some(root) = root {
                self.roots.push(root);
            }
            self.roots.append(&mut self.operation_counter_events);
            if TRACE {
                self.trace_command_diagnostics(command, &mut operation_diagnostics);
            }
        }
        for (index, spawn) in initial.iter().enumerate() {
            let root = self
                .spawn_root(
                    spawn.template,
                    spawn.house,
                    Position::at_cell_center(spawn.cell),
                    Some((spawn.facing, spawn.health_override)),
                    spawn.surface_id,
                )
                .inspect_err(|error| {
                    *failed_spawn = Some((index, error.clone()));
                })?;
            self.roots.push(root);
        }
        transition::<OBSERVE>(observer, FramePhase::RootEvents, stats);
        self.begin_status_frame::<TRACE>();
        let mut roots = std::mem::take(&mut self.roots);
        let mut frame_derived = 0;
        let mut frame_fused = false;
        self.drain_status_expirations::<TRACE>(&mut frame_derived, &mut frame_fused);
        for root in roots.drain(..) {
            if !frame_fused {
                self.drain::<TRACE>(root, &[], &mut frame_derived, &mut frame_fused);
            }
        }
        self.roots = roots;
        self.advance_free_space::<TRACE, OBSERVE>(
            &mut frame_derived,
            &mut frame_fused,
            observer,
            stats,
        );
        transition::<OBSERVE>(observer, FramePhase::Economy, stats);
        self.pulse_fields::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.advance_tile_effects::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.advance_tile_resources::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.advance_gather::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.settle_effects::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.drain_operation_counters::<TRACE>(&mut frame_derived, &mut frame_fused);
        transition::<OBSERVE>(observer, FramePhase::WeaponValidation, stats);
        self.refresh_contributors();
        self.validate_live_weapon_operations();
        transition::<OBSERVE>(observer, FramePhase::Production, stats);
        self.advance_production::<TRACE, OBSERVE>(&mut frame_derived, &mut frame_fused, stats);
        if OBSERVE {
            stats.production_oldest_due_lateness = self.production_oldest_due_lateness();
        }
        transition::<OBSERVE>(observer, FramePhase::Abilities, stats);
        self.advance_abilities::<TRACE>(&mut frame_derived, &mut frame_fused);
        transition::<OBSERVE>(observer, FramePhase::Weapons, stats);
        if !frame_fused {
            self.auto_weapons::<TRACE, OBSERVE>(
                &mut frame_derived,
                &mut frame_fused,
                stats,
                observer,
            );
            self.settle_effects::<TRACE>(&mut frame_derived, &mut frame_fused);
        } else {
            detail::<OBSERVE>(observer, FramePhase::WeaponCommit, stats);
        }
        self.finish_axes();
        transition::<OBSERVE>(observer, FramePhase::EcaStatus, stats);
        self.drain_due_events::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.settle_effects::<TRACE>(&mut frame_derived, &mut frame_fused);
        detail::<OBSERVE>(observer, FramePhase::StatusPeriodic, stats);
        self.drain_due_statuses::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.settle_effects::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.drain_operation_counters::<TRACE>(&mut frame_derived, &mut frame_fused);
        transition::<OBSERVE>(observer, FramePhase::AutoProduction, stats);
        self.advance_auto_production::<TRACE>(&mut frame_derived, &mut frame_fused);
        if OBSERVE {
            let work = self.ability_work();
            stats.ability_due_processed = work.attempts as u64;
            stats.ability_charge_due_processed = work.charge_updates as u64;
            stats.ability_due_max_lateness = work.max_lateness;
            stats.ability_oldest_due_lateness = self.ability_oldest_due_lateness();
        }
        self.drain_operation_counters::<TRACE>(&mut frame_derived, &mut frame_fused);
        self.settle_house_tag_lost::<TRACE>(&mut frame_derived, &mut frame_fused);
        if TRACE {
            self.trace_frame_diagnostics(frame_fused);
        }
        Ok((self.frame, receipt))
    }

    pub(crate) fn advance_free_space<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
        observer: &mut dyn FrameObserver,
        stats: &mut FrameStats,
    ) {
        let mut budget = VECTOR_COLLISION_BUDGET;
        let mut exhausted = false;
        transition::<OBSERVE>(observer, FramePhase::Ground, stats);
        self.advance_movement::<TRACE, OBSERVE>(frame_derived, fused, observer, stats);
        self.advance_ground_response();
        transition::<OBSERVE>(observer, FramePhase::VectorBody, stats);
        let has_projectile = self.vector_phase_present(vector_body::MotionPhase::Projectile);
        // Cell events between the phases can spawn or remove projectiles.
        // Lend unused body work immediately. Return unused projectile work
        // as a reservation adjustment next frame, never a second body step.
        let half = VECTOR_COLLISION_BUDGET / 2;
        let cap = if has_projectile {
            half + self.vector_body_credit as usize
        } else {
            budget
        };
        let mut phase_budget = cap;
        self.advance_vector_bodies::<TRACE>(
            vector_body::MotionPhase::Body,
            frame_derived,
            fused,
            &mut phase_budget,
            &mut exhausted,
        );
        let body_waiting = exhausted;
        exhausted = false;
        budget -= cap - phase_budget;
        transition::<OBSERVE>(observer, FramePhase::CellEvents, stats);
        self.refresh_attachments();
        let mut entries = std::mem::take(&mut self.cell_entry_events);
        for event in entries.drain(..) {
            if !*fused {
                self.drain::<TRACE>(event, &[], frame_derived, fused);
            }
        }
        self.cell_entry_events = entries;
        transition::<OBSERVE>(observer, FramePhase::VectorProjectile, stats);
        self.advance_vector_bodies::<TRACE>(
            vector_body::MotionPhase::Projectile,
            frame_derived,
            fused,
            &mut budget,
            &mut exhausted,
        );
        self.vector_body_credit = if body_waiting && !exhausted && has_projectile {
            (budget + self.vector_body_credit as usize).min(half) as u32
        } else {
            0
        };
        self.vector_collision_budget_exhausted = body_waiting || exhausted;
    }
}
