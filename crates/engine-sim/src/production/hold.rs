// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Change one production operation without changing its paid cost or queue position.
    pub(crate) fn set_production_hold(
        &mut self,
        house: HouseId,
        operation: OperationId,
        held: bool,
    ) {
        use ProductionDiagnosticKind as Rejection;
        if house.0 as usize >= self.houses.len() {
            self.production.diagnostics.push(ProductionDiagnostic {
                kind: Rejection::InvalidHouse,
            });
            return;
        }
        let (index, expected, id) = match operation {
            OperationId::EntityProduction { entity, order } => {
                let Some(factory) = self.registry.get(entity) else {
                    self.production.diagnostics.push(ProductionDiagnostic {
                        kind: Rejection::InvalidFactory,
                    });
                    return;
                };
                if self.owner_slot(factory) != Some(house) {
                    self.production.diagnostics.push(ProductionDiagnostic {
                        kind: Rejection::NotOwner,
                    });
                    return;
                }
                (Some(factory.slot as usize), Some(factory), order)
            }
            OperationId::HouseProduction { manager, order } => (
                self.production.house_factories.lane(house, manager),
                None,
                order,
            ),
            _ => {
                self.production.diagnostics.push(ProductionDiagnostic {
                    kind: Rejection::InvalidOrder,
                });
                return;
            }
        };
        let valid = index
            .and_then(|i| self.production.lanes.get(i))
            .and_then(Option::as_ref)
            .is_some_and(|lane| {
                (match (operation, expected) {
                    (OperationId::EntityProduction { .. }, Some(factory)) => {
                        matches!(lane.key, QueueKey::Entity(owner, _) if owner == factory)
                    }
                    (OperationId::HouseProduction { manager, .. }, None) => {
                        lane.key == QueueKey::House(house, manager)
                    }
                    _ => false,
                }) && lane.orders.iter().any(|order| order.id == id)
            });
        if !valid {
            self.production.diagnostics.push(ProductionDiagnostic {
                kind: Rejection::InvalidOrder,
            });
            return;
        }
        let index = index.expect("validated lane");
        let mut lane = self.production.lanes[index].take().expect("validated lane");
        let position = lane
            .orders
            .iter()
            .position(|order| order.id == id)
            .expect("validated order");
        if self
            .operation_store
            .record(lane.orders[position].operation)
            .held
            == held
        {
            self.production.lanes[index] = Some(lane);
            return;
        }
        self.production.unschedule(Ready {
            due: lane.due,
            factory: lane.factory,
            index,
        });
        let manager = self.rules.abilities[self
            .operation_store
            .record(lane.orders[position].operation)
            .ability
            .0 as usize]
            .queue_manager
            .expect("validated queue");
        let def = &self.rules.queue_managers[manager.0 as usize];
        let concurrency = match def.mode {
            Some(QueueMode::MultiThreadParallel) => usize::from(def.concurrency.unwrap_or(1)),
            _ => 1,
        };
        let factory = match lane.key {
            QueueKey::Entity(..) if position < concurrency && self.is_spatial(lane.factory) => {
                Some(lane.factory)
            }
            QueueKey::Entity(..) => None,
            QueueKey::House(..) => self
                .house_assignments(&lane, concurrency)
                .into_iter()
                .find(|(i, _)| *i == position)
                .map(|(_, factory)| factory),
        };
        let rate = factory.map_or(0, |factory| {
            self.combined_modifier(factory, engine_schema::ModifierKind::BuildSpeed)
        });
        let order = &mut lane.orders[position];
        let record = self.operation_store.record_mut(order.operation);
        record.held = held;
        if let Some(clock) = &mut record.clock {
            clock.change_rate(
                self.frame,
                if held || record.waiting_for_funds {
                    0
                } else {
                    rate
                },
            );
        }
        let casting = order.casting;
        let caster = order.factory;
        self.reschedule_next(lane);
        if casting {
            self.hold_queued_cast(caster, index, id, held);
        }
    }
}
