// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only observations for presentation. The caller binds the observer identity.
use super::*;
use crate::rules_eval::timers::TimerTarget;
use engine_schema::{
    AbilityId, QueueManagerId, SourceOp, UiBindingId, UiButtonId, UiSlotId, ValueInput, ValueOp,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiObservationError {
    InvalidHouse,
    InvalidEntity,
    NotOwner,
    InvalidReference,
    Unsupported,
    BudgetExceeded,
}

/// Work allowance for the application's button observation batch.
pub const MAX_UI_BUTTON_CONDITION_WORK: usize = 16_384;

/// Derived from immutable rules, never part of logical simulation state.
pub(crate) struct UiButtonValidationCache {
    buttons: Vec<[conditions::UiButtonValidation; 2]>,
    conditions: [conditions::UiConditions; 2],
}

impl UiButtonValidationCache {
    pub(crate) fn new(rules: &Rules) -> Self {
        let count = if rules.ui_buttons.is_empty() {
            0
        } else {
            rules.conditions.len()
        };
        let mut conditions = [(); 2].map(|()| conditions::UiConditions::new(count));
        let buttons = rules
            .ui_buttons
            .iter()
            .map(|button| {
                std::array::from_fn(|index| {
                    let supported =
                        |condition| Sim::ui_condition_supported(rules, condition, index == 1);
                    conditions[index].button(
                        rules,
                        [&button.visible_conditions, &button.enabled_conditions],
                        supported,
                    )
                })
            })
            .collect();
        Self {
            buttons,
            conditions,
        }
    }
}

#[cfg(test)]
mod tests;

mod inputs;
pub use inputs::UiHouseInputs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityBindingValue {
    pub binding: UiBindingId,
    pub slot: UiSlotId,
    pub counter: CounterId,
    pub value: i64,
    pub min: i64,
    pub max: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityBindingError {
    pub binding: UiBindingId,
    pub error: UiObservationError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiProgress {
    pub whole: u64,
    pub fraction_q32: u32,
    pub total: u64,
}
impl UiProgress {
    pub(crate) fn from_clock(clock: crate::work_clock::WorkClock, frame: u64) -> Self {
        let progress = clock.progress_at(frame);
        Self {
            whole: (progress >> 32) as u64,
            fraction_q32: progress as u32,
            total: clock.duration(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiQueueRef {
    Entity {
        entity: EntityId,
        manager: QueueManagerId,
    },
    House {
        manager: QueueManagerId,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiProductionPhase {
    Queued,
    Charging,
    Paused,
    Ready,
    WaitingExit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiProductionOrder {
    pub held: bool,
    pub waiting_for_funds: bool,
    pub id: ProductionOrderId,
    pub ability: AbilityId,
    pub progress: Option<UiProgress>,
    pub phase: UiProductionPhase,
    /// None means the assignment cannot be inferred from stored state.
    pub assigned: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiProductionQueue {
    pub key: UiQueueRef,
    pub capacity: u16,
    pub orders: Vec<UiProductionOrder>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAbilityPhase {
    Idle,
    Cooldown,
    Charging,
    WaitingTarget,
    Ready,
    Resolving,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiAbility {
    pub ability: AbilityId,
    /// Whether a new operation can pay its immediate prepaid cost.
    pub upfront_affordable: bool,
    pub cast: Option<CastId>,
    pub phase: UiAbilityPhase,
    pub progress: Option<UiProgress>,
    pub stage: Option<u16>,
    pub attempt: Option<u16>,
    pub selected: Option<AbilityTarget>,
    pub cooldown_until: Option<u64>,
    pub waiting_for_funds: bool,
    pub suspended: bool,
    pub zero_speed: bool,
    pub busy: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiEntityOperations {
    pub abilities: Vec<UiAbility>,
    pub queues: Vec<UiProductionQueue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiButtonContext {
    House,
    Entity(EntityId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiButtonObservation {
    pub button: UiButtonId,
    pub sort_weight: Option<i64>,
    pub visible: bool,
    pub enabled: bool,
}

impl Sim {
    /// Evaluate the observer's configured radar policy in the same house context as UI conditions.
    pub fn radar_enabled(&self, observer: HouseId) -> bool {
        let Some(condition) = self.rules.fog_of_war().radar_condition else {
            return true;
        };
        let mut budget = MAX_UI_BUTTON_CONDITION_WORK;
        self.observe_house_condition(observer, condition, &mut budget)
            .unwrap_or(false)
    }

    /// Evaluate a named condition in a house-only context, charging validation and evaluation work.
    pub fn observe_house_condition(
        &self,
        house: HouseId,
        condition: engine_schema::ConditionId,
        budget: &mut usize,
    ) -> Result<bool, UiObservationError> {
        self.observe_subject_condition(house, None, condition, budget)
    }

    /// Evaluate a presentation predicate in the same restricted context as
    /// an owned button. Never resolve private counters for a foreign actor.
    pub fn observe_entity_condition(
        &self,
        observer: HouseId,
        entity: EntityId,
        condition: engine_schema::ConditionId,
        budget: &mut usize,
    ) -> Result<bool, UiObservationError> {
        let subject = self.ui_owned(observer, entity)?;
        self.observe_subject_condition(observer, Some(subject), condition, budget)
    }

    fn observe_subject_condition(
        &self,
        house: HouseId,
        entity: Option<SlotHandle>,
        condition: engine_schema::ConditionId,
        budget: &mut usize,
    ) -> Result<bool, UiObservationError> {
        self.ui_house(house)?;
        if self.rules.conditions.get(condition.0 as usize).is_none() {
            return Err(UiObservationError::InvalidReference);
        }
        let op = Condition::Ref(condition);
        conditions::supported_list_bounded(&self.rules, &[op], budget, &|item| {
            Self::ui_condition_supported(&self.rules, item, entity.is_some())
        })
        .map_err(|exhausted| {
            if exhausted {
                UiObservationError::BudgetExceeded
            } else {
                UiObservationError::Unsupported
            }
        })?;
        let event = Event {
            bucket: None,
            subject: entity.map_or(SlotTarget::House(house), SlotTarget::Entity),
            source: None,
            caster_house: Some(house),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        self.target_condition(event, op, budget)
            .map_err(|()| UiObservationError::BudgetExceeded)
    }
    pub(crate) fn ui_house(&self, house: HouseId) -> Result<(), UiObservationError> {
        if house.0 as usize >= self.houses.len() {
            Err(UiObservationError::InvalidHouse)
        } else {
            Ok(())
        }
    }
    pub(crate) fn ui_owned(
        &self,
        house: HouseId,
        entity: EntityId,
    ) -> Result<SlotHandle, UiObservationError> {
        self.ui_house(house)?;
        let slot = self
            .registry
            .get(entity)
            .ok_or(UiObservationError::InvalidEntity)?;
        if self.owner_slot(slot) != Some(house) {
            return Err(UiObservationError::NotOwner);
        }
        Ok(slot)
    }

    /// Visit configured entity counter bindings without allocating per entity.
    /// Caller is responsible for deciding which entities are visible.
    pub fn visit_entity_bindings(
        &self,
        entity: EntityId,
        remaining: &mut usize,
        visitor: impl FnMut(Result<EntityBindingValue, EntityBindingError>),
    ) -> Result<(), UiObservationError> {
        let slot = self
            .registry
            .get(entity)
            .ok_or(UiObservationError::InvalidEntity)?;
        self.visit_entity_bindings_slot(slot, remaining, visitor)
    }

    pub(crate) fn visit_entity_bindings_slot(
        &self,
        slot: SlotHandle,
        remaining: &mut usize,
        mut visitor: impl FnMut(Result<EntityBindingValue, EntityBindingError>),
    ) -> Result<(), UiObservationError> {
        let template = self
            .template_slot(slot)
            .ok_or(UiObservationError::InvalidEntity)?;
        for &binding in &self.rules.templates()[template.0 as usize].ui_bindings {
            if *remaining == 0 {
                return Err(UiObservationError::BudgetExceeded);
            }
            *remaining -= 1;
            let result = (|| {
                let def = self
                    .rules
                    .ui_bindings
                    .get(binding.0 as usize)
                    .ok_or(UiObservationError::InvalidReference)?;
                let (Some(SourceOp::EntityCounter(counter)), Some(visual_slot)) =
                    (&def.source, def.visual_slot)
                else {
                    return Err(UiObservationError::Unsupported);
                };
                if self.rules.ui_slots.get(visual_slot.0 as usize).is_none() {
                    return Err(UiObservationError::InvalidReference);
                }
                let spec = self
                    .rules
                    .counters()
                    .get(counter.0 as usize)
                    .ok_or(UiObservationError::InvalidReference)?;
                if spec.scope != Scope::Entity {
                    return Err(UiObservationError::Unsupported);
                }
                let value = self
                    .counter_slot(SlotTarget::Entity(slot), *counter)
                    .ok_or(UiObservationError::InvalidReference)?;
                Ok(EntityBindingValue {
                    binding,
                    slot: visual_slot,
                    counter: *counter,
                    value,
                    min: spec.min,
                    max: spec.max,
                })
            })()
            .map_err(|error| EntityBindingError { binding, error });
            visitor(result);
        }
        Ok(())
    }

    /// Collect mounted operations in one bounded template pass.
    pub fn observe_entity_operations(
        &self,
        observer: HouseId,
        entity: EntityId,
        remaining: &mut usize,
    ) -> Result<UiEntityOperations, UiObservationError> {
        let slot = self.ui_owned(observer, entity)?;
        let template = self
            .template_slot(slot)
            .ok_or(UiObservationError::InvalidEntity)?;
        let mut abilities = Vec::new();
        let mut managers = Vec::new();
        for &id in &self.rules.templates()[template.0 as usize].abilities {
            if *remaining == 0 {
                return Err(UiObservationError::BudgetExceeded);
            }
            *remaining -= 1;
            let def = self
                .rules
                .abilities
                .get(id.0 as usize)
                .ok_or(UiObservationError::InvalidReference)?;
            if let Some(manager) = def.queue_manager {
                let queue = self
                    .rules
                    .queue_managers
                    .get(manager.0 as usize)
                    .ok_or(UiObservationError::InvalidReference)?;
                if queue.scope == Scope::Entity {
                    managers.push(manager);
                }
            } else if def
                .activation
                .triggers
                .is_some_and(engine_schema::TriggerMode::allows_active)
            {
                abilities.push(self.observe_mounted_ability(slot, id));
            }
        }
        abilities.sort_unstable_by_key(|ability| ability.ability);
        managers.sort_unstable();
        managers.dedup();
        let mut queues = Vec::with_capacity(managers.len());
        for manager in managers {
            queues.push(self.observe_production_inner(
                observer,
                UiQueueRef::Entity { entity, manager },
                true,
                Some(remaining),
            )?);
        }
        Ok(UiEntityOperations { abilities, queues })
    }

    /// Evaluate authored visibility and enabled expressions against a bounded read-only context.
    pub fn observe_ui_button(
        &self,
        observer: HouseId,
        context: UiButtonContext,
        button: UiButtonId,
        budget: &mut usize,
    ) -> Result<UiButtonObservation, UiObservationError> {
        self.ui_house(observer)?;
        let entity = match context {
            UiButtonContext::House => None,
            UiButtonContext::Entity(id) => Some(self.ui_owned(observer, id)?),
        };
        let def = self
            .rules
            .ui_buttons
            .get(button.0 as usize)
            .ok_or(UiObservationError::InvalidReference)?;
        let event = Event {
            bucket: None,
            subject: entity.map_or(SlotTarget::House(observer), SlotTarget::Entity),
            source: None,
            caster_house: Some(observer),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        let cache = &self.ui_button_validation;
        let context = usize::from(entity.is_some());
        let cost = cache.buttons[button.0 as usize][context]
            .charge(&self.rules, &cache.conditions[context], budget)
            .map_err(|exhausted| {
                if exhausted {
                    UiObservationError::BudgetExceeded
                } else {
                    UiObservationError::Unsupported
                }
            })?;
        // Validation eagerly visits the same nodes and value operations as evaluation.
        if *budget < cost {
            return Err(UiObservationError::BudgetExceeded);
        }
        let mut evaluate = |roots: &[Condition]| -> Result<bool, UiObservationError> {
            let mut result = true;
            for &condition in roots {
                result &= self
                    .target_condition(event, condition, budget)
                    .map_err(|_| UiObservationError::BudgetExceeded)?;
            }
            Ok(result)
        };
        let visible = evaluate(&def.visible_conditions)?;
        let enabled = evaluate(&def.enabled_conditions)?;
        Ok(UiButtonObservation {
            button,
            sort_weight: def.sort_weight,
            visible,
            enabled,
        })
    }

    pub(crate) fn ui_condition_supported(
        rules: &Rules,
        condition: Condition,
        has_entity: bool,
    ) -> bool {
        let entity = |actor| actor == ActorSelector::Self_ && has_entity;
        let actor = |value| {
            entity(value)
                || matches!(
                    value,
                    ActorSelector::OwnerHouse
                        | ActorSelector::CasterHouse
                        | ActorSelector::OwnerAlliance
                        | ActorSelector::OwnerSide
                        | ActorSelector::Global
                )
        };
        let value = |input: ValueInput| {
            if !values::value_supported(rules, input, false) {
                return false;
            }
            match input {
                ValueInput::Integer(_) => true,
                ValueInput::Counter(a, _) => actor(a),
                ValueInput::Expr(id) => rules.value_exprs.get(id.0 as usize).is_some_and(|expr| {
                    expr.ops.iter().all(|op| match *op {
                        ValueOp::HeightAboveSupport(a)
                        | ValueOp::FieldLevel(a, _)
                        | ValueOp::SiteLevel(a, _)
                        | ValueOp::Contributors(a)
                        | ValueOp::Hp(a)
                        | ValueOp::MaxHp(a) => entity(a),
                        ValueOp::Side(a) | ValueOp::Counter(a, _) => actor(a),
                        ValueOp::Distance(a, b) | ValueOp::Distance3D(a, b) => {
                            entity(a) && entity(b)
                        }
                        _ => true,
                    })
                }),
            }
        };
        match condition {
            Condition::Always
            | Condition::Chance { .. }
            | Condition::FramePhase { .. }
            | Condition::OwnerHasEntityWithTag(_) => true,
            Condition::HasTag { actor: a, .. } => actor(a),
            Condition::LinkedSurface(a, _)
            | Condition::ContentTag(a, ..)
            | Condition::HasContents(a)
            | Condition::HasAttachments(a)
            | Condition::InPassRange(a, _)
            | Condition::OnLand(a, _)
            | Condition::OnLayer(a, _)
            | Condition::NavigationIdle(a)
            | Condition::WeaponEngaged(a)
            | Condition::EntityAlive(a) => entity(a),
            Condition::HasStatus(a, status) => {
                entity(a) && rules.statuses.get(status.0 as usize).is_some()
            }
            Condition::SameAlliance(a, b) | Condition::SameOwner(a, b) => {
                a.resolves_owner() && b.resolves_owner() && actor(a) && actor(b)
            }
            Condition::CanEnterContainer(a, b) | Condition::Contains(a, b) => {
                entity(a) && entity(b)
            }
            Condition::TriggeredTimesGte(a, _, n) => {
                n >= 0 && (a == ActorSelector::Global || actor(a) && a.resolves_owner())
            }
            Condition::CompareValue { left, right, .. } => value(left) && value(right),
            Condition::OwnerBound(a) | Condition::OwnerLinksGte(a, _) => entity(a),
            Condition::HitBy(_) | Condition::Ref(_) | Condition::TransformFits(..) => false,
        }
    }
}

impl Sim {
    /// Read one authored reset clock from an owned ability, including its initial
    /// charge. The 1-based ordinal counts resets on the caster and its house
    /// in ability/step order. Other actors' signal identities remain private.
    pub fn observe_ability_timer(
        &self,
        observer: HouseId,
        entity: EntityId,
        ability: AbilityId,
        ordinal: std::num::NonZeroU8,
    ) -> Option<(u64, u64, bool)> {
        use engine_schema::ActorSelector;
        let slot = self.ui_owned(observer, entity).ok()?;
        let template = &self.rules.templates()[self.template_slot(slot)?.0 as usize];
        if !template.abilities.contains(&ability) {
            return None;
        }
        let def = self.rules.abilities.get(ability.0 as usize)?;
        let (actor, signal, total) = def.observable_reset(&self.rules.cast_steps, ordinal)?;
        let target = match actor {
            ActorSelector::Self_ => TimerTarget::Entity(slot),
            ActorSelector::OwnerHouse => TimerTarget::House(observer),
            _ => return None,
        };
        let (remaining, paused) = self.timers.time_left(target, signal, self.frame)?;
        Some((remaining, total, paused))
    }

    /// One reviewed, non-positional progress report per participating house.
    /// A running clock beats a held one. Equal clocks never expose slot order.
    /// Entity sources traverse a single tag index, never the entire world.
    pub fn public_timers(
        &self,
        binding: UiBindingId,
    ) -> [Option<(u64, u64, bool)>; crate::MAX_PLAYERS as usize] {
        let mut out = [None; crate::MAX_PLAYERS as usize];
        let Some(SourceOp::PublicTimer(ability, ordinal, stock, provider)) = self
            .rules
            .ui_bindings
            .get(binding.0 as usize)
            .and_then(|b| b.source)
        else {
            return out;
        };
        let def = &self.rules.abilities[ability.0 as usize];
        let Some((_, signal, total)) = std::num::NonZeroU8::new(ordinal)
            .and_then(|n| def.observable_reset(&self.rules.cast_steps, n))
        else {
            return out;
        };
        let max = self.rules.counters[stock.0 as usize].max;
        let mut offer = |owner: HouseId, target: SlotTarget, timer: TimerTarget| {
            if self.house_outcome(owner) != Some(crate::HouseOutcome::Active) {
                return;
            }
            let Some(value) = self.counter_slot(target, stock).filter(|v| *v > 0) else {
                return;
            };
            let (frames, paused) = if value == max {
                (0, false)
            } else if let Some(state) = self.timers.time_left(timer, signal, self.frame) {
                state
            } else {
                return;
            };
            let dst = &mut out[owner.0 as usize];
            if dst.is_none_or(|(old, _, held)| (paused, frames) < (held, old)) {
                *dst = Some((frames, total, paused));
            }
        };
        if let Some(tag) = provider {
            for slot in self.tagged_handles(tag) {
                if self.topology_blueprint_pending(slot) || !self.is_alive_slot(slot) {
                    continue;
                }
                let (Some(owner), Some(template)) =
                    (self.owner_slot(slot), self.template_slot(slot))
                else {
                    continue;
                };
                let mounted = &self.rules.templates()[template.0 as usize];
                if mounted.abilities.contains(&ability)
                    && mounted.events.contains(&signal)
                    && mounted.counters.contains(&stock)
                {
                    offer(owner, SlotTarget::Entity(slot), TimerTarget::Entity(slot));
                }
            }
        } else {
            for i in 0..self.houses.len() {
                let house = HouseId(i as u32);
                offer(house, SlotTarget::House(house), TimerTarget::House(house));
            }
        }
        out
    }
}
