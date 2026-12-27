// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve one authenticated selection before any admission. Selection order
//! and duplicates must never arbitrate a contested balance.
use super::*;
use crate::{OperationId, UiObservationError};
use AbilityDiagnosticKind as Denied;
use engine_schema::Dispatch;

/// Read-only counts for a single, authorized input. No funds or slots are reserved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchSummary {
    pub ready: usize,
    /// Restricted to the current shared balance and slots. Deferred prices
    /// have no reliable estimate.
    pub estimated: Option<usize>,
}

struct DispatchPlan {
    receivers: Vec<EntityId>,
    selection: Option<Selection>,
    summary: DispatchSummary,
}

impl Sim {
    pub fn observe_dispatch(
        &self,
        house: HouseId,
        entities: &[EntityId],
        ability: AbilityId,
        target: Option<AbilityTarget>,
        remaining: &mut usize,
    ) -> Result<DispatchSummary, UiObservationError> {
        use UiObservationError as Error;
        if house.0 as usize >= self.houses.len() {
            return Err(Error::InvalidHouse);
        }
        let capacity = (*remaining).min(crate::operations::ADMISSION_WORK_PER_HOUSE);
        let mut work = capacity;
        let result = self.rank_dispatch::<true>(house, entities, ability, target, &mut work);
        *remaining -= capacity - work;
        result
            .map(|plan| plan.summary)
            .map_err(|reason| match reason {
                Denied::NotOwner => Error::NotOwner,
                Denied::CaptureBudget | Denied::AdmissionWorkLimit => Error::BudgetExceeded,
                Denied::InvalidTarget | Denied::InvalidCaster => Error::InvalidReference,
                _ => Error::Unsupported,
            })
    }

    fn dispatch_admission(
        &self,
        house: HouseId,
        actor: SlotHandle,
        ability: AbilityId,
        work: &mut usize,
    ) -> Result<(), Denied> {
        if self.rules.abilities[ability.0 as usize]
            .queue_manager
            .is_some()
        {
            use crate::ProductionDiagnosticKind as Queue;
            // Check eligibility even with an empty wallet, so the independent
            // ready count cannot include a factory missing its prerequisites.
            self.manual_production_check(
                house,
                actor,
                ability,
                work,
                crate::operations::AdmissionOrder::ConditionFirst,
            )
            .map_err(|reason| match reason {
                Queue::AdmissionWorkLimit => Denied::AdmissionWorkLimit,
                Queue::InsufficientFunds => Denied::InsufficientFunds,
                _ => Denied::Disabled,
            })
        } else {
            self.direct_ability_check(house, actor.into(), ability, work)
                .map(|_| ())
        }
    }
    pub(super) fn input_selection(
        &self,
        house: HouseId,
        step: &engine_schema::CastStepDef,
        target: AbilityTarget,
        work: &mut usize,
    ) -> Result<Selection, Denied> {
        let (entity, cell) = match (step.input, target) {
            (Some(CastInput::Entity), AbilityTarget::Entity(id)) => {
                let entity = self.registry.get(id).ok_or(Denied::InvalidTarget)?;
                if !self
                    .visible_to_slot(house, entity, work)
                    .map_err(|_| Denied::CaptureBudget)?
                {
                    return Err(Denied::InvalidTarget);
                }
                (
                    Some(entity),
                    self.position_slot(entity)
                        .ok_or(Denied::InvalidTarget)?
                        .cell_floor(),
                )
            }
            (Some(CastInput::Cell), AbilityTarget::Cell(cell)) => (None, cell),
            (Some(CastInput::Cell), AbilityTarget::Surface(target))
                if self.authorized_surface(house, target).is_some() =>
            {
                (None, target.node.cell)
            }
            _ => return Err(Denied::InvalidTarget),
        };
        if self.map.as_ref().and_then(|map| map.cell(cell)).is_none() {
            return Err(Denied::InvalidTarget);
        }
        if !self.known_terrain_accepts(house, step.admission, cell, work)? {
            return Err(Denied::InvalidTarget);
        }
        Ok(Selection {
            public: target,
            entity,
            cell,
            prepared: false,
        })
    }

