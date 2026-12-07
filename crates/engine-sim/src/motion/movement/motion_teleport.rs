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
        let map = self.map.as_ref().expect("moving entity has map");
        let valid = self.can_relocate_topology(entity)
            && self.spatial_pose_slot(entity).is_some_and(|pose| {
                pose.layer == Layer::Ground
                    && pose.surface_id == 0
                    && pose.position.cell_floor() == from
            })
            && (nonexclusive || self.movement.occupancy.lease_for(from, entity) == Some(placement))
            && map
                .cell(to)
                .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain));
        let lease = if from == to {
            Some(placement)
        } else if shared {
            self.movement.reservations.select_lease(
                &self.movement.occupancy,
                to,
                access,
                entity,
                Some(placement.slot),
            )
        } else if !self
            .movement
            .reservations
            .occupied(&self.movement.occupancy, to)
        {
            Some(CellLease {
                surface: engine_map::SurfaceId(0),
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
                    self.movement
                        .reservations
                        .set(&self.movement.occupancy, from, false);
                    self.movement
                        .reservations
                        .set(&self.movement.occupancy, to, true);
                }
            }
            MotionAction::Teleport { lease }
        } else {
            MotionAction::Blocked(None)
        };
        self.movement.deltas.push(MotionDelta { entity, action });
    }
}
