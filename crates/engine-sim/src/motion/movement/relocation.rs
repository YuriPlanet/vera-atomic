// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

type RelocationEntry = (SlotHandle, engine_map::SurfaceNode, Option<CellLease>);
type Landing = (SlotHandle, engine_map::SurfaceNode);

/// Outcome of an automatic route-cycle return teleport. A zero or negative
/// MoveSpeed waits in place without dropping the depot lease or target cell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReturnTransfer {
    Done,
    Waiting,
    Failed,
}

impl Sim {
    pub(crate) fn return_transfer(
        &mut self,
        entity: SlotHandle,
        cell: CellCoord,
        controller: engine_schema::LocomotorId,
    ) -> ReturnTransfer {
        if self.recovering(entity)
            || self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed) <= 0
        {
            return ReturnTransfer::Waiting;
        }
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return ReturnTransfer::Failed;
        };
        let surface = engine_map::SurfaceId(pose.surface_id);
        let node = engine_map::SurfaceNode { surface, cell };
        let Some(terrain) = self.map.as_ref().and_then(|map| map.surface_cell(node)) else {
            return ReturnTransfer::Failed;
        };
        if !terrain_allows(self.rules.locomotors.get(controller.0 as usize), terrain) {
            return ReturnTransfer::Failed;
        }
        let Some(plan) = self.plan_relocation(&[(entity, 0, 0)], node, &[]) else {
            return ReturnTransfer::Failed;
        };
        let origin = self.stored_spatial_pose(entity.slot as usize);
        self.commit_relocation(&plan);
        self.start_recovery(entity, controller, origin);
        self.note_cell_contact(entity, cell);
        ReturnTransfer::Done
    }
    /// A teleport uses the same validated occupancy transaction as group relocation,
    /// while preserving the already admitted movement order and its counters.
    pub(super) fn commit_teleport_order(&mut self, entity: SlotHandle, lease: CellLease) -> bool {
        let Some(controller) = self.effective_ground_locomotor(entity).ok().flatten() else {
            return false;
        };
        let cell = lease.cell;
        let old = self.position_slot(entity).map(Position::cell_floor);
        let Some(mut plan) = self.plan_relocation(
            &[(entity, 0, 0)],
            engine_map::SurfaceNode {
                cell,
                surface: lease.surface,
            },
            &[],
        ) else {
            return false;
        };
        if !self.nonexclusive_entity(entity) {
            let mut claims = crate::topology::lease::LeaseTransaction::new(self, &[entity]);
            if !claims.claim_exact(lease, self.ground_access(entity)) {
                return false;
            }
            plan[0].2 = Some(lease);
        }
        let Some(mut unit) = self.movement.units.get(entity.slot).cloned() else {
            return false;
        };
        let combat = self.movement.combat.contains(entity.slot as usize);
        let origin = self.stored_spatial_pose(entity.slot as usize);
        self.commit_relocation(&plan);
        self.start_recovery(entity, controller, origin);
        if old != Some(cell) {
            self.note_cell_contact(entity, cell);
        }
        // Unlike a declared surface link, teleportation has no entry edge at
        // the destination; retaining the pre-teleport heading is incorrect.
        if old != Some(cell) && self.map.as_ref().is_some_and(|map| map.has_topology()) {
            unit.entry_heading = None;
        }
        unit.path.clear();
        unit.clear_relocated_route();
        unit.projected_goal = None;
        unit.request = None;
        self.movement.forget_contact(entity);
        self.movement.units.insert(entity.slot, unit);
        self.movement.active.set(entity.slot as usize, true);
        self.movement.combat.set(entity.slot as usize, combat);
        self.commit_motion(MotionDelta {
            entity,
            action: MotionAction::Ready,
        });
        true
    }

    /// A plan retains captured generations and treats the group's anchors and
    /// reservations as vacated, but blocks every unrelated occupant.
    pub(crate) fn plan_relocation(
        &self,
        captured: &[(SlotHandle, i32, i32)],
        center: engine_map::SurfaceNode,
        birth: &[(CellLease, GroundAccess)],
    ) -> Option<Vec<RelocationEntry>> {
        self.relocation_pass(captured, center, birth, false, None)
    }

    /// Reject failed claims, then re-plan without vacating their source cells.
    /// Each retry removes at least one candidate. Counts against the same work
    /// budget as the originating area effect, including overlapping translations.
    pub(crate) fn plan_available_relocation(
        &self,
        captured: &[(SlotHandle, i32, i32)],
        center: engine_map::SurfaceNode,
        birth: &[(CellLease, GroundAccess)],
        budget: &mut usize,
        mut mismatches: Option<&mut Vec<Landing>>,
    ) -> Result<Option<Vec<RelocationEntry>>, ()> {
        let mut eligible = captured.to_vec();
        let mut result = None;
        while !eligible.is_empty() {
            *budget = budget.checked_sub(eligible.len() + birth.len()).ok_or(())?;
            let Some(plan) =
                self.relocation_pass(&eligible, center, birth, true, mismatches.as_deref_mut())
            else {
                if let Some(rejected) = mismatches {
                    rejected.clear();
                }
                return Ok(None);
            };
            if plan.len() == eligible.len() {
                result = Some(plan);
                break;
            }
            let mut accepted = plan.iter().map(|item| item.0).peekable();
            eligible.retain(|item| accepted.next_if_eq(&item.0).is_some());
        }
        if let Some(rejected) = mismatches
            && !rejected.is_empty()
        {
            let plan = result.as_deref().unwrap_or_default();
            *budget = budget
                .checked_sub(rejected.len() + plan.len() + birth.len())
                .ok_or(())?;
            self.filter_free_landings(rejected, plan, birth);
        }
        Ok(result)
    }

    /// A terrain failure does not vacate the source. Only the final successful
    /// plan releases leases, including when a rejected tail invalidates a chain.
    fn filter_free_landings(
        &self,
        rejected: &mut Vec<Landing>,
        plan: &[RelocationEntry],
        birth: &[(CellLease, GroundAccess)],
    ) {
        let departing: Vec<_> = plan.iter().map(|entry| entry.0).collect();
        let mut leases = crate::topology::lease::LeaseTransaction::new(self, &departing);
        let arrivals = plan
            .iter()
            .filter_map(|&(entity, _, lease)| lease.map(|slot| (slot, self.ground_access(entity))));
        for (lease, access) in birth.iter().copied().chain(arrivals) {
            if !leases.claim_exact(lease, access) {
                rejected.clear();
                return;
            }
        }
        rejected.retain(|&(entity, node)| {
            leases
                .claim_node(node, self.ground_access(entity), None)
                .is_some()
        });
    }

    fn relocation_pass(
        &self,
        captured: &[(SlotHandle, i32, i32)],
        center: engine_map::SurfaceNode,
        birth: &[(CellLease, GroundAccess)],
        partial: bool,
        mut mismatches: Option<&mut Vec<Landing>>,
    ) -> Option<Vec<RelocationEntry>> {
        let surface = center.surface;
        let center = center.cell;
        let map = self.map.as_ref()?;
        let mut members: Vec<_> = captured.iter().map(|&(entity, _, _)| entity).collect();
        members.sort_unstable();
        members.dedup();
        if members.len() != captured.len() {
            return None;
        }
        let mut leases = crate::topology::lease::LeaseTransaction::new(self, &members);
        for &(lease, access) in birth {
            if !leases.claim_exact(lease, access) {
                return None;
            }
        }
        let mut plan = Vec::with_capacity(captured.len());
        for &(entity, dx, dy) in captured {
            let mut candidate = || {
                if !(self.can_relocate_topology(entity)
                    || partial
                        && self.can_move_topology(entity)
                        && self.attachment_children(entity).is_empty())
                {
                    return None;
                }
                let pose = self.spatial_pose_slot(entity)?;
                if pose.layer != Layer::Ground {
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
                let nonexclusive = self.nonexclusive_entity(entity);
                let node = engine_map::SurfaceNode { surface, cell };
                if !self.surface_enabled(node)
                    || (map.has_outside_playable_cells() && !self.path_cell_playable(entity, node))
                    || locomotor.is_some_and(|l| {
                        l.nav_clearance > 1 && map.clearance(node) < l.nav_clearance
                    })
                {
                    return None;
                }
                let terrain = map.surface_cell(node)?;
                if terrain.blocked {
                    return None;
                }
                if (!nonexclusive || locomotor.is_some())
                    && !super::terrain_allows(locomotor, terrain)
                {
                    // A closed span, obstacle, lack of clearance or zero land
                    // speed on an otherwise supported surface is not a mismatch.
                    if let Some(rejected) = mismatches.as_deref_mut()
                        && !terrain.allows_surface(locomotor.map_or(1, |l| l.surfaces.0))
                    {
                        rejected.push((entity, node));
                    }
                    return None;
                }
                let lease = if nonexclusive {
                    None
                } else {
                    Some(leases.claim_node(node, self.ground_access(entity), None)?)
                };
                Some((entity, node, lease))
            };
            if let Some(item) = candidate() {
                plan.push(item);
            } else if !partial {
                return None;
            }
        }
        Some(plan)
    }

    /// The validated batch releases all old anchors and reservations before
    /// claiming any destination, allowing swaps without transient conflicts.
    pub(crate) fn commit_relocation(&mut self, plan: &[RelocationEntry]) {
        let facings: Vec<_> = plan
            .iter()
            .map(|&(entity, _, _)| self.movement.facing(entity))
            .collect();
        for &(entity, _, _) in plan {
            self.movement.despawn(entity);
        }
        for (&(entity, node, lease), facing) in plan.iter().zip(facings) {
            let cell = node.cell;
            let position = lease
                .and_then(|lease| slot_center(lease, self.ground_access(entity).slots))
                .unwrap_or(Position {
                    x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
                    y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
                });
            let pose = self
                .surface_target_pose(crate::SurfaceTarget { node, position })
                .expect("validated relocation terrain");
            self.commit_spatial_pose(entity, pose);
            if let Some(lease) = lease {
                let access = self.ground_access(entity);
                assert!(
                    self.movement.spawn_with_lease(entity, access, lease),
                    "preflighted relocation lease"
                );
            } else {
                self.movement.spawn_nonexclusive_surface(
                    entity,
                    position,
                    engine_map::SurfaceId(pose.surface_id),
                );
            }
            self.movement.anchors[entity.slot as usize]
                .as_mut()
                .unwrap()
                .facing = facing;
            self.refresh_zone_structure(entity);
            self.presentation_teleport(entity);
        }
    }
}

#[cfg(test)]
mod tests;