    fn rank_dispatch<const PREVIEW: bool>(
        &self,
        house: HouseId,
        entities: &[EntityId],
        ability: AbilityId,
        target: Option<AbilityTarget>,
        work: &mut usize,
    ) -> Result<DispatchPlan, Denied> {
        let def = self
            .rules
            .abilities
            .get(ability.0 as usize)
            .ok_or(Denied::Unsupported)?;
        let policy = def.activation.dispatch.ok_or(Denied::Unsupported)?;
        if entities.is_empty() || entities.len() > crate::MAX_ENTITIES {
            return Err(Denied::InvalidCaster);
        }
        if *work < entities.len() {
            *work = 0;
            return Err(Denied::AdmissionWorkLimit);
        }
        *work -= entities.len();
        let step = def
            .cast_steps
            .first()
            .map(|id| &self.rules.cast_steps[id.0 as usize]);
        let selection = match (step.and_then(|s| s.input), target) {
            (None, None) => None,
            (Some(_), None) if PREVIEW => None,
            (_, Some(t)) => {
                Some(self.input_selection(house, step.ok_or(Denied::InvalidTarget)?, t, work)?)
            }
            _ => return Err(Denied::InvalidTarget),
        };
        let mut receivers = entities.to_vec();
        receivers.sort_unstable();
        receivers.dedup();
        let linked = engine_schema::LinkOrders::DISPATCH;
        if self.event_rules.forwarded_orders.permits(linked) {
            if receivers
                .iter()
                .filter_map(|id| self.registry.get(*id))
                .any(|e| self.owner_slot(e) != Some(house))
            {
                return Err(Denied::NotOwner);
            }
            let sources = receivers
                .iter()
                .filter_map(|id| self.registry.get(*id))
                .filter(|&actor| self.has_cast_authority(actor.into(), ability));
            let extra = self
                .order_children(house, linked, sources, work)
                .map_err(|_| Denied::AdmissionWorkLimit)?;
            if !extra.is_empty() {
                receivers.extend(extra);
                receivers.sort_unstable();
                receivers.dedup();
            }
        }
        let mut eligible = Vec::new();
        let mut best = None;
        let mut ready = 0;
        let mut limit = self.product_order_capacity(house, ability);
        if def.queue_manager.is_some() {
            limit = limit.min(self.production_global_slots());
        }
        let upfront = OperationRecord::upfront_cost(def.payment.first()).is_some();
        let mut shared_checked = false;
        for id in receivers {
            let Some(actor) = self.registry.get(id) else {
                continue;
            };
            if self.owner_slot(actor) != Some(house) {
                return Err(Denied::NotOwner);
            }
            let admitted = match self.dispatch_admission(house, actor, ability, work) {
                Ok(()) => true,
                Err(Denied::AdmissionWorkLimit) => return Err(Denied::AdmissionWorkLimit),
                Err(Denied::InsufficientFunds) if PREVIEW => false,
                _ => continue,
            };
            if PREVIEW && upfront && (!shared_checked || !admitted) {
                let mut own_funded = true;
                for (payer, line) in self.bill(ability, house, PayerAccount::Entity(actor)) {
                    match payer {
                        PayerAccount::House(_) if !shared_checked => {
                            limit = limit.min(self.operation_affordable_count(payer, line));
                        }
                        PayerAccount::Entity(_) if !admitted => {
                            own_funded &= self.operation_payment_allowed(Some(payer), line);
                        }
                        _ => {}
                    }
                }
                shared_checked = true;
                if !own_funded {
                    continue;
                }
            }
            if let Some(input) = selection {
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::Entity(actor),
                    source: Some(actor),
                    caster_house: Some(house),
                    target: input.entity,
                    target_cell: Some(input.cell),
                    target_surface: match input.public {
                        AbilityTarget::Surface(p) => Some(p),
                        _ => None,
                    },
                    depth: 0,
                    sequence_parent: None,
                };
                if !self
                    .acquisition_conditions(actor.into(), ability, event, work)
                    .map_err(|_| Denied::AdmissionWorkLimit)?
                {
                    continue;
                }
                if let Some(entity) = input.entity {
                    let Some(step) = step else {
                        return Err(Denied::InvalidTarget);
                    };
                    if !self
                        .selection_matches_filters(
                            actor.into(),
                            entity,
                            event,
                            [def.target_filter, step.target_filter],
                            step.require_visible_status,
                            work,
                        )
                        .map_err(|_| Denied::AdmissionWorkLimit)?
                    {
                        continue;
                    }
                }
            }
            ready += 1;
            if !admitted {
                continue;
            }
            if PREVIEW
                && ready == 1
                && let Some((crate::production::QueueKey::House(..), used, capacity)) =
                    self.production_slots(actor, ability)
            {
                limit = limit.min(capacity.saturating_sub(used));
            }
            let rank = match policy {
                Dispatch::All => 0,
                Dispatch::LeastBusy => self.production_slots(actor, ability).map_or_else(
                    || self.operation_store.casts.caster_load(actor),
                    |(_, used, _)| used,
                ) as u128,
                Dispatch::Nearest if PREVIEW && selection.is_none() => 0,
                Dispatch::Nearest => {
                    let selection = selection.ok_or(Denied::InvalidTarget)?;
                    let aim = match selection.public {
                        AbilityTarget::Entity(other) => {
                            self.position(other).ok_or(Denied::InvalidTarget)?
                        }
                        AbilityTarget::Cell(cell) => Position::at_cell_center(cell),
                        AbilityTarget::Surface(p) => p.position,
                    };
                    let Some(point) = self.position_slot(actor) else {
                        continue;
                    };
                    let dx = point.x.to_bits().abs_diff(aim.x.to_bits()) as u128;
                    let dy = point.y.to_bits().abs_diff(aim.y.to_bits()) as u128;
                    (dx * dx).saturating_add(dy * dy)
                }
            };
            if policy == Dispatch::All {
                eligible.push(id);
            } else if best.is_none_or(|current| (rank, id) < current) {
                best = Some((rank, id));
            }
        }
        if let Some((_, id)) = best {
            eligible.push(id);
        }
        let estimated = (upfront || def.costs().is_empty()).then_some(limit.min(eligible.len()));
        Ok(DispatchPlan {
            receivers: eligible,
            selection,
            summary: DispatchSummary { ready, estimated },
        })
    }

    pub(crate) fn dispatch_ability<const TRACE: bool>(
        &mut self,
        house: HouseId,
        entities: &[EntityId],
        ability: AbilityId,
        target: Option<AbilityTarget>,
        command: usize,
        mut admitted: impl FnMut(OperationId),
    ) {
        if house.0 as usize >= self.houses.len() {
            self.reject_ability(Denied::InvalidHouse);
            return;
        }
        let mut work = self.operation_store.admission_work[house.0 as usize];
        let result = self.rank_dispatch::<false>(house, entities, ability, target, &mut work);
        self.operation_store.admission_work[house.0 as usize] = work;
        let DispatchPlan {
            receivers,
            selection,
            ..
        } = match result {
            Ok(result) => result,
            Err(reason) => {
                self.reject_ability(reason);
                return;
            }
        };

        for id in receivers {
            let Some(receipt) =
                self.issue_ability::<TRACE, true>(house, id.into(), ability, command)
            else {
                continue;
            };
            if let Some(selection) = selection
                && let OperationId::Cast { cast, caster } = receipt
            {
                let actor = self.resolve_caster(caster).expect("admitted owner");
                let op = self
                    .operation_store
                    .casts
                    .find(actor, cast)
                    .expect("admitted cast");
                self.operation_store.casts.get_mut(op).unwrap().selection = Some(selection);
            }
            admitted(receipt);
        }
    }
}

