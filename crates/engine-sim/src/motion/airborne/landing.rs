// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared surface-aware landing admission and placement.
use super::*;
use engine_map::{SurfaceId, SurfaceNode};

#[derive(Clone, Copy)]
pub(crate) struct Landing {
    pub(crate) node: SurfaceNode,
    pub(crate) lease: Option<movement::CellLease>,
    pub(crate) pose: SpatialPose,
}

impl Sim {
    /// Resolve the actual movement profile, not only the template used at spawn.
    /// All spatial returns validate the same node before they request a lease.
    pub(crate) fn landing_terrain(
        &self,
        entity: SlotHandle,
        node: SurfaceNode,
    ) -> Option<engine_map::TerrainCell> {
        let map = self.map.as_deref()?;
        let terrain = map.surface_cell(node)?;
        if !self.surface_enabled(node)
            || (map.has_outside_playable_cells() && !self.path_cell_playable(entity, node))
        {
            return None;
        }
        let profile = self
            .effective_ground_locomotor(entity)
            .ok()?
            .map(|id| &self.rules.locomotors[id.0 as usize])
            .filter(|def| movement::is_ground_mode(def.mode));
        let allowed = if let Some(profile) = profile {
            (profile.nav_clearance <= 1 || map.clearance(node) >= profile.nav_clearance)
                && movement::terrain_allows(Some(profile), terrain)
        } else {
            self.template_terrain_node_allows(self.template_slot(entity)?, node, true)
        };
        allowed.then_some(terrain)
    }

    pub(crate) fn landing_on_node(
        &self,
        entity: SlotHandle,
        node: SurfaceNode,
        ceiling: Option<SimFixed>,
    ) -> Option<Landing> {
        let terrain = self.landing_terrain(entity, node)?;
        let access = self.ground_access(entity);
        let nonexclusive = self.nonexclusive_entity(entity);
        let mut snapshot =
            (ceiling.is_some() && !nonexclusive).then(|| self.movement.cell_snapshot_node(node));
        loop {
            let lease = if nonexclusive {
                None
            } else if let Some(snapshot) = &snapshot {
                Some(movement::CellLease {
                    surface: node.surface,
                    cell: node.cell,
                    slot: snapshot.select(access, None)?,
                })
            } else {
                Some(self.movement.select_lease_node(node, access, None, None)?)
            };
            let position = lease
                .and_then(|lease| movement::slot_center(lease, access.slots))
                .unwrap_or_else(|| Position::at_cell_center(node.cell));
            let z = crate::world::entity_view::terrain_height(terrain, position);
            if ceiling.is_none_or(|ceiling| z <= ceiling) {
                return Some(Landing {
                    node,
                    lease,
                    pose: SpatialPose {
                        position,
                        z,
                        layer: Layer::Ground,
                        surface_id: node.surface.0,
                    },
                });
            }
            let (Some(snapshot), Some(lease)) = (&mut snapshot, lease) else {
                return None;
            };
            if !snapshot.claim(access, lease.slot) {
                return None;
            }
        }
    }

    pub(crate) fn landing_cell(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        limit: u8,
        ceiling: Option<SimFixed>,
    ) -> Option<Landing> {
        for radius in 0_i32..=i32::from(limit) {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx.abs().max(dy.abs()) != radius {
                        continue;
                    }
                    let Some((x, y)) = center.x.checked_add(dx).zip(center.y.checked_add(dy))
                    else {
                        continue;
                    };
                    let node = SurfaceNode {
                        surface: SurfaceId(0),
                        cell: CellCoord { x, y },
                    };
                    if let Some(landing) = self.landing_on_node(entity, node, ceiling) {
                        return Some(landing);
                    }
                }
            }
        }
        None
    }

    /// Highest enabled physical surface at or below the current height.
    pub(crate) fn support_height_below(
        &self,
        pose: SpatialPose,
        budget: &mut usize,
        landable_by: Option<SlotHandle>,
    ) -> Result<Option<SimFixed>, ()> {
        Ok(self
            .support_below(pose, budget, landable_by)?
            .map(|(_, z)| z))
    }

    pub(crate) fn support_below(
        &self,
        pose: SpatialPose,
        budget: &mut usize,
        landable_by: Option<SlotHandle>,
    ) -> Result<Option<(SurfaceNode, SimFixed)>, ()> {
        let Some(map) = self.map.as_deref() else {
            return Ok(None);
        };
        let cell = pose.position.cell_floor();
        let mut best = self
            .terrain_z(pose.position)
            .filter(|&z| z <= pose.z)
            .map(|z| {
                (
                    SurfaceNode {
                        surface: SurfaceId(0),
                        cell,
                    },
                    z,
                )
            });
        for cell in map.additional_surface_cells_at(pose.position.cell_floor()) {
            *budget = budget.checked_sub(1).ok_or(())?;
            if !self.surface_enabled(cell.node) {
                continue;
            }
            let z = crate::world::entity_view::terrain_height(cell.terrain, pose.position);
            if z <= pose.z
                && best.is_none_or(|(_, old)| z > old)
                && landable_by
                    .is_none_or(|entity| self.landing_on_node(entity, cell.node, Some(z)).is_some())
            {
                best = Some((cell.node, z));
            }
        }
        Ok(best)
    }
}
