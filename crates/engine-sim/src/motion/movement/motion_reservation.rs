// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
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
