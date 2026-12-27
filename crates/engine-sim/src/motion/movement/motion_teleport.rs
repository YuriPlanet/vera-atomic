// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) struct TeleportMotion {
    pub entity: SlotHandle,
    pub locomotor_id: engine_schema::LocomotorId,
    pub to: CellCoord,
    pub placement: CellLease,
    pub access: GroundAccess,
    pub nonexclusive: bool,
    pub shared: bool,
}

impl Sim {
    pub(super) fn plan_teleport_motion(&mut self, input: TeleportMotion) {
        let TeleportMotion {
            entity,
            locomotor_id,
            to,
            placement,
            access,
            nonexclusive,
            shared,
        } = input;
        let i = entity.slot as usize;
        let locomotor = &self.rules.locomotors[locomotor_id.0 as usize];
        // A zero effective movement factor suspends the order;
        // positive factors do not scale a discrete teleport.
        if self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed) <= 0 {
            return;
        }
        let from = self.movement.anchors[i]
            .as_ref()
            .and_then(|anchor| anchor.cell())
            .expect("active ground anchor");
        // A terminal Enter cast retains its last free lease. The movement
        // consumes one update even for a teleporter. Cancellation before the
        // cast commits returns to that lease without displacing the host.
        if from == to && self.entry_in_progress(entity) {
            let entry = self.cast_entry_cell(entity);
            let home = slot_center(placement, access.slots).expect("valid ground lease");
            if entry.is_some() || self.entities.positions[i].cell_floor() != from {
                self.movement.deltas.push(MotionDelta {
                    entity,
                    action: MotionAction::AnchoredTravel {
                        position: entry.map_or(home, straight::center),
                        facing: self.movement.anchors[i].as_ref().unwrap().facing,
                        arrived: true,
                    },
                });
                return;
            }
        }
        let map = self.map.as_ref().expect("moving entity has map");
        let to_node = engine_map::SurfaceNode {
            surface: placement.surface,
            cell: to,
        };
        let valid = self.can_relocate_topology(entity)
            && self.spatial_pose_slot(entity).is_some_and(|pose| {
                pose.layer == Layer::Ground
                    && pose.surface_id == placement.surface.0
                    && pose.position.cell_floor() == from
            })
            && (nonexclusive
                || self
                    .movement
                    .occupancy
                    .lease_for_node(placement.node(), entity)
                    == Some(placement))
            && self.surface_enabled(to_node)
            && (!map.has_outside_playable_cells() || self.path_cell_playable(entity, to_node))
            && (locomotor.nav_clearance <= 1 || map.clearance(to_node) >= locomotor.nav_clearance)
            && map
                .surface_cell(to_node)
                .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain));
        let lease = if from == to {
            Some(placement)
        } else if shared {
            self.movement.reservations.select_lease_node(
                &self.movement.occupancy,
                to_node,
                access,
                entity,
                Some(placement.slot),
            )
        } else if !self
            .movement
            .reservations
            .occupied_node(&self.movement.occupancy, to_node)
        {
            Some(CellLease {
                surface: placement.surface,
                cell: to,
                slot: SubSlot::Whole,
            })
        } else {
            None
        };
        let action = if let (true, Some(lease)) = (valid, lease) {
            if from != to {
                if shared {
                    self.movement.reservations.reserve_lease(
                        &self.movement.occupancy,
                        lease,
                        access,
                        entity,
                    );
                    self.movement.reservations.release_lease(
                        &self.movement.occupancy,
                        placement,
                        entity,
                    );
                } else {
                    self.movement.reservations.set_node(
                        &self.movement.occupancy,
                        placement.node(),
                        false,
                    );
                    self.movement
                        .reservations
                        .set_node(&self.movement.occupancy, to_node, true);
                }
            }
            MotionAction::Teleport { lease }
        } else {
            MotionAction::Blocked(None)
        };
        self.movement.deltas.push(MotionDelta { entity, action });
    }
}