impl Sim {
    /// Shares the authoritative terrain gate. Does not read unit occupancy or
    /// reveal whether an unexplored bridge is currently intact.
    pub fn known_target_possible(
        &self,
        house: HouseId,
        ability: AbilityId,
        stage: u16,
        cell: CellCoord,
    ) -> bool {
        let Some(step) = self
            .rules
            .abilities
            .get(ability.0 as usize)
            .and_then(|def| def.cast_steps.get(stage as usize))
            .map(|id| &self.rules.cast_steps[id.0 as usize])
        else {
            return false;
        };
        let mut work = crate::MAX_UI_BUTTON_CONDITION_WORK;
        self.known_terrain_accepts(house, step.admission, cell, &mut work)
            .unwrap_or(true)
    }
    fn known_terrain_accepts(
        &self,
        house: HouseId,
        admission: engine_schema::StepAdmission,
        center: CellCoord,
        work: &mut usize,
    ) -> Result<bool, Denied> {
        let engine_schema::StepAdmission::KnownTerrain(mask, radius) = admission else {
            return Ok(true);
        };
        let map = self.map.as_ref().ok_or(Denied::InvalidTarget)?;
        if map.is_playable(center) != Some(true) {
            return Ok(false);
        }
        let r = i32::from(radius);
        let allowed = |t: engine_map::TerrainCell| !t.blocked && mask.contains_code(t.land_type);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                *work = work.checked_sub(1).ok_or(Denied::CaptureBudget)?;
                let Some((x, y)) = center.x.checked_add(dx).zip(center.y.checked_add(dy)) else {
                    continue;
                };
                let cell = CellCoord { x, y };
                if map.is_playable(cell) != Some(true) {
                    continue;
                }
                let fog = self.fog_at(house, cell);
                if fog == Some(crate::FogCell::Unexplored) || map.cell(cell).is_some_and(allowed) {
                    return Ok(true);
                }
                for surface in map.additional_surface_cells_at(cell) {
                    *work = work.checked_sub(1).ok_or(Denied::CaptureBudget)?;
                    if allowed(surface.terrain)
                        && (fog == Some(crate::FogCell::Fog) || self.surface_enabled(surface.node))
                    {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
}
