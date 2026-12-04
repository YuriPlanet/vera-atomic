// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Active, sparse ability sessions and their bounded frame scheduler.
use super::*;
use engine_schema::{AbilityId, CastInput, CostMode, TriggerMode};
mod advance;
mod automatic;
mod capture;
pub(crate) mod charge;
mod hash;
mod hold;
mod lifecycle;
mod queued;
use crate::operation_store::{OperationHandle, OperationRecord, OperationStore, PayerAccount};
use crate::slot_deadline::SlotDeadlineHeap;
use crate::work_clock::WorkClock;
mod validation;
mod view;
use capture::Watcher;
pub(super) use validation::{
    validate_active_ability, validate_automatic_cast_fields, validate_cast_fields,
    validate_weapon_cast_fields, weapon_cell_inputs_resolvable,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CastId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityTarget {
    Entity(EntityId),
    Cell(CellCoord),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastPhase {
    Charging,
    WaitingForTarget,
    Resolving,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastSnapshot {
    pub id: CastId,
    pub caster: EntityId,
    pub house: HouseId,
    pub ability: AbilityId,
    pub stage: u16,
    pub phase: CastPhase,
    pub charged_frames: u64,
    pub charge_frames: u64,
    pub paid: i64,
    pub captured: Vec<(EntityId, i32, i32)>,
    pub selected: Option<AbilityTarget>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityDiagnosticKind {
    InvalidHouse,
    InvalidCaster,
    NotOwner,
    NotMounted,
    Unsupported,
    Busy,
    Cooldown,
    StartCondition,
    AdmissionWorkLimit,
    InsufficientFunds,
    InvalidCast,
    InvalidTarget,
    CaptureBudget,
    NoEffect,
    EffectFailure(DiagnosticKind),
    IdExhausted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbilityDiagnostic {
    pub kind: AbilityDiagnosticKind,
}

/// Work bound includes charging retries and stage attempts.
pub const MAX_ABILITY_ATTEMPTS_PER_FRAME: usize = 256;
/// Maximum live captured entity memberships across all sessions.
pub const MAX_CAPTURED_MEMBERSHIPS: usize = 65_536;

/// Scheduler work for the latest attempted frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AbilityWork {
    /// Charge or installment deadlines processed independently of effect attempts.
    pub charge_updates: usize,
    pub attempts: usize,
    pub completed: usize,
    pub delayed_attempts: usize,
    pub max_lateness: u64,
    pub ready_pending: usize,
    pub due_deferred: bool,
}
#[derive(Clone, Copy)]
struct Selection {
    public: AbilityTarget,
    entity: Option<SlotHandle>,
    cell: CellCoord,
    prepared: bool,
}
#[derive(Clone, Copy)]
struct StepInfo {
    input: Option<CastInput>,
    target_filter: Option<engine_schema::FilterId>,
    capture_area: Option<engine_schema::SearchAreaId>,
    auto_search_area: Option<engine_schema::SearchAreaId>,
    auto_search_origin: Option<engine_schema::AutoSearchOrigin>,
}
pub(crate) struct Session {
    pub(crate) id: CastId,
    pub(crate) caster: SlotHandle,
    pub(crate) operation: OperationHandle,
    pub(crate) caster_index: usize,
    stage: u16,
    selection: Option<Selection>,
    previous_cell: Option<CellCoord>,
    weapon_effectful: bool,
    captured: CapturedGroup,
    watcher_indices: Vec<usize>,
    executing: bool,
    invalidated: bool,
    ready_due: Option<u64>,
    ready_after_funds: Option<u64>,
}
type CapturedGroup = Vec<(SlotHandle, i32, i32)>;
impl Session {
    // Only scalar scheduling state is copied; captured links stay in the session.
    fn metadata(&self) -> Self {
        Self {
            id: self.id,
            caster: self.caster,
            operation: self.operation,
            caster_index: self.caster_index,
            stage: self.stage,
            selection: self.selection,
            previous_cell: self.previous_cell,
            weapon_effectful: self.weapon_effectful,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: self.executing,
            invalidated: self.invalidated,
            ready_due: self.ready_due,
            ready_after_funds: self.ready_after_funds,
        }
    }
}
#[derive(Default)]
pub(super) struct Abilities {
    watchers: Vec<Vec<Watcher>>,
    capture_count: usize,
    ready: SlotDeadlineHeap<OperationHandle>,
    charge_schedule: charge::ChargeSchedule<OperationHandle>,
    charge_started: bool,
    next_id: u64,
    exhausted: bool,
    diagnostics: Vec<AbilityDiagnostic>,
    work: AbilityWork,
}

/// Captured generation and cell offsets are stable for the entire session.
pub(super) struct CastExecution<'a> {
    pub(super) id: CastId,
    pub(super) caster: SlotHandle,
    pub(super) house: HouseId,
    pub(super) ability: AbilityId,
    pub(super) trigger: crate::operation_store::TriggerContext,
    pub(super) had_prior_weapon_effect: bool,
    pub(super) stage: u16,
    pub(super) target: Option<SlotHandle>,
    pub(super) target_cell: Option<CellCoord>,
    pub(super) captured: &'a [(SlotHandle, i32, i32)],
    /// On the final stage this must be arbitrated in the same transaction as effects.
    pub(super) pay_on_cast: Option<(PayerAccount, CounterId, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastStepResult {
    Completed,
    CompletedEmpty,
    Blocked,
    Rejected,
}

impl CastStepResult {
    fn completed(self) -> bool {
        matches!(self, Self::Completed | Self::CompletedEmpty)
    }
}

impl Abilities {
    fn reject(&mut self, kind: AbilityDiagnosticKind) {
        self.diagnostics.push(AbilityDiagnostic { kind });
    }
}

impl Sim {
    fn cast_ready_key(
        store: &OperationStore,
        operation: OperationHandle,
    ) -> (u64, SlotHandle, CastId) {
        let session = store.casts.get(operation).expect("scheduled cast");
        (
            session.ready_due.expect("scheduled deadline"),
            session.caster,
            session.id,
        )
    }

    fn remove_cast_ready(&mut self, operation: OperationHandle) {
        let store = &self.operation_store;
        self.abilities
            .ready
            .remove_by(operation, |op| Self::cast_ready_key(store, op));
        if let Some(session) = self.operation_store.casts.get_mut(operation) {
            session.ready_due = None;
        }
    }

    fn set_cast_ready(&mut self, operation: OperationHandle, due: u64) {
        self.remove_cast_ready(operation);
        self.operation_store
            .casts
            .get_mut(operation)
            .expect("live cast")
            .ready_due = Some(due);
        let store = &self.operation_store;
        self.abilities
            .ready
            .set_by(operation, |op| Self::cast_ready_key(store, op));
    }

    fn pop_cast_ready(&mut self) -> Option<(OperationHandle, u64)> {
        let store = &self.operation_store;
        let operation = self.abilities.ready.pop_due_by(
            self.frame,
            |op| Self::cast_ready_key(store, op).0,
            |op| Self::cast_ready_key(store, op),
        )?;
        let due = self
            .operation_store
            .casts
            .get_mut(operation)?
            .ready_due
            .take()?;
        Some((operation, due))
    }

    fn cast_is_held(&self, session: &Session) -> bool {
        self.operation_store.record(session.operation).held
    }
    pub(super) fn reject_ability(&mut self, kind: AbilityDiagnosticKind) {
        self.abilities.reject(kind);
    }
    /// Reports bounded scheduler work without scanning idle sessions.
    pub fn ability_work(&self) -> AbilityWork {
        AbilityWork {
            ready_pending: self.abilities.ready.len() + self.abilities.charge_schedule.len(),
            due_deferred: self.abilities.ready.head().is_some_and(|node| {
                Self::cast_ready_key(&self.operation_store, node).0 <= self.frame
            }),
            ..self.abilities.work
        }
    }
    pub fn ability_diagnostics(&self) -> &[AbilityDiagnostic] {
        &self.abilities.diagnostics
    }
    pub fn ability_cooldown_until(&self, caster: EntityId, ability: AbilityId) -> Option<u64> {
        let caster = self.registry.get(caster)?;
        self.ability_cooldown_due(caster, ability)
    }
    fn ability_counter_delta(&mut self, payer: PayerAccount, counter: CounterId, delta: i64) {
        let target = payer.target();
        if self.operation_write_counter(payer, counter, delta) {
            self.operation_counter_events
                .push(Event::counter(target, counter, 0));
        }
    }
    fn can_pay_ability(
        &self,
        payer: Option<PayerAccount>,
        counter: CounterId,
        amount: i64,
    ) -> bool {
        self.operation_payment_allowed(payer, engine_schema::AbilityCost { counter, amount })
    }
    pub(super) fn reset_ability_diagnostics(&mut self) {
        self.abilities.diagnostics.clear();
        self.abilities.work = AbilityWork::default();
        self.abilities.charge_started = false;
    }
    pub(super) fn request_active_ability(
        &mut self,
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<CastId> {
        if house.0 as usize >= self.houses.len() {
            self.abilities.reject(AbilityDiagnosticKind::InvalidHouse);
            return None;
        }
        let Some(caster) = self.registry.get(caster) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return None;
        };
        if self.owner_slot(caster) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return None;
        }
        if !self.is_spatial(caster) {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return None;
        }
        let template = self.template_slot(caster).expect("live caster");
        if !self.rules.templates()[template.0 as usize]
            .abilities
            .contains(&ability)
        {
            self.abilities.reject(AbilityDiagnosticKind::NotMounted);
            return None;
        }
        let Some(def) = self.rules.abilities.get(ability.0 as usize) else {
            self.abilities.reject(AbilityDiagnosticKind::Unsupported);
            return None;
        };
        if !def.trigger_mode.is_some_and(TriggerMode::allows_active) {
            self.abilities.reject(AbilityDiagnosticKind::Unsupported);
            return None;
        }
        if self.operation_store.casts.iter_caster(caster).any(|op| {
            let record = self.operation_store.record(op);
            record.queue.is_none() && !record.trigger.is_automatic() && record.ability == ability
        }) {
            self.abilities.reject(AbilityDiagnosticKind::Busy);
            return None;
        }
        if self.ability_cooldown_due(caster, ability).is_some() {
            self.abilities.reject(AbilityDiagnosticKind::Cooldown);
            return None;
        }
        if self.abilities.exhausted {
            self.abilities.reject(AbilityDiagnosticKind::IdExhausted);
            return None;
        }
        let duration = def.charge_time.unwrap_or(0) as u64;
        let cost = def.cost;
        let mode = def.cost_mode.unwrap_or(CostMode::Prepay);
        let Some(payer) = self.resolve_operation_payer(caster, house, cost) else {
            self.abilities.reject(AbilityDiagnosticKind::Unsupported);
            return None;
        };
        let upfront_cost = OperationRecord::upfront_cost(cost, mode);
        match self.check_request_admission(
            house,
            caster,
            ability,
            None,
            upfront_cost.map(|cost| (payer, cost)),
            crate::operations::AdmissionOrder::ConditionFirst,
        ) {
            crate::operations::AdmissionResult::Allowed => {}
            crate::operations::AdmissionResult::ConditionDenied => {
                self.abilities.reject(AbilityDiagnosticKind::StartCondition);
                return None;
            }
            crate::operations::AdmissionResult::WorkLimit => {
                self.abilities
                    .reject(AbilityDiagnosticKind::AdmissionWorkLimit);
                return None;
            }
            crate::operations::AdmissionResult::InsufficientFunds => {
                self.abilities
                    .reject(AbilityDiagnosticKind::InsufficientFunds);
                return None;
            }
        }
        let rate = self.combined_modifier(caster, engine_schema::ModifierKind::RechargeSpeed);
        let operation = self.create_operation(
            ability,
            house,
            payer,
            Some(WorkClock::new(duration, self.frame, rate)),
        );
        let id = self
            .mount_operation_cast(caster, operation, false)
            .expect("cast id checked");
        if let Some(cost) = upfront_cost
            && cost.amount > 0
        {
            self.ability_counter_delta(payer.expect("cost has payer"), cost.counter, -cost.amount);
        }
        self.schedule_charge(operation);
        Some(id)
    }
    pub(super) fn select_active_target(
        &mut self,
        house: HouseId,
        caster_id: EntityId,
        cast: CastId,
        target: AbilityTarget,
    ) {
        let Some(caster) = self.registry.get(caster_id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        if !self.is_spatial(caster) {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        }
        let Some(handle) = self.operation_store.casts.find(caster, cast) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        let session = self
            .operation_store
            .casts
            .get(handle)
            .expect("indexed cast");
        let operation = self.operation_store.record(session.operation);
        if operation.initiator_house != house || self.owner_slot(caster) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if operation.trigger.is_automatic() {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            return;
        }
        if !operation.charge_complete || self.cast_is_held(session) {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            return;
        }
        let def = &self.rules.abilities[operation.ability.0 as usize];
        let Some(step) = def
            .cast_steps
            .get(session.stage as usize)
            .and_then(|id| self.rules.cast_steps.get(id.0 as usize))
        else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            return;
        };
        let (entity, cell) = match (step.input, target) {
            (Some(CastInput::Entity), AbilityTarget::Entity(id)) => match self
                .registry
                .get(id)
                .and_then(|e| self.position_slot(e).map(|p| (Some(e), p.cell_floor())))
            {
                Some(v) => v,
                None => {
                    self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                    return;
                }
            },
            (Some(CastInput::Cell), AbilityTarget::Cell(cell)) => (None, cell),
            _ => {
                self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
                return;
            }
        };
        if self.map.as_ref().and_then(|map| map.cell(cell)).is_none() {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            return;
        }
        self.operation_store
            .casts
            .get_mut(handle)
            .unwrap()
            .selection = Some(Selection {
            public: target,
            entity,
            cell,
            prepared: false,
        });
        self.set_cast_ready(handle, self.frame);
    }
    pub(super) fn cancel_active_ability(
        &mut self,
        house: HouseId,
        caster_id: EntityId,
        id: CastId,
    ) {
        let Some(caster) = self.registry.get(caster_id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        let Some(handle) = self.operation_store.casts.find(caster, id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if self.operation_store.record(handle).initiator_house != house
            || self.owner_slot(caster) != Some(house)
        {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        self.finish_session_cast(handle, false, true);
    }
    fn remove_cast(&mut self, operation: OperationHandle, refund: bool) {
        self.remove_cast_retiring(operation, refund, &[]);
    }

    fn remove_cast_retiring(
        &mut self,
        operation: OperationHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        if self.operation_store.casts.get(operation).is_none() {
            return;
        }
        self.remove_cast_ready(operation);
        self.remove_charge(operation);
        let session = self
            .operation_store
            .casts
            .remove(operation)
            .expect("live cast");
        let record = *self.operation_store.record(operation);
        if let Some(weapon) = record.trigger.weapon() {
            self.unregister_weapon_operation(weapon.shooter, weapon.weapon_index, operation);
        }
        self.remove_cast_watchers(operation, &session.captured, &session.watcher_indices);
        if record.queue.is_none() && refund {
            self.credit_operation_refund(record, retiring);
        }
        self.release_operation(operation);
    }

    fn affected_casts(&self, entities: &[SlotHandle]) -> Vec<OperationHandle> {
        let mut affected = Vec::new();
        for &entity in entities {
            if let Some(watchers) = self.abilities.watchers.get(entity.slot as usize) {
                affected.extend(
                    watchers
                        .iter()
                        .filter(|w| w.member == entity)
                        .map(|w| w.operation),
                );
            }
            affected.extend(self.operation_store.casts.for_caster(entity));
        }
        affected.sort_unstable_by_key(|&op| {
            self.operation_store.casts.get(op).map(|s| (s.caster, s.id))
        });
        affected.dedup();
        affected
    }

    /// Resolve captured and caster invalidations against one event pre-state.
    pub(super) fn invalidated_cast_operations(
        &self,
        entities: &[SlotHandle],
    ) -> Vec<(OperationHandle, bool)> {
        self.affected_casts(entities)
            .into_iter()
            .filter_map(|operation| {
                let session = self.operation_store.casts.get(operation)?;
                let record = self.operation_store.record(operation);
                let steps = self.rules.abilities[record.ability.0 as usize]
                    .cast_steps
                    .len();
                if session.executing && usize::from(session.stage) + 1 >= steps {
                    return None;
                }
                if record.queue.is_some() {
                    Some((operation, true))
                } else {
                    (record.paid > 0 && record.cost.is_some() && !record.refund_committed)
                        .then_some((operation, false))
                }
            })
            .collect()
    }

    pub(super) fn remove_ability_entity(&mut self, entity: SlotHandle) {
        let affected = self.affected_casts(&[entity]);
        let mut refunds = Vec::new();
        for operation in affected {
            let Some(session) = self
                .operation_store
                .casts
                .get(operation)
                .map(Session::metadata)
            else {
                continue;
            };
            if session.executing {
                self.operation_store
                    .casts
                    .get_mut(operation)
                    .unwrap()
                    .invalidated = true;
                continue;
            }
            let record = *self.operation_store.record(operation);
            if record.queue.is_none() {
                refunds.extend(self.operation_refund_credit(record, &[]));
            }
            if let Some(queued) = record.queue {
                self.remove_cast(operation, false);
                self.finish_queued_cast(
                    queued.lane,
                    queued.id,
                    session.caster,
                    false,
                    !record.refund_committed,
                );
            } else {
                self.remove_cast(operation, false);
            }
        }
        self.credit_operation_refunds(&mut refunds);
        self.retire_ability_cooldowns(entity);
    }

    pub(crate) fn cancel_payer_cast_operations(
        &mut self,
        entity: SlotHandle,
        refund: bool,
        retiring: &[SlotHandle],
    ) {
        let mut operations = Vec::new();
        self.operation_store
            .visit_payer_operations(entity, |operation| operations.push(operation));
        operations.sort_unstable();
        for operation in operations {
            let Some(session) = self
                .operation_store
                .casts
                .get(operation)
                .map(Session::metadata)
            else {
                continue;
            };
            let record = *self.operation_store.record(operation);
            if record.queue.is_some() {
                continue;
            }
            if session.executing {
                let steps = self.rules.abilities[record.ability.0 as usize]
                    .cast_steps
                    .len();
                if usize::from(session.stage) + 1 < steps {
                    self.operation_store
                        .casts
                        .get_mut(operation)
                        .unwrap()
                        .invalidated = true;
                }
                continue;
            }
            self.remove_cast_retiring(operation, refund, retiring);
        }
    }
    fn start_cast_cooldown(&mut self, session: &Session) {
        let ability = self.operation_store.record(session.operation).ability;
        let delay = self.rules.abilities[ability.0 as usize]
            .cooldown
            .unwrap_or(0) as u64;
        if delay == 0 || !self.is_alive_slot(session.caster) {
            return;
        }
        self.set_ability_cooldown(session.caster, ability, delay);
    }
}
