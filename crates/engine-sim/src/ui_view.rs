// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only observations for presentation. The caller binds the observer identity.
use super::*;
use engine_schema::{
    AbilityId, QueueManagerId, SourceOp, UiBindingId, UiButtonId, UiPanelId, UiSlotId, ValueInput,
    ValueOp,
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

const UI_PRECHECK_WORK: usize = 262_144;
const UI_PRECHECK_PER_CONTEXT: usize = 16_384;

#[derive(Clone, Copy, Default)]
enum CachedUiValidation {
    #[default]
    Deferred,
    Ready {
        supported: bool,
        cost: usize,
        threshold: usize,
    },
}

/// Derived from immutable rules, never part of logical simulation state.
pub(super) struct UiButtonValidationCache(Vec<[CachedUiValidation; 2]>);

impl UiButtonValidationCache {
    pub(super) fn new(rules: &Rules) -> Self {
        Self::with_budget(rules, UI_PRECHECK_WORK)
    }

    fn with_budget(rules: &Rules, mut global: usize) -> Self {
        let mut entries = Vec::with_capacity(rules.ui_buttons.len());
        for button in &rules.ui_buttons {
            let mut cached = [CachedUiValidation::Deferred; 2];
            for (index, entry) in cached.iter_mut().enumerate() {
                if global == 0 {
                    break;
                }
                // Bound even empty definitions, independently of expression work.
                global -= 1;
                let initial = global.min(UI_PRECHECK_PER_CONTEXT);
                let mut remaining = initial;
                let mut profile = conditions::UiValidationProfile {
                    initial,
                    threshold: 0,
                };
                let supported =
                    |condition| Sim::ui_condition_supported(rules, condition, index == 1);
                let result = conditions::profile_ui_conditions(
                    rules,
                    &button.visible_conditions,
                    &mut remaining,
                    &supported,
                    &mut profile,
                )
                .and_then(|()| {
                    conditions::profile_ui_conditions(
                        rules,
                        &button.enabled_conditions,
                        &mut remaining,
                        &supported,
                        &mut profile,
                    )
                });
                let cost = initial - remaining;
                global -= cost;
                if let Ok(()) | Err(false) = result {
                    *entry = CachedUiValidation::Ready {
                        supported: result.is_ok(),
                        cost,
                        threshold: profile.threshold,
                    };
                }
            }
            entries.push(cached);
        }
        Self(entries)
    }
}

#[cfg(test)]
mod tests;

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
    pub cast: Option<CastId>,
    pub phase: UiAbilityPhase,
    pub progress: Option<UiProgress>,
    pub stage: Option<u16>,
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
    pub panel: Option<UiPanelId>,
    pub sort_weight: Option<i64>,
    pub visible: bool,
    pub enabled: bool,
}

impl Sim {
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

    pub(super) fn visit_entity_bindings_slot(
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
                if queue.scope.unwrap_or(Scope::Entity) == Scope::Entity {
                    managers.push(manager);
                }
            } else if def.trigger_mode == Some(engine_schema::TriggerMode::Active) {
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
            depth: 0,
            sequence_parent: None,
        };
        let supported =
            |condition| Self::ui_condition_supported(&self.rules, condition, entity.is_some());
        let before_validation = *budget;
        let cached = self.ui_button_validation.0[button.0 as usize][usize::from(entity.is_some())];
        if let CachedUiValidation::Ready {
            supported,
            cost,
            threshold,
        } = cached
            && *budget >= threshold
        {
            *budget -= cost;
            if !supported {
                return Err(UiObservationError::Unsupported);
            }
        } else {
            for roots in [&def.visible_conditions, &def.enabled_conditions] {
                conditions::supported_list_bounded(&self.rules, roots, budget, &supported)
                    .map_err(|exhausted| {
                        if exhausted {
                            UiObservationError::BudgetExceeded
                        } else {
                            UiObservationError::Unsupported
                        }
                    })?;
            }
        }
        // Validation eagerly visits the same nodes and value operations as evaluation.
        let evaluation_cost = before_validation - *budget;
        if *budget < evaluation_cost {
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
            panel: def.panel,
            sort_weight: def.sort_weight,
            visible,
            enabled,
        })
    }

    fn ui_condition_supported(rules: &Rules, condition: Condition, has_entity: bool) -> bool {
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
                        ValueOp::Hp(a) | ValueOp::MaxHp(a) => entity(a),
                        ValueOp::Counter(a, _) => actor(a),
                        ValueOp::Distance(a, b) => entity(a) && entity(b),
                        _ => true,
                    })
                }),
            }
        };
        match condition {
            Condition::Always | Condition::OwnerHasEntityWithTag(_) => true,
            Condition::HasTag { actor: a, .. } => actor(a),
            Condition::EntityAlive(a) => entity(a),
            Condition::SameOwner(a, b) => entity(a) && entity(b),
            Condition::TriggeredTimesGte(a, _, n) => {
                n >= 0 && (entity(a) || a == ActorSelector::Global)
            }
            Condition::CompareValue { left, right, .. } => value(left) && value(right),
            Condition::Ref(_) => false,
        }
    }
}
