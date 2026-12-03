// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn cancel_operation<const TRACE: bool>(
        &mut self,
        house: HouseId,
        operation: OperationId,
    ) {
        match operation {
            OperationId::EntityProduction { entity, order } => {
                self.request_cancel_production(house, entity, order)
            }
            OperationId::HouseProduction { manager, order } => {
                self.request_cancel_house_production(house, manager, order)
            }
            OperationId::EntityCast { entity, cast } => {
                if TRACE {
                    self.trace_entity(
                        Some(entity),
                        RuleTraceEvent::Cancel {
                            house,
                            caster: entity,
                            cast,
                        },
                    );
                }
                self.cancel_active_ability(house, entity, cast);
            }
        }
    }

    pub(super) fn suspend_entity_operations(&mut self, entity: SlotHandle) {
        self.unmount_house_factory(entity);
        self.pause_factory_production(entity);
        self.suspend_ability(entity);
        self.cancel_gather(&[entity]);
    }

    pub(super) fn resume_entity_operations(&mut self, entity: SlotHandle) {
        if let (Some(template), Some(house)) = (self.template_slot(entity), self.owner_slot(entity))
        {
            self.mount_house_factory(entity, template, house);
            self.mount_route_cycle(entity, template);
        }
        self.resume_factory_production(entity);
        self.resume_ability(entity);
    }

    pub(super) fn retire_entity_operations(&mut self, entity: SlotHandle, refund: bool) {
        self.cancel_gather(&[entity]);
        self.unmount_house_factory(entity);
        self.remove_factory_production(entity, refund);
        if !refund {
            self.mark_ability_refunds_for_destroy(entity);
        }
        self.remove_ability_entity(entity);
    }

    pub(super) fn drain_operation_counters<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let mut batch = std::mem::take(&mut self.operation_counter_events);
        while !batch.is_empty() && !*fused {
            for event in batch.drain(..) {
                if *fused {
                    break;
                }
                self.drain::<TRACE>(event, &[], derived, fused);
                self.settle_effects::<TRACE>(derived, fused);
            }
            std::mem::swap(&mut batch, &mut self.operation_counter_events);
        }
        self.operation_counter_events.clear();
        if batch.capacity() > self.operation_counter_events.capacity() {
            batch.clear();
            self.operation_counter_events = batch;
        }
    }

    pub(super) fn operation_speed_changed(&mut self, entity: SlotHandle) {
        self.ability_speed_changed(entity);
        self.production_speed_changed(entity);
    }
}
