// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// A plan retains captured generations and treats the group's anchors and
    /// reservations as vacated, but blocks every unrelated occupant.
    pub(crate) fn plan_relocation(
        &self,
        captured: &[(SlotHandle, i32, i32)],
        center: CellCoord,
    ) -> Option<Vec<(SlotHandle, CellCoord)>> {
        let map = self.map.as_ref()?;
        let mut members: Vec<_> = captured.iter().map(|&(entity, _, _)| entity).collect();
        members.sort_unstable();
        members.dedup();
        if members.len() != captured.len() {
            return None;
        }
        let mut cells = Vec::with_capacity(captured.len());
        let mut plan = Vec::with_capacity(captured.len());
        for &(entity, dx, dy) in captured {
            if !self.can_relocate_topology(entity) {
                return None;
            }
            let pose = self.spatial_pose_slot(entity)?;
            if pose.layer != Layer::Ground || pose.surface_id != 0 {
                return None;
            }
            let locomotor = match self.effective_ground_locomotor(entity) {
                Ok(Some(id)) => Some(self.rules.locomotors.get(id.0 as usize)?),
                Ok(None) => None,
                Err(()) => return None,
            };
            let cell = CellCoord {
                x: center.x.checked_add(dx)?,
                y: center.y.checked_add(dy)?,
            };
            if map
                .cell(cell)
                .is_none_or(|terrain| !super::terrain_allows(locomotor, terrain))
                || self
                    .movement
                    .occupancy
                    .owner(cell)
                    .is_some_and(|owner| members.binary_search(&owner).is_err())
            {
                return None;
            }
            cells.push(cell);
            plan.push((entity, cell));
        }
        cells.sort_unstable();
        if cells.windows(2).any(|pair| pair[0] == pair[1]) {
            return None;
        }
        Some(plan)
    }

    /// The validated batch releases all old anchors and reservations before
    /// claiming any destination, allowing swaps without transient conflicts.
    pub(crate) fn commit_relocation(&mut self, plan: &[(SlotHandle, CellCoord)]) {
        let facings: Vec<_> = plan
            .iter()
            .map(|&(entity, _)| self.movement.facing(entity))
            .collect();
        for &(entity, _) in plan {
            self.movement.despawn(entity);
        }
        for (&(entity, cell), facing) in plan.iter().zip(facings) {
            let position = Position {
                x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
            };
            let mut pose = self
                .spatial_pose_slot(entity)
                .expect("validated relocation member");
            pose.position = position;
            pose.z = self
                .terrain_z(position)
                .expect("validated relocation terrain");
            self.commit_spatial_pose(entity, pose);
            self.movement.spawn(entity, position);
            self.movement.anchors[entity.slot as usize]
                .as_mut()
                .unwrap()
                .facing = facing;
            self.presentation_teleport(entity);
        }
    }
}

#[cfg(test)]
mod tests;
