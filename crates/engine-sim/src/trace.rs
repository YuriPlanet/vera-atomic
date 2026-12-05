// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::abilities::CastExecution;
use crate::damage::Phase;
use crate::timers::TimerKind;
use engine_schema::{AbilityId, ConditionId, StatusId};
use std::sync::{Mutex, MutexGuard};

pub const MAX_RULE_TRACE_PER_FRAME: usize = 2_048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleTraceRecord {
    pub frame: u64,
    pub context: RuleTraceContext,
    pub event: RuleTraceEvent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleTraceContext {
    pub bucket: Option<u32>,
    pub subject: Option<ScopeTarget>,
    pub source: Option<EntityId>,
    pub target: Option<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleTraceEvent {
    Request {
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    },
    Select {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        target: AbilityTarget,
    },
    Cancel {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
    },
    Stage {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        ability: AbilityId,
        stage: u16,
        target: Option<EntityId>,
        cell: Option<CellCoord>,
    },
    Captured {
        cast: CastId,
        member: EntityId,
        dx: i32,
        dy: i32,
    },
    Outcome {
        cast: CastId,
        stage: u16,
        outcome: CastTraceOutcome,
    },
    Bucket {
        trigger: Option<EventKind>,
        depth: u8,
    },
    Rule {
        rule: EventId,
        order: Option<i32>,
        outcome: TraceRuleOutcome,
    },
    DamageStage {
        order: i32,
        before: i64,
        after: i64,
        absorbed: i64,
    },
    DamageRollback,
    BucketRejected {
        rule: Option<EventId>,
        kind: DiagnosticKind,
    },
    Status {
        status: StatusId,
        change: TraceStatusChange,
        validator: Option<ConditionId>,
        pulse: Option<EventId>,
    },
    ProductionDiagnostic {
        ability: Option<AbilityId>,
        kind: ProductionDiagnosticKind,
    },
    AbilityDiagnostic {
        ability: Option<AbilityId>,
        kind: AbilityDiagnosticKind,
    },
    WeaponDiagnostic(WeaponDiagnosticKind),
    Weapon {
        ability: Option<AbilityId>,
        outcome: TraceWeaponOutcome,
    },
    Budget(TraceBudget),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTraceOutcome {
    Committed,
    Blocked,
    Rejected(AbilityDiagnosticKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceRuleOutcome {
    Matched,
    False(Condition),
    Budget(Condition),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceStatusChange {
    Activated,
    Pulse,
    Disabled,
    Removed,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceWeaponOutcome {
    Disabled,
    Cooling,
    NoTarget,
    SelectCondition(Condition),
    SourceChanged,
    TargetChanged,
    FrameFused,
    Fired,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceBudget {
    FrameEvents,
    StatusValidation,
    TileEffects,
    ProductionExit,
    AbilityAttempts,
}

#[derive(Default)]
struct TraceBuffer {
    records: Vec<RuleTraceRecord>,
    dropped: usize,
    context: RuleTraceContext,
    next_bucket: u32,
}

/// The back buffer lets shared pre-state readers report the outcome of work
/// they already performed. Publish it once, outside the simulation hot path.
#[derive(Default)]
pub(super) struct RuleTrace {
    back: Mutex<TraceBuffer>,
    records: Vec<RuleTraceRecord>,
    dropped: usize,
}

impl Sim {
    /// Enable or discard the read-only diagnostic recording.
    pub fn set_rule_trace_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.rule_trace = None;
        } else if self.rule_trace.is_none() {
            self.rule_trace = Some(RuleTrace::default());
        }
    }

    /// Latest completed frame, in recording order after truncation.
    pub fn rule_trace(&self) -> &[RuleTraceRecord] {
        self.rule_trace
            .as_ref()
            .map_or(&[], |trace| trace.records.as_slice())
    }

    /// Number of earlier records displaced in that frame.
    pub fn rule_trace_dropped(&self) -> usize {
        self.rule_trace.as_ref().map_or(0, |trace| trace.dropped)
    }

    pub(super) fn begin_rule_trace(&mut self) {
        let trace = self.rule_trace.as_mut().expect("traced frame");
        let back = trace.back.get_mut().expect("trace buffer");
        std::mem::swap(&mut back.records, &mut trace.records);
        back.records.clear();
        back.dropped = 0;
        back.context = RuleTraceContext::default();
        back.next_bucket = 0;
    }

    pub(super) fn publish_rule_trace(&mut self) {
        let trace = self.rule_trace.as_mut().expect("traced frame");
        let back = trace.back.get_mut().expect("trace buffer");
        back.records
            .rotate_left(back.dropped % MAX_RULE_TRACE_PER_FRAME);
        std::mem::swap(&mut back.records, &mut trace.records);
        trace.dropped = back.dropped;
    }

    pub(super) fn trace_context(&self, context: RuleTraceContext) -> RuleTraceContext {
        let mut back = self.trace_buffer();
        std::mem::replace(&mut back.context, context)
    }

    pub(super) fn trace_open_bucket(&self, event: Event, record_trigger: bool) -> RuleTraceContext {
        let bucket = {
            let mut back = self.trace_buffer();
            back.next_bucket = back.next_bucket.saturating_add(1);
            back.next_bucket
        };
        let subject = match event.subject {
            SlotTarget::Entity(entity) => self.registry.id(entity).map(ScopeTarget::Entity),
            SlotTarget::House(id) => Some(ScopeTarget::House(id)),
            SlotTarget::Ally(id) => Some(ScopeTarget::Ally(id)),
            SlotTarget::Side(id) => Some(ScopeTarget::Side(id)),
            SlotTarget::Global => Some(ScopeTarget::Global),
        };
        let previous = self.trace_context(RuleTraceContext {
            bucket: Some(bucket),
            subject,
            source: event.source.and_then(|source| self.registry.id(source)),
            target: event.target.and_then(|target| self.registry.id(target)),
        });
        if record_trigger {
            let trigger = event.bucket.and_then(Self::trace_trigger);
            self.trace_event(RuleTraceEvent::Bucket {
                trigger,
                depth: event.depth,
            });
        }
        previous
    }

    fn trace_trigger(bucket: Bucket) -> Option<EventKind> {
        Some(match bucket {
            Bucket::Spawn => EventKind::Spawn,
            Bucket::ProducedFromFactory => EventKind::ProducedFromFactory,
            Bucket::EnterContainer => EventKind::EnterContainer,
            Bucket::ExitContainer => EventKind::ExitContainer,
            Bucket::ReachTarget => EventKind::ReachTarget,
            Bucket::Landed => EventKind::Landed,
            Bucket::LandingBlocked => EventKind::LandingBlocked,
            Bucket::MotionTimeout => EventKind::MotionTimeout,
            Bucket::Contact => EventKind::Contact,
            Bucket::CellContact => EventKind::CellContact,
            Bucket::OwnerChanged(_) => EventKind::OwnerChanged,
            Bucket::CellEntered => EventKind::CellEntered,
            Bucket::Fire => EventKind::Fire,
            Bucket::StatusExpired(id) => EventKind::StatusExpired(id),
            Bucket::Counter(counter) => EventKind::CounterChanged(counter),
            Bucket::HouseDefeated => EventKind::HouseDefeated,
            Bucket::HouseTagLost(tag) => EventKind::HouseTagLost(tag),
            Bucket::Timer(TimerKind::Periodic(period)) => EventKind::PeriodicTick(period as i64),
            Bucket::TilePulse(id) | Bucket::Timer(TimerKind::Signal(id)) => {
                EventKind::CustomSignal(id)
            }
            Bucket::StatusPulse => return None,
            Bucket::Damage(phase) => match phase {
                Phase::PreArmor => EventKind::PreArmorDamage,
                Phase::PreTake => EventKind::PreTakeDamage,
                Phase::PreFatal => EventKind::PreFatalDamage,
                Phase::PostTake => EventKind::PostTakeDamage,
                Phase::PostDeal => EventKind::PostDealDamage,
                Phase::Death => EventKind::Death,
            },
        })
    }

    pub(super) fn trace_timer(&self, kind: TimerKind, source: Option<SlotHandle>, depth: u8) {
        let trigger = Self::trace_trigger(Bucket::Timer(kind));
        self.trace_record(RuleTraceEvent::Bucket { trigger, depth }, |mut context| {
            context.source = source.and_then(|source| self.registry.id(source));
            context
        });
    }

    pub(super) fn trace_event(&self, event: RuleTraceEvent) {
        self.trace_record(event, std::convert::identity);
    }

    pub(super) fn trace_rule(
        &self,
        roles: Event,
        rule: EventId,
        order: Option<i32>,
        outcome: TraceRuleOutcome,
    ) {
        self.trace_record(
            RuleTraceEvent::Rule {
                rule,
                order,
                outcome,
            },
            |mut context| {
                context.source = roles.source.and_then(|source| self.registry.id(source));
                context.target = roles.target.and_then(|target| self.registry.id(target));
                context
            },
        );
    }

    pub(super) fn trace_entity(&self, entity: Option<EntityId>, event: RuleTraceEvent) {
        self.trace_subject(entity.map(ScopeTarget::Entity), event);
    }

    fn trace_subject(&self, subject: Option<ScopeTarget>, event: RuleTraceEvent) {
        self.trace_record(event, |mut context| {
            context.subject = subject.or(context.subject);
            context
        });
    }

    pub(super) fn trace_weapon(
        &self,
        source: Option<EntityId>,
        target: Option<EntityId>,
        ability: Option<AbilityId>,
        outcome: TraceWeaponOutcome,
    ) {
        self.trace_record(RuleTraceEvent::Weapon { ability, outcome }, |_| {
            RuleTraceContext {
                bucket: None,
                subject: source.map(ScopeTarget::Entity),
                source,
                target,
            }
        });
    }

    fn trace_buffer(&self) -> MutexGuard<'_, TraceBuffer> {
        self.rule_trace
            .as_ref()
            .expect("traced frame")
            .back
            .lock()
            .expect("trace buffer")
    }

    fn trace_record(
        &self,
        event: RuleTraceEvent,
        context: impl FnOnce(RuleTraceContext) -> RuleTraceContext,
    ) {
        let mut back = self.trace_buffer();
        let context = context(back.context);
        let record = RuleTraceRecord {
            frame: self.frame,
            context,
            event,
        };
        if back.records.len() == MAX_RULE_TRACE_PER_FRAME {
            let index = back.dropped % MAX_RULE_TRACE_PER_FRAME;
            back.records[index] = record;
            back.dropped = back.dropped.saturating_add(1);
        } else {
            back.records.push(record);
        }
    }

    pub(super) fn trace_command_diagnostics(
        &self,
        command: &Command,
        offsets: &mut (usize, usize),
    ) {
        let subject = match *command {
            Command::RequestAbility { caster, .. }
            | Command::SelectAbilityTarget { caster, .. } => Some(ScopeTarget::Entity(caster)),
            Command::CancelOperation { operation, house }
            | Command::SetProductionHold {
                operation, house, ..
            } => Some(match operation {
                OperationId::EntityProduction { entity, .. }
                | OperationId::EntityCast { entity, .. } => ScopeTarget::Entity(entity),
                OperationId::HouseProduction { .. } => ScopeTarget::House(house),
            }),
            Command::SetRallyPoint { ref factories, .. } if factories.len() == 1 => {
                Some(ScopeTarget::Entity(factories[0]))
            }
            _ => None,
        };
        let ability = match *command {
            Command::RequestAbility { ability, .. } => Some(ability),
            _ => None,
        };
        let production = self.production_diagnostics();
        let abilities = self.ability_diagnostics();
        for diagnostic in &production[offsets.0..] {
            self.trace_subject(
                subject,
                RuleTraceEvent::ProductionDiagnostic {
                    ability,
                    kind: diagnostic.kind,
                },
            );
        }
        for diagnostic in &abilities[offsets.1..] {
            self.trace_subject(
                subject,
                RuleTraceEvent::AbilityDiagnostic {
                    ability,
                    kind: diagnostic.kind,
                },
            );
        }
        *offsets = (production.len(), abilities.len());
    }

    pub(super) fn trace_frame_diagnostics(&self, frame_fused: bool) {
        for diagnostic in self.weapon_diagnostics() {
            self.trace_entity(
                diagnostic.entity,
                RuleTraceEvent::WeaponDiagnostic(diagnostic.kind),
            );
        }
        for (limited, kind) in [
            (frame_fused, TraceBudget::FrameEvents),
            (
                self.status_validation_diagnostic(),
                TraceBudget::StatusValidation,
            ),
            (
                self.tile_effect_diagnostic().is_some(),
                TraceBudget::TileEffects,
            ),
            (
                self.production_work().exit_budget_deferred,
                TraceBudget::ProductionExit,
            ),
            (
                self.ability_work().due_deferred,
                TraceBudget::AbilityAttempts,
            ),
        ] {
            if limited {
                self.trace_event(RuleTraceEvent::Budget(kind));
            }
        }
    }

    pub(super) fn trace_cast_stage(&self, request: &CastExecution<'_>) {
        if let Some(caster) = self.registry.id(request.caster) {
            self.trace_entity(
                Some(caster),
                RuleTraceEvent::Stage {
                    house: request.house,
                    caster,
                    cast: request.id,
                    ability: request.ability,
                    stage: request.stage,
                    target: request.target.and_then(|target| self.registry.id(target)),
                    cell: request.target_cell,
                },
            );
        }
        for &(member, dx, dy) in request.captured {
            if let Some(member) = self.registry.id(member) {
                self.trace_entity(
                    Some(member),
                    RuleTraceEvent::Captured {
                        cast: request.id,
                        member,
                        dx,
                        dy,
                    },
                );
            }
        }
    }

    pub(super) fn trace_cast_outcome(
        &self,
        caster: Option<EntityId>,
        cast: CastId,
        stage: u16,
        outcome: CastTraceOutcome,
    ) {
        self.trace_entity(
            caster,
            RuleTraceEvent::Outcome {
                cast,
                stage,
                outcome,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_is_lazy_bounded_and_outside_the_hash() {
        let rules = engine_schema::compile_ini("trace.ini", "").unwrap().rules;
        let mut sim = Sim::new(rules, 1);
        sim.step(&[]).unwrap();
        assert!(sim.rule_trace.is_none());
        let initial_hash = sim.state_hash();
        sim.set_rule_trace_enabled(true);
        assert_eq!(sim.rule_trace.as_ref().unwrap().records.capacity(), 0);
        sim.begin_rule_trace();
        for cast in 0..MAX_RULE_TRACE_PER_FRAME + 3 {
            sim.trace_event(RuleTraceEvent::Cancel {
                house: HouseId(0),
                caster: EntityId::from_wire(1_u64 << 32).unwrap(),
                cast: CastId(cast as u64),
            });
        }
        sim.publish_rule_trace();
        assert_eq!(sim.rule_trace().len(), MAX_RULE_TRACE_PER_FRAME);
        assert_eq!(sim.rule_trace_dropped(), 3);
        assert!(matches!(
            sim.rule_trace()[0].event,
            RuleTraceEvent::Cancel {
                cast: CastId(3),
                ..
            }
        ));
        assert_eq!(sim.state_hash(), initial_hash);
        sim.step(&[]).unwrap();
        assert!(sim.rule_trace().is_empty());
        assert_eq!(sim.rule_trace_dropped(), 0);
        let initial_hash = sim.state_hash();
        sim.set_rule_trace_enabled(false);
        assert!(sim.rule_trace.is_none());
        assert_eq!(sim.state_hash(), initial_hash);
    }

    #[test]
    fn event_false_condition_and_ordered_rewrites_share_the_traced_bucket() {
        let rules = engine_schema::compile_ini(
            "trace-damage.ini",
            r"
[Tag:Gate]
[Entity:Unit]
Vitality.MaxHP=100
Events=Hit,Outer,Skipped,Inner
[Event:Hit]
Event=OnSpawn
Effect=Eff_DealDamage(Self,40)
[Event:Outer]
Event=OnPreArmorDamage
Order=-4
Effect=Eff_SetDamage(20)
[Event:Skipped]
Event=OnPreArmorDamage
Order=0
Condition=Cond_HasTag(Self,Gate)
Effect=Eff_SetDamage(0)
[Event:Inner]
Event=OnPreArmorDamage
Order=5
Effect=Eff_SetDamage(15)
",
        )
        .unwrap();
        let unit = rules.symbols.template("Unit").unwrap();
        let mut sim = Sim::new(rules.rules, 1);
        sim.set_rule_trace_enabled(true);
        sim.step(&[Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        assert_eq!(sim.health(entity), Some((85, 100)));
        let bucket = sim
            .rule_trace()
            .iter()
            .find(|record| {
                matches!(
                    record.event,
                    RuleTraceEvent::Bucket {
                        trigger: Some(EventKind::PreArmorDamage),
                        ..
                    }
                )
            })
            .unwrap()
            .context;
        assert!(bucket.bucket.is_some());
        assert_eq!(bucket.subject, Some(ScopeTarget::Entity(entity)));
        let writes: Vec<_> = sim
            .rule_trace()
            .iter()
            .filter_map(|record| match record.event {
                RuleTraceEvent::DamageStage {
                    order,
                    before,
                    after,
                    absorbed,
                } => {
                    assert_eq!(record.context.bucket, bucket.bucket);
                    Some((order, before, after, absorbed))
                }
                _ => None,
            })
            .collect();
        assert_eq!(writes, [(-4, 40, 20, 20), (0, 20, 20, 0), (5, 20, 15, 5)]);
        assert!(
            sim.rule_trace()
                .iter()
                .any(|record| record.context.bucket == bucket.bucket
                    && matches!(
                        record.event,
                        RuleTraceEvent::Rule {
                            order: Some(0),
                            outcome: TraceRuleOutcome::False(Condition::HasTag { .. }),
                            ..
                        }
                    ))
        );
    }
}
