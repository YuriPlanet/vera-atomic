// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Active, sparse ability sessions and their bounded frame scheduler.
mod actor;
pub use actor::AbilityCaster;
pub(crate) use actor::CastActor;
mod cancellation;
mod dispatch;
pub use dispatch::DispatchSummary;

use super::*;
use engine_schema::{AbilityId, CastInput, TriggerMode};
mod advance;
mod approach;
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
pub(crate) use validation::{
    validate_active_ability, validate_automatic_cast_fields, validate_cast_fields,
    validate_weapon_cast_fields, weapon_cell_inputs_resolvable,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CastId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityTarget {
    Entity(EntityId),
    /// A plain cell-center target with no authored surface layer.
    Cell(CellCoord),
    /// An explicit surface node and exact world point; surface 0 is valid.
    Surface(SurfaceTarget),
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
    pub caster: AbilityCaster,
    pub house: HouseId,
    pub ability: AbilityId,
    pub stage: u16,
    pub attempt: u16,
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
    Disabled,
    Busy,
    Cooldown,
    StartCondition,
    AdmissionWorkLimit,
    InsufficientFunds,
    InvalidCast,
    InvalidTarget,
    CaptureBudget,
    NoEffect,
    /// A placement branch found no destination while the containing action committed.
    PlacementSkipped(DiagnosticKind),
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
    allow_empty: bool,
    admission: engine_schema::StepAdmission,
    input: Option<CastInput>,
    target_filter: Option<engine_schema::FilterId>,
    require_visible_status: Option<engine_schema::StatusId>,
    capture: engine_schema::CapturePlan,
    auto_search_area: Option<engine_schema::SearchAreaId>,
    auto_search_origin: Option<engine_schema::AutoSearchOrigin>,
}
#[derive(Clone, Copy)]
struct Approach {
    goal: CellCoord,
    owner: HouseId,
    /// Last leg into the selected footprint. The origin lease stays put.
    entering: bool,
}

pub(crate) struct Session {
    pub(crate) id: CastId,
    pub(crate) caster: CastActor,
    pub(crate) operation: OperationHandle,
    pub(crate) caster_index: usize,
    approach: Option<Approach>,
    stage: u16,
    attempt: u16,
    selection: Option<Selection>,
    /// Authored selections from the first shot, reused and revalidated for bursts.
    burst_inputs: Vec<(u16, Selection)>,
    previous_target: Option<AbilityTarget>,
    shot_committed: bool,
    captured: CapturedGroup,
    watcher_indices: Vec<usize>,
    executing: bool,
    invalidated: bool,
    pub(super) ready_due: Option<u64>,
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
            approach: self.approach,
            stage: self.stage,
            attempt: self.attempt,
            selection: self.selection,
            burst_inputs: Vec::new(),
            previous_target: self.previous_target,
            shot_committed: self.shot_committed,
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
pub(crate) struct Abilities {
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
pub(crate) struct CastExecution<'a> {
    pub(crate) previous: Option<AbilityTarget>,
    pub(crate) burst_index: u16,
    pub(crate) id: CastId,
    pub(crate) caster: CastActor,
    pub(crate) house: HouseId,
    pub(crate) ability: AbilityId,
    pub(crate) had_prior_commit: bool,
    pub(crate) stage: u16,
    pub(crate) target: Option<SlotHandle>,
    pub(crate) target_cell: Option<CellCoord>,
    pub(crate) target_surface: Option<SurfaceTarget>,
    pub(crate) captured: &'a [(SlotHandle, i32, i32)],
    /// On the final stage this must be arbitrated in the same transaction as effects.
    pub(crate) pay_on_cast: Option<(PayerAccount, CounterId, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CastStepResult {
    Completed,
    CompletedEmpty,
    Deferred,
    WaitingExit,
    Blocked,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CastProgress {
    Settled,
    WeaponCommitted,
    Deferred,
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
    ) -> (u64, CastActor, CastId) {
        let session = store.casts.get(operation).expect("scheduled cast");
        (
            session.ready_due.expect("scheduled deadline"),
            session.caster,
            session.id,
        )
    }

    pub(crate) fn remove_cast_ready(&mut self, operation: OperationHandle) {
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
    pub(crate) fn reject_ability(&mut self, kind: AbilityDiagnosticKind) {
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
    pub fn ability_cooldown_until(
        &self,
        caster: impl Into<AbilityCaster>,
        ability: AbilityId,
    ) -> Option<u64> {
        let caster = self.resolve_caster(caster.into())?;
        self.ability_cooldown_due(caster, ability)
    }
    pub(crate) fn reset_ability_diagnostics(&mut self) {
        self.abilities.diagnostics.clear();
        self.abilities.work = AbilityWork::default();
        self.abilities.charge_started = false;
    }

    /// A target-acquiring ability shares its in-flight operation across triggers.
    pub(crate) fn ability_in_flight(&self, caster: SlotHandle, ability: AbilityId) -> bool {
        self.lending_to(caster, ability).is_some()
            || self.weapon_operation(caster, ability).is_some()
            || self
                .operation_store
                .casts
                .iter_caster(caster)
                .any(|op| self.operation_store.record(op).ability == ability)
    }

    pub(crate) fn ability_in_flight_bounded(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        crate::spatial::spend(budget)?;
        if self.lending_to(caster, ability).is_some()
            || self.weapon_operation(caster, ability).is_some()
        {
            return Ok(true);
        }
        let mut found = false;
        for op in self.operation_store.casts.iter_caster(caster) {
            crate::spatial::spend(budget)?;
            if self.operation_store.record(op).ability == ability {
                found = true;
            }
        }
        Ok(found)
    }

    pub(crate) fn targeted_ability_disabled(
        &self,
        caster: impl Into<CastActor>,
        ability: AbilityId,
    ) -> bool {
        let Some(caster) = caster.into().entity() else {
            return false;
        };
        self.rules.abilities[ability.0 as usize]
            .search_area
            .is_some()
            && self.combined_modifier(caster, engine_schema::ModifierKind::AttackSpeed) == 0
    }
    /// Spatial units always own a world clock. A non-spatial passenger may
    /// advance only a weapon operation that borrows a live host fire port.
    pub(crate) fn ability_caster_active(
        &self,
        caster: impl Into<CastActor>,
        ability: AbilityId,
    ) -> bool {
        let Some(caster) = caster.into().entity() else {
            return true;
        };
        self.is_spatial(caster)
            || self
                .rules
                .abilities
                .get(ability.0 as usize)
                .is_some_and(|definition| {
                    definition.search_area.is_some() && self.weapon_pose(caster).is_some()
                })
    }
    /// Structural and lifecycle gates precede the condition and payment checks.
    pub(crate) fn direct_ability_gate(
        &self,
        house: HouseId,
        caster: CastActor,
        ability: AbilityId,
    ) -> Result<&engine_schema::AbilityDef, AbilityDiagnosticKind> {
        use AbilityDiagnosticKind as Denied;
        let Some(def) = self.rules.abilities.get(ability.0 as usize) else {
            return Err(Denied::Unsupported);
        };
        if caster
            .entity()
            .is_some_and(|e| !self.is_spatial(e) || self.is_attachment(e) || self.orders_blocked(e))
        {
            return Err(Denied::InvalidCaster);
        }
        if !self.has_cast_authority(caster, ability) {
            return Err(Denied::NotMounted);
        }
        if !def
            .activation
            .triggers
            .is_some_and(TriggerMode::allows_active)
        {
            return Err(Denied::Unsupported);
        }
        if def.activation.sustain.is_some()
            || (!def.select_conditions.is_empty()
                && self.weapons.first_input_step(ability).is_none())
        {
            return Err(Denied::InvalidTarget);
        }
        if self.targeted_ability_disabled(caster, ability)
            || self.product_order_capacity(house, ability) == 0
        {
            return Err(Denied::Disabled);
        }
        if (def.search_area.is_some()
            && caster
                .entity()
                .is_some_and(|e| self.ability_in_flight(e, ability)))
            || self.operation_store.casts.iter_caster(caster).any(|op| {
                let record = self.operation_store.record(op);
                record.queue.is_none()
                    && record.trigger.occupies_direct_slot()
                    && record.ability == ability
            })
        {
            return Err(Denied::Busy);
        }
        if self.ability_cooldown_due(caster, ability).is_some() {
            return Err(Denied::Cooldown);
        }
        if self.abilities.exhausted {
            return Err(Denied::IdExhausted);
        }

        Ok(def)
    }

    // Same test for the command and read-only clients. Only the caller owns the work budget.
    pub(crate) fn direct_ability_check(
        &self,
        house: HouseId,
        caster: CastActor,
        ability: AbilityId,
        remaining: &mut usize,
    ) -> Result<(Option<PayerAccount>, u64), AbilityDiagnosticKind> {
        use crate::operations::{AdmissionOrder, AdmissionResult, OperationAdmission};
        use AbilityDiagnosticKind as Denied;
        let def = self.direct_ability_gate(house, caster, ability)?;
        let cost = def.costs().first().copied();
        let Some(payer) = self.resolve_operation_payer(caster, house, cost) else {
            return Err(Denied::Unsupported);
        };
        let upfront_cost = OperationRecord::upfront_cost(def.payment.first());
        let request = OperationAdmission {
            ability,
            event: Event {
                bucket: None,
                subject: caster.target(),
                source: caster.entity(),
                caster_house: Some(house),
                target: None,
                target_cell: None,
                target_surface: None,
                depth: 0,
                sequence_parent: None,
            },
            payment: upfront_cost.map(|cost| (payer, cost)),
            payment_work: false,
            order: AdmissionOrder::ConditionFirst,
        };
        let event = request.event;
        match self.check_operation_admission(request, remaining) {
            AdmissionResult::Allowed => self
                .sampled_charge_duration(ability, event, remaining)
                .map(|duration| (payer, duration))
                .map_err(|()| Denied::AdmissionWorkLimit),
            AdmissionResult::ConditionDenied => Err(Denied::StartCondition),
            AdmissionResult::WorkLimit => Err(Denied::AdmissionWorkLimit),
            AdmissionResult::InsufficientFunds => Err(Denied::InsufficientFunds),
        }
    }

    pub(crate) fn request_active_ability(
        &mut self,
        house: HouseId,
        caster: AbilityCaster,
        ability: AbilityId,
    ) -> Option<(CastId, OperationHandle)> {
        if house.0 as usize >= self.houses.len() {
            self.abilities.reject(AbilityDiagnosticKind::InvalidHouse);
            return None;
        }
        let Some(caster) = self.resolve_caster(caster) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return None;
        };
        if caster.owner(self) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return None;
        }
        let mut remaining = self.operation_store.admission_work[house.0 as usize];
        let check = self.direct_ability_check(house, caster, ability, &mut remaining);
        self.operation_store.admission_work[house.0 as usize] = remaining;
        let (payer, duration) = match check {
            Ok(payer) => payer,
            Err(reason) => {
                self.abilities.reject(reason);
                return None;
            }
        };
        let (id, operation) = self.begin_direct_cast(
            caster,
            house,
            ability,
            payer,
            crate::operation_store::TriggerContext::Manual,
            duration,
        );
        let def = &self.rules.abilities[ability.0 as usize];
        if let Some(cost) = OperationRecord::upfront_cost(def.payment.first()) {
            self.debit_installments(*self.operation_store.record(operation), 0, cost.amount);
        }
        Some((id, operation))
    }

    pub(crate) fn cast_ids_left(&self) -> u64 {
        if self.abilities.exhausted {
            0
        } else {
            (u64::MAX - self.abilities.next_id).saturating_add(1)
        }
    }

    /// The issuer or the event bucket owns the single upfront debit.
    pub(crate) fn begin_direct_cast(
        &mut self,
        caster: CastActor,
        house: HouseId,
        ability: AbilityId,
        payer: Option<PayerAccount>,
        trigger: crate::operation_store::TriggerContext,
        duration: u64,
    ) -> (CastId, OperationHandle) {
        let rate = self.ability_charge_rate(caster, ability);
        let operation = self.create_operation(
            ability,
            house,
            payer,
            Some(WorkClock::new(duration, self.frame, rate)),
        );
        self.operation_store.record_mut(operation).trigger = trigger;
        let id = self
            .mount_operation_cast(caster, operation, false)
            .expect("cast id checked");
        self.schedule_charge(operation);
        (id, operation)
    }
    pub(crate) fn select_active_target(
        &mut self,
        house: HouseId,
        caster_id: AbilityCaster,
        cast: CastId,
        stage: u16,
        attempt: u16,
        target: AbilityTarget,
    ) {
        let Some(caster) = self.resolve_caster(caster_id) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCaster);
            return;
        };
        if caster
            .entity()
            .is_some_and(|e| !self.is_spatial(e) || self.is_attachment(e) || self.orders_blocked(e))
        {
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
        if operation.initiator_house != house || caster.owner(self) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if operation.trigger.is_automatic()
            || session.stage != stage
            || session.attempt != attempt
            || session.selection.is_some()
            || operation.burst_remaining < self.rules.abilities[operation.ability.0 as usize].burst
        {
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
        let mut remaining = self.area_work_remaining;
        let selected = self.input_selection(house, step, target, &mut remaining);
        self.area_work_remaining = remaining;
        let selection = match selected {
            Ok(selection) => selection,
            Err(error) => {
                self.abilities.reject(error);
                return;
            }
        };
        self.operation_store
            .casts
            .get_mut(handle)
            .unwrap()
            .selection = Some(selection);
        self.set_cast_ready(handle, self.frame);
    }
}
