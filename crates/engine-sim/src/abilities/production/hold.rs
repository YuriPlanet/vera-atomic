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
                (self.actor_order_lane(factory, order), Some(factory), order)
            }
            OperationId::HouseProduction { manager, order } => (
                self.production
                    .registry
                    .lookup(QueueKey::House(house, manager)),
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
        let selected = index.and_then(|handle| {
            let lane = self.lane(handle)?;
            let authorized = match (operation, expected) {
                (OperationId::EntityProduction { .. }, Some(factory)) => {
                    matches!(lane.key, QueueKey::Entity(owner, _) if owner == factory)
                }
                (OperationId::HouseProduction { manager, .. }, None) => {
                    lane.key == QueueKey::House(house, manager)
                }
                _ => false,
            };
            if !authorized {
                return None;
            }
            let (position, _) = self.lane_order(lane, id)?;
            Some((handle.slot as usize, position))
        });
        let Some((index, position)) = selected else {
            self.production.diagnostics.push(ProductionDiagnostic {
                kind: Rejection::InvalidOrder,
            });
            return;
        };
        let lane = self.production.lanes[index].take().expect("validated lane");
        if self.operation_store.record(lane.orders[position]).held == held {
            self.production.lanes[index] = Some(lane);
            return;
        }
        self.unschedule_production_lane(&lane);
        let order = lane.orders[position];
        let record = self.operation_store.record_mut(order);
        record.held = held;
        let queue = record.queue.expect("queued operation");
        self.reschedule_next(lane);
        if queue.casting() {
            self.hold_queued_cast(order, held);
        }
    }
}
