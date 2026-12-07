// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn passage_plan_blocked(
        &mut self,
        mover: SlotHandle,
        node: engine_map::SurfaceNode,
    ) -> Result<bool, ()> {
        if self.rules.pathfinding.passage_rules.is_empty() {
            return Ok(false);
        }
        let before = self.movement.passage_budget;
        let mut remaining = before;
        let result = self.passage_entry_blocked(mover, node, &mut remaining);
        self.movement.passage_budget = remaining;
        self.movement.work.passage_checks += before - remaining;
        result
    }

    pub(super) fn release_invalid_ground_reservation(
        &mut self,
        entity: SlotHandle,
        placement: CellLease,
        shared: bool,
    ) {
        let i = entity.slot as usize;
        let unit = self.movement.units.get(entity.slot).expect("active unit");
        if let Some(reserved) = unit.reserved_cell() {
            let from = self.movement.anchors[i]
                .as_ref()
                .unwrap()
                .cell()
                .expect("active anchor");
            let actual = self.entities.positions[i].cell_floor();
            if actual == from || actual == reserved {
                let released = if actual == from { reserved } else { from };
                if shared {
                    let lease = if actual == from {
                        unit.reserved.unwrap()
                    } else {
                        placement
                    };
                    self.movement.reservations.release_lease(
                        &self.movement.occupancy,
                        lease,
                        entity,
                    );
                } else {
                    self.movement.reservations.set_node(
                        &self.movement.occupancy,
                        engine_map::SurfaceNode {
                            surface: placement.surface,
                            cell: released,
                        },
                        false,
                    );
                }
                self.movement.deltas.push(MotionDelta {
                    entity,
                    action: MotionAction::ReleaseInvalidReservation { from, actual },
                });
            }
        }
    }
}
