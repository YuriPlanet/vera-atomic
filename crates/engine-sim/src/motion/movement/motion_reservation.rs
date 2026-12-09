// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Passage uses the same movement-phase prestate for the destination and
    /// strict diagonal side cells. Teleports and links only check destination.
    pub(super) fn passage_cross_blocked(
        &self,
        mover: SlotHandle,
        from: engine_map::SurfaceNode,
        to: engine_map::SurfaceNode,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.passage_entry_blocked(mover, to, budget)? {
            return Ok(true);
        }
        if self.rules.pathfinding.corner_mode == engine_schema::CornerMode::Strict
            && from.surface == to.surface
            && (i64::from(from.cell.x) - i64::from(to.cell.x)).abs() == 1
            && (i64::from(from.cell.y) - i64::from(to.cell.y)).abs() == 1
        {
            for cell in [
                CellCoord {
                    x: from.cell.x,
                    y: to.cell.y,
                },
                CellCoord {
                    x: to.cell.x,
                    y: from.cell.y,
                },
            ] {
                if self.passage_entry_blocked(
                    mover,
                    engine_map::SurfaceNode {
                        surface: from.surface,
                        cell,
                    },
                    budget,
                )? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn passage_plan_blocked(
        &mut self,
        mover: SlotHandle,
        node: engine_map::SurfaceNode,
        from: Option<engine_map::SurfaceNode>,
    ) -> Result<bool, ()> {
        if self.rules.pathfinding.passage_rules.is_empty() {
            return Ok(false);
        }
        let before = self.movement.passage_budget;
        let mut remaining = before;
        let result = if let Some(from) = from {
            self.passage_cross_blocked(mover, from, node, &mut remaining)
        } else {
            self.passage_entry_blocked(mover, node, &mut remaining)
        };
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
                        unit.reserved().unwrap()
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
