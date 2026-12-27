// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assembly of an observer-bound UI snapshot from read-only simulation views.
use super::SessionHost;
use engine_render_proto::{EntityMeter, Handle, ui as proto};
use engine_schema::{CounterId, QueueManagerId, Scope, StatusId, UiButtonId};
use engine_sim::{
    AbilityTarget, EntityId, HouseId, MAX_UI_BUTTON_CONDITION_WORK, UiAbility, UiAbilityPhase,
    UiButtonContext, UiObservationError, UiProductionPhase, UiProductionQueue, UiProgress,
    UiQueueRef,
};

const MAX_UI_ITEMS: usize = 256;
const MAX_UI_BINDING_WORK: usize = 65_536;
const MAX_UI_OPERATION_WORK: usize = 16_384;

#[derive(Clone, Debug)]
pub struct UiRequest {
    /// The application binds this to the authenticated local player.
    pub observer: HouseId,
    pub selection: Vec<EntityId>,
    pub house_counters: Vec<CounterId>,
    pub house_managers: Vec<QueueManagerId>,
    pub button_context: UiButtonContext,
    pub buttons: Vec<UiButtonId>,
    /// Finite statuses observed only on owned selected entities.
    pub statuses: Vec<StatusId>,
    pub condition_budget: usize,
    pub binding_budget: usize,
    pub operation_budget: usize,
}

