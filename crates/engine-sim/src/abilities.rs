// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Active, sparse ability sessions and their bounded frame scheduler.
use super::*;
use engine_schema::{AbilityId, CastInput, CostMode, TriggerMode};
mod advance;
mod capture;
pub(crate) mod charge;
mod hash;
mod hold;
mod queued;
use crate::slot_deadline::{SlotDeadline, SlotDeadlineHeap};
use crate::work_clock::WorkClock;
mod validation;
mod view;
use capture::Watcher;
use queued::QueuedCast;
pub(super) use validation::{validate_active_ability, validate_cast_fields};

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
}
struct Session {
    id: CastId,
    caster: SlotHandle,
    house: HouseId,
    ability: AbilityId,
    stage: u16,
    clock: WorkClock,
    charge_complete: bool,
    held: bool,
    queued: Option<QueuedCast>,
    charge_due: Option<u64>,
    waiting_for_charge_funds: bool,
    paid: i64,
    cost: Option<(CounterId, i64)>,
    mode: CostMode,
    selection: Option<Selection>,
    captured: CapturedGroup,
    watcher_indices: Vec<usize>,
    executing: bool,
    invalidated: bool,
    refund_committed: bool,
}
type CapturedGroup = Vec<(SlotHandle, i32, i32)>;
impl Session {
    // Only scalar scheduling state is copied; captured links stay in the session.
    fn metadata(&self) -> Self {
        Self {
            id: self.id,
            caster: self.caster,
            house: self.house,
            ability: self.ability,
            stage: self.stage,
            clock: self.clock,
            charge_complete: self.charge_complete,
            held: self.held,
            queued: self.queued,
            charge_due: self.charge_due,
            waiting_for_charge_funds: self.waiting_for_charge_funds,
            paid: self.paid,
            cost: self.cost,
            mode: self.mode,
            selection: self.selection,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: self.executing,
            invalidated: self.invalidated,
            refund_committed: self.refund_committed,
        }
    }
    fn charging(&self) -> bool {
        !self.charge_complete
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Ready {
    pub(crate) due: u64,
    pub(crate) caster: SlotHandle,
}
impl SlotDeadline for Ready {
    fn owner(self) -> SlotHandle {
        self.caster
    }
    fn frame(self) -> u64 {
        self.due
    }
}
#[derive(Default)]
struct Cooldowns {
    generation: u32,
    entries: Vec<(AbilityId, u64)>,
}
#[derive(Default)]
pub(super) struct Abilities {
    sessions: Vec<Option<Session>>,
    watchers: Vec<Vec<Watcher>>,
    capture_count: usize,
    cooldowns: Vec<Option<Cooldowns>>,
    ready: SlotDeadlineHeap<Ready>,
    charge_schedule: charge::ChargeSchedule,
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
    pub(super) stage: u16,
    pub(super) target: Option<SlotHandle>,
    pub(super) target_cell: Option<CellCoord>,
    pub(super) captured: &'a [(SlotHandle, i32, i32)],
    /// On the final stage this must be arbitrated in the same transaction as effects.
    pub(super) pay_on_cast: Option<(CounterId, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastStepResult {
    Completed,
    Blocked,
    Rejected,
}

impl Abilities {
    fn session(&self, caster: SlotHandle) -> Option<&Session> {
        self.sessions
            .get(caster.slot as usize)
            .and_then(Option::as_ref)
            .filter(|s| s.caster == caster)
    }
    fn session_mut(&mut self, caster: SlotHandle) -> Option<&mut Session> {
        self.sessions
            .get_mut(caster.slot as usize)
            .and_then(Option::as_mut)
            .filter(|s| s.caster == caster)
    }
    fn reject(&mut self, kind: AbilityDiagnosticKind) {
        self.diagnostics.push(AbilityDiagnostic { kind });
    }
}

impl Sim {
    fn cast_is_held(&self, session: &Session) -> bool {
        session.queued.map_or(session.held, |queued| {
            self.queued_order_is_held(queued.lane, queued.order, session.caster)
        })
    }
    pub(super) fn reject_ability(&mut self, kind: AbilityDiagnosticKind) {
        self.abilities.reject(kind);
    }
    /// Reports bounded scheduler work without scanning idle sessions.
    pub fn ability_work(&self) -> AbilityWork {
        AbilityWork {
            ready_pending: self.abilities.ready.len() + self.abilities.charge_schedule.len(),
            due_deferred: self
                .abilities
                .ready
                .head()
                .is_some_and(|node| node.due <= self.frame),
            ..self.abilities.work
        }
    }
    pub fn ability_diagnostics(&self) -> &[AbilityDiagnostic] {
        &self.abilities.diagnostics
    }
    pub fn ability_cooldown_until(&self, caster: EntityId, ability: AbilityId) -> Option<u64> {
        let caster = self.registry.get(caster)?;
        self.abilities
            .cooldowns
            .get(caster.slot as usize)?
            .as_ref()
            .filter(|c| c.generation == caster.generation)?
            .entries
            .iter()
            .find(|&&(id, due)| id == ability && due > self.frame)
            .map(|&(_, due)| due)
    }
    fn ability_counter_delta(&mut self, house: HouseId, counter: CounterId, delta: i64) {
        let target = SlotTarget::House(house);
        if self.operation_write_counter(house, counter, delta) {
            self.operation_counter_events
                .push(Event::counter(target, counter, 0));
        }
    }
    fn can_pay_ability(&self, house: HouseId, counter: CounterId, amount: i64) -> bool {
        self.operation_can_pay(house, counter, amount)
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
        if def.trigger_mode != Some(TriggerMode::Active) {
            self.abilities.reject(AbilityDiagnosticKind::Unsupported);
            return None;
        }
        if self.abilities.session(caster).is_some() {
            self.abilities.reject(AbilityDiagnosticKind::Busy);
            return None;
        }
        if self
            .abilities
            .cooldowns
            .get(caster.slot as usize)
            .and_then(Option::as_ref)
            .filter(|c| c.generation == caster.generation)
            .is_some_and(|c| {
                c.entries
                    .iter()
                    .any(|&(id, due)| id == ability && due > self.frame)
            })
        {
            self.abilities.reject(AbilityDiagnosticKind::Cooldown);
            return None;
        }
        if self.abilities.exhausted {
            self.abilities.reject(AbilityDiagnosticKind::IdExhausted);
            return None;
        }
        let duration = def.charge_time.unwrap_or(0) as u64;
        let cost = def.cost.map(|c| (c.counter, c.amount));
        let mode = def.cost_mode.unwrap_or(CostMode::Prepay);
        match self.check_ability_admission(house, caster, ability, None) {
            Ok(true) => {}
            Ok(false) => {
                self.abilities.reject(AbilityDiagnosticKind::StartCondition);
                return None;
            }
            Err(()) => {
                self.abilities
                    .reject(AbilityDiagnosticKind::AdmissionWorkLimit);
                return None;
            }
        }
        if mode == CostMode::Prepay
            && cost.is_some_and(|(counter, amount)| !self.can_pay_ability(house, counter, amount))
        {
            self.abilities
                .reject(AbilityDiagnosticKind::InsufficientFunds);
            return None;
        }
        let id = CastId(self.abilities.next_id);
        if let Some(next) = self.abilities.next_id.checked_add(1) {
            self.abilities.next_id = next;
        } else {
            self.abilities.exhausted = true;
        }
        let paid = if mode == CostMode::Prepay {
            cost.map_or(0, |(_, amount)| amount)
        } else {
            0
        };
        let rate = self.combined_modifier(caster, engine_schema::ModifierKind::RechargeSpeed);
        let index = caster.slot as usize;
        if self.abilities.sessions.len() <= index {
            self.abilities.sessions.resize_with(index + 1, || None);
        }
        self.abilities.sessions[index] = Some(Session {
            id,
            caster,
            house,
            ability,
            stage: 0,
            clock: WorkClock::new(duration, self.frame, rate),
            charge_complete: false,
            held: false,
            queued: None,
            charge_due: None,
            waiting_for_charge_funds: false,
            paid,
            cost,
            mode,
            selection: None,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: false,
            invalidated: false,
            refund_committed: false,
        });
        if let Some((counter, amount)) = cost
            && paid > 0
        {
            self.ability_counter_delta(house, counter, -amount);
        }
        self.schedule_charge(caster);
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
        let Some(session) = self.abilities.session(caster) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if session.id != cast {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        }
        if session.house != house || self.owner_slot(caster) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        if session.charging() || self.cast_is_held(session) {
            self.abilities.reject(AbilityDiagnosticKind::InvalidTarget);
            return;
        }
        let def = &self.rules.abilities[session.ability.0 as usize];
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
        self.abilities.session_mut(caster).unwrap().selection = Some(Selection {
            public: target,
            entity,
            cell,
            prepared: false,
        });
        self.abilities.ready.set(Ready {
            due: self.frame,
            caster,
        });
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
        let Some(s) = self.abilities.session(caster) else {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        };
        if s.id != id {
            self.abilities.reject(AbilityDiagnosticKind::InvalidCast);
            return;
        }
        if s.house != house || self.owner_slot(caster) != Some(house) {
            self.abilities.reject(AbilityDiagnosticKind::NotOwner);
            return;
        }
        self.finish_session_cast(caster, false, true);
    }
    fn remove_cast(&mut self, caster: SlotHandle, refund: bool) {
        let Some(s) = self
            .abilities
            .sessions
            .get_mut(caster.slot as usize)
            .and_then(Option::take)
        else {
            return;
        };
        if s.caster != caster {
            self.abilities.sessions[caster.slot as usize] = Some(s);
            return;
        }
        self.abilities.ready.remove(caster);
        self.abilities.charge_schedule.remove(caster);
        if s.waiting_for_charge_funds
            && let Some((counter, _)) = s.cost
        {
            self.abilities
                .charge_schedule
                .unblock((s.house, counter), caster);
        }
        self.abilities
            .remove_watchers(s.caster, s.id, &s.captured, &s.watcher_indices);
        if refund
            && !s.refund_committed
            && s.paid > 0
            && let Some((counter, _)) = s.cost
        {
            self.ability_counter_delta(s.house, counter, s.paid);
        }
    }
    /// Snapshot each affected session once across all destroyed entities.
    pub(super) fn ability_refunds_for_destroy(
        &self,
        entities: &[SlotHandle],
    ) -> Vec<(SlotHandle, CastId, HouseId, CounterId, i64)> {
        let mut affected = Vec::new();
        for &entity in entities {
            if let Some(watchers) = self.abilities.watchers.get(entity.slot as usize) {
                affected.extend(
                    watchers
                        .iter()
                        .filter(|watcher| watcher.member == entity)
                        .map(|watcher| (watcher.caster, watcher.cast)),
                );
            }
            if let Some(session) = self.abilities.session(entity) {
                affected.push((entity, session.id));
            }
        }
        affected.sort_unstable();
        affected.dedup();
        affected
            .into_iter()
            .filter_map(|(caster, id)| {
                let session = self
                    .abilities
                    .session(caster)
                    .filter(|session| session.id == id)?;
                let count = self.rules.abilities[session.ability.0 as usize]
                    .cast_steps
                    .len();
                if session.executing && usize::from(session.stage) + 1 >= count {
                    return None;
                }
                let (counter, _) = session.cost?;
                (session.paid > 0 && !session.refund_committed).then_some((
                    caster,
                    id,
                    session.house,
                    counter,
                    session.paid,
                ))
            })
            .collect()
    }
    /// Call only after the refund's containing bucket has passed preflight.
    pub(super) fn mark_ability_refunds_for_destroy(&mut self, entity: SlotHandle) {
        for (caster, id, _, _, _) in self.ability_refunds_for_destroy(&[entity]) {
            if let Some(session) = self
                .abilities
                .session_mut(caster)
                .filter(|session| session.id == id)
            {
                session.refund_committed = true;
            }
        }
        for (_, _, caster) in self.queued_casts_invalidated_by(&[entity]) {
            if let Some(session) = self.abilities.session_mut(caster) {
                session.refund_committed = true;
            }
        }
    }
    pub(super) fn remove_ability_entity(&mut self, entity: SlotHandle) {
        let mut affected: Vec<_> = self
            .abilities
            .watchers
            .get(entity.slot as usize)
            .into_iter()
            .flatten()
            .filter(|watcher| watcher.member == entity)
            .map(|watcher| (watcher.caster, watcher.cast))
            .collect();
        if let Some(s) = self.abilities.session(entity) {
            affected.push((entity, s.id));
        }
        affected.sort_unstable();
        affected.dedup();
        let mut refunds = Vec::new();
        for (caster, id) in affected {
            let Some(s) = self
                .abilities
                .session(caster)
                .filter(|s| s.id == id)
                .map(Session::metadata)
            else {
                continue;
            };
            if s.executing {
                self.abilities.session_mut(caster).unwrap().invalidated = true;
                continue;
            }
            if !s.refund_committed
                && s.paid > 0
                && let Some((counter, _)) = s.cost
            {
                refunds.push(((s.house, counter), i128::from(s.paid)));
            }
            if let Some(queued) = s.queued {
                self.remove_cast(caster, false);
                self.finish_queued_cast(
                    queued.lane,
                    queued.order,
                    caster,
                    false,
                    !s.refund_committed,
                );
            } else {
                self.remove_cast(caster, false);
            }
        }
        refunds.sort_unstable_by_key(|entry| entry.0);
        let mut i = 0;
        while i < refunds.len() {
            let ((house, counter), mut amount) = refunds[i];
            i += 1;
            while i < refunds.len() && refunds[i].0 == (house, counter) {
                amount += refunds[i].1;
                i += 1;
            }
            let target = SlotTarget::House(house);
            if let Some(value) = self.counter_candidate(target, counter, amount) {
                self.set_counter(target, counter, value);
                self.operation_counter_events
                    .push(Event::counter(target, counter, 0));
            }
        }
        if let Some(slot) = self.abilities.cooldowns.get_mut(entity.slot as usize) {
            *slot = None;
        }
    }
    fn start_cast_cooldown(&mut self, session: &Session) {
        let delay = self.rules.abilities[session.ability.0 as usize]
            .cooldown
            .unwrap_or(0) as u64;
        if delay == 0 || !self.is_alive_slot(session.caster) {
            return;
        }
        let index = session.caster.slot as usize;
        if self.abilities.cooldowns.len() <= index {
            self.abilities.cooldowns.resize_with(index + 1, || None);
        }
        let c = self.abilities.cooldowns[index].get_or_insert_with(|| Cooldowns {
            generation: session.caster.generation,
            entries: Vec::new(),
        });
        if c.generation != session.caster.generation {
            *c = Cooldowns {
                generation: session.caster.generation,
                entries: Vec::new(),
            };
        }
        c.entries.retain(|&(_, due)| due > self.frame);
        match c
            .entries
            .binary_search_by_key(&session.ability, |&(id, _)| id)
        {
            Ok(i) => c.entries[i].1 = self.frame.saturating_add(delay),
            Err(i) => c
                .entries
                .insert(i, (session.ability, self.frame.saturating_add(delay))),
        }
    }
}