fn progress(p: UiProgress) -> proto::Progress {
    proto::Progress {
        whole: p.whole,
        fraction_q32: p.fraction_q32,
        total: p.total,
    }
}
fn ability(a: UiAbility, spatial: bool) -> proto::Ability {
    proto::Ability {
        ability: a.ability.0,
        upfront_affordable: a.upfront_affordable,
        cast: a.cast.map(|c| c.0),
        phase: match a.phase {
            UiAbilityPhase::Idle => proto::AbilityPhase::Idle,
            UiAbilityPhase::Cooldown => proto::AbilityPhase::Cooldown,
            UiAbilityPhase::Charging => proto::AbilityPhase::Charging,
            UiAbilityPhase::WaitingTarget => proto::AbilityPhase::WaitingTarget,
            UiAbilityPhase::Ready => proto::AbilityPhase::Ready,
            UiAbilityPhase::Resolving => proto::AbilityPhase::Resolving,
        },
        progress: a.progress.map(progress),
        stage: a.stage,
        attempt: a.attempt,
        selected: a.selected.map(|target| match target {
            AbilityTarget::Entity(id) => proto::AbilityTarget::Entity(Handle(id.to_wire())),
            AbilityTarget::Cell(cell) => proto::AbilityTarget::Cell {
                x: cell.x,
                y: cell.y,
            },
            AbilityTarget::Surface(target) => proto::AbilityTarget::Surface {
                cell_x: target.node.cell.x,
                cell_y: target.node.cell.y,
                surface_id: target.node.surface.0,
                x: target.position.x.to_bits(),
                y: target.position.y.to_bits(),
            },
        }),
        cooldown_until: a.cooldown_until,
        waiting_for_funds: a.waiting_for_funds,
        suspended: a.suspended,
        held: spatial.then_some(a.suspended),
        zero_speed: a.zero_speed,
        busy: a.busy,
    }
}
fn queue(q: UiProductionQueue) -> proto::ProductionQueue {
    proto::ProductionQueue {
        key: match q.key {
            UiQueueRef::House { manager } => proto::QueueKey::House { manager: manager.0 },
            UiQueueRef::Entity { entity, manager } => proto::QueueKey::Entity {
                entity: Handle(entity.to_wire()),
                manager: manager.0,
            },
        },
        capacity: q.capacity,
        orders: q
            .orders
            .into_iter()
            .map(|order| proto::ProductionOrder {
                held: order.held,
                waiting_for_funds: order.waiting_for_funds,
                id: order.id.0,
                ability: order.ability.0,
                progress: order.progress.map(progress),
                assigned: order.assigned,
                phase: match order.phase {
                    UiProductionPhase::Queued => proto::ProductionPhase::Queued,
                    UiProductionPhase::Charging => proto::ProductionPhase::Charging,
                    UiProductionPhase::Paused => proto::ProductionPhase::Paused,
                    UiProductionPhase::Ready => proto::ProductionPhase::Ready,
                    UiProductionPhase::WaitingExit => proto::ProductionPhase::WaitingExit,
                },
            })
            .collect(),
    }
}
impl SessionHost {
    /// Caller supplies a trusted observer; this method rejects foreign selections.
    pub fn ui_snapshot(
        &self,
        request: &UiRequest,
    ) -> Result<proto::UiBindingPacket, UiObservationError> {
        if request.observer.0 as usize >= self.houses.len() {
            return Err(UiObservationError::InvalidHouse);
        }
        if [
            request.selection.len(),
            request.house_counters.len(),
            request.house_managers.len(),
            request.buttons.len(),
            request.statuses.len(),
        ]
        .into_iter()
        .any(|len| len > MAX_UI_ITEMS)
        {
            return Err(UiObservationError::BudgetExceeded);
        }
        let mut selection = request.selection.clone();
        selection.sort_unstable();
        selection.dedup();
        if let UiButtonContext::Entity(entity) = request.button_context
            && selection.binary_search(&entity).is_err()
        {
            return Err(UiObservationError::InvalidEntity);
        }
        let mut packet = proto::UiBindingPacket {
            frame: self.sim.frame(),
            observer: request.observer.0,
            resources: Vec::new(),
            selected: Vec::new(),
            queues: Vec::new(),
            buttons: Vec::new(),
            binding_budget_exhausted: false,
        };
        let mut binding_budget = request.binding_budget.min(MAX_UI_BINDING_WORK);
        let mut operation_budget = request.operation_budget.min(MAX_UI_OPERATION_WORK);
        let mut counters = request.house_counters.clone();
        counters.sort_unstable();
        counters.dedup();
        for id in counters {
            let def = self
                .rules
                .counters()
                .get(id.0 as usize)
                .ok_or(UiObservationError::InvalidReference)?;
            if def.scope != Scope::House {
                return Err(UiObservationError::Unsupported);
            }
            let value = self
                .sim
                .counter(engine_sim::ScopeTarget::House(request.observer), id)
                .ok_or(UiObservationError::InvalidHouse)?;
            packet.resources.push(proto::CounterValue {
                counter: id.0,
                value,
                min: def.min,
                max: def.max,
            });
        }
        let mut managers = request.house_managers.clone();
        managers.sort_unstable();
        managers.dedup();
        for manager in managers {
            packet
                .queues
                .push(queue(self.sim.observe_production_bounded(
                    request.observer,
                    UiQueueRef::House { manager },
                    &mut operation_budget,
                )?));
        }
        let mut statuses = request.statuses.clone();
        statuses.sort_unstable();
        statuses.dedup();
        if statuses
            .iter()
            .any(|id| self.rules.statuses.get(id.0 as usize).is_none())
        {
            return Err(UiObservationError::InvalidReference);
        }
        for entity in selection {
            match self.sim.owner(entity) {
                None => return Err(UiObservationError::InvalidEntity),
                Some(owner) if owner != request.observer => {
                    return Err(UiObservationError::NotOwner);
                }
                Some(_) => {}
            }
            let template = self
                .sim
                .template(entity)
                .ok_or(UiObservationError::InvalidEntity)?;
            let mut bindings = Vec::new();
            let mut binding_errors = Vec::new();
            if !packet.binding_budget_exhausted {
                match self
                    .sim
                    .visit_entity_bindings(entity, &mut binding_budget, |value| match value {
                        Ok(v) => bindings.push(EntityMeter {
                            entity: Handle(entity.to_wire()),
                            binding: v.binding.0,
                            slot: v.slot.0,
                            counter: v.counter.0,
                            value: v.value,
                            min: v.min,
                            max: v.max,
                        }),
                        Err(error) => binding_errors.push(proto::BindingError {
                            binding: error.binding.0,
                            invalid_reference: error.error == UiObservationError::InvalidReference,
                        }),
                    }) {
                    Ok(()) => {}
                    Err(UiObservationError::BudgetExceeded) => {
                        packet.binding_budget_exhausted = true
                    }
                    Err(error) => return Err(error),
                }
            }
            let operations = self.sim.observe_entity_operations(
                request.observer,
                entity,
                &mut operation_budget,
            )?;
            packet
                .queues
                .extend(operations.queues.into_iter().map(queue));
            let spatial = self.sim.position(entity).is_some();
            let abilities = operations
                .abilities
                .into_iter()
                .map(|a| ability(a, spatial))
                .collect();
            if binding_budget < statuses.len() {
                return Err(UiObservationError::BudgetExceeded);
            }
            binding_budget -= statuses.len();
            let statuses = statuses
                .iter()
                .filter(|&&status| {
                    self.sim
                        .status_visible_to(Some(request.observer), entity, status)
                })
                .filter_map(|&status| {
                    self.sim
                        .observe_status_remaining(entity, status)
                        .map(|(remaining, total)| proto::StatusRemaining {
                            status: status.0,
                            remaining,
                            total,
                        })
                })
                .collect();
            let health = self
                .sim
                .health(entity)
                .map(|(current, maximum)| engine_render_proto::Gauge { current, maximum });
            packet.selected.push(proto::SelectedEntity {
                entity: Handle(entity.to_wire()),
                template: template.0,
                health,
                bindings,
                binding_errors,
                abilities,
                statuses,
            });
        }
        let mut buttons = request.buttons.clone();
        buttons.sort_unstable();
        buttons.dedup();
        let mut budget = request.condition_budget.min(MAX_UI_BUTTON_CONDITION_WORK);
        for id in buttons {
            let def = self.rules.ui_buttons.get(id.0 as usize);
            let value = match self.sim.observe_ui_button(
                request.observer,
                request.button_context,
                id,
                &mut budget,
            ) {
                Ok(button) => proto::ButtonValue::Known {
                    visible: button.visible,
                    enabled: button.enabled,
                },
                Err(UiObservationError::BudgetExceeded) => proto::ButtonValue::BudgetExceeded,
                Err(UiObservationError::InvalidReference) => proto::ButtonValue::InvalidReference,
                Err(UiObservationError::Unsupported) => proto::ButtonValue::Unsupported,
                Err(error) => return Err(error),
            };
            packet.buttons.push(proto::Button {
                id: id.0,
                sort_weight: def.and_then(|d| d.sort_weight),
                value,
            });
        }
        packet
            .buttons
            .sort_unstable_by_key(|button| (button.sort_weight, button.id));
        Ok(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_schema::{RuleKind, UiButtonId, compile_ini};
    use engine_sim::{Command, HouseSetup, Position};

    #[test]
    fn packet_is_observer_bound_and_preserves_authored_binding_errors() {
        let ini = "[Counter:Stock]\nScope=Entity\nMin=0\nMax=30\nInitial=12\n\
            [Counter:Funds]\nScope=House\nMin=0\nMax=100\nInitial=20\n\
            [Entity:Factory]\nCounters=Stock\nAbilities=Build\nUiBindings=A,B,C\nStatuses=Timed\n\
            [Status:Timed]\nDuration=5\n\
            [Entity:Child]\n[QueueManager:Q]\nScope=House\nCapacity=2\nExitOffsets=Offset(1,0)\n\
            [Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=100\nProduceEntity=Child\n\
            [UiSlot:Bar]\n[UiBinding:A]\nSource=EntityCounter(Stock)\nVisualSlot=Bar\n\
            [UiBinding:B]\nVisualSlot=Bar\n[UiBinding:C]\nSource=EntityCounter(Stock)\nVisualSlot=Bar\n\
            [UiButton:BuildButton]\nVisibleCondition=Cond_OwnerHasEntityWithTag(Factory)\n";
        let compiled = compile_ini("ui-packet.ini", ini).unwrap();
        let template = compiled.symbols.template("Factory").unwrap();
        let funds = compiled.symbols.counter("Funds").unwrap();
        let status = StatusId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::Status && s.name == "Timed")
                .unwrap()
                .id,
        );
        let build = compiled.symbols.ability("Build").unwrap();
        let manager = compiled.rules.abilities[build.0 as usize]
            .queue_manager
            .unwrap();
        let button = UiButtonId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::UiButton && s.name == "BuildButton")
                .unwrap()
                .id,
        );
        let cells = (0..8)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect();
        let map = StaticMap::from_cells(cells).unwrap();
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ];
        let spawn = |house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        };
        let setup = vec![spawn(0, 0), spawn(1, 4)];
        let mut session = SessionHost::new(map, compiled, houses, setup).unwrap();
        let ids: Vec<_> = session.sim().entities().collect();
        session
            .step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: ids[0].into(),
                ability: build,
            }])
            .unwrap();
        let request = UiRequest {
            observer: HouseId(0),
            selection: vec![ids[0], ids[0]],
            house_counters: vec![funds],
            house_managers: vec![manager],
            button_context: UiButtonContext::House,
            buttons: vec![button],
            statuses: vec![status],
            condition_budget: 100,
            binding_budget: 4,
            operation_budget: 100,
        };
        let hash = session.sim.state_hash();
        let packet = session.ui_snapshot(&request).unwrap();
        assert_eq!(packet.selected.len(), 1);
        assert_eq!(packet.resources[0].value, 20);
        assert_eq!(packet.selected[0].bindings.len(), 2);
        assert_eq!(packet.selected[0].binding_errors.len(), 1);
        assert_eq!(packet.selected[0].statuses.len(), 1);
        assert_eq!(packet.selected[0].statuses[0].total, 5);
        assert!(packet.selected[0].statuses[0].remaining > 0);
        assert_eq!(packet.queues[0].orders.len(), 1);
        assert_eq!(
            packet.buttons[0].value,
            proto::ButtonValue::Known {
                visible: true,
                enabled: true
            }
        );
        let mut foreign = request.clone();
        foreign.observer = HouseId(1);
        assert_eq!(
            session.ui_snapshot(&foreign),
            Err(UiObservationError::NotOwner)
        );
        foreign.selection = vec![ids[1]];
        let other = session.ui_snapshot(&foreign).unwrap();
        assert!(other.queues[0].orders.is_empty());
        let mut limited = request.clone();
        limited.statuses.clear();
        limited.binding_budget = 1;
        let packet = session.ui_snapshot(&limited).unwrap();
        assert!(packet.binding_budget_exhausted);
        assert_eq!(packet.selected[0].bindings.len(), 1);
        let mut limited = request.clone();
        limited.operation_budget = 0;
        assert_eq!(
            session.ui_snapshot(&limited),
            Err(UiObservationError::BudgetExceeded)
        );
        assert_eq!(session.sim.state_hash(), hash);
    }
}
