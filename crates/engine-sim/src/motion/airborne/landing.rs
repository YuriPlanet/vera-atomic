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
        let enabled = self.surface_enabled(node);
        self.landing_terrain_enabled(entity, node, enabled)
    }

    /// Surface admission with an explicit effective flag for same-bucket preflight.
    pub(crate) fn landing_terrain_enabled(
        &self,
        entity: SlotHandle,
        node: SurfaceNode,
        enabled: bool,
    ) -> Option<engine_map::TerrainCell> {
        let map = self.map.as_deref()?;
        let terrain = map.surface_cell(node)?;
        if !enabled || (map.has_outside_playable_cells() && !self.path_cell_playable(entity, node))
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

    /// Search an alternate landing cell. With an explicit surface only that
    /// physical layer may be used; automatic selection rechecks the actual top
    /// surface of each candidate cell instead of assuming surface zero.
    pub(crate) fn landing_cell(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        limit: u8,
        ceiling: Option<SimFixed>,
        surface: Option<SurfaceId>,
    ) -> Option<Landing> {
        // Commit cannot be deferred after occupancy has been released. Its
        // local search is bounded by the validated LandingRadius (at most 16).
        self.try_landing_cell(entity, center, limit, ceiling, surface, None)
            .expect("commit has no sweep budget")
    }

    fn try_landing_cell(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        limit: u8,
        ceiling: Option<SimFixed>,
        surface: Option<SurfaceId>,
        mut budget: Option<&mut usize>,
    ) -> Result<Option<Landing>, ()> {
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
                    let cell = CellCoord { x, y };
                    if let Some(work) = budget.as_deref_mut() {
                        *work = work.checked_sub(1).ok_or(())?;
                    }
                    let Some((node, _)) = self.support_at(
                        Position::at_cell_center(cell),
                        ceiling,
                        budget.as_deref_mut(),
                    )?
                    else {
                        continue;
                    };
                    if surface.is_some_and(|wanted| wanted != node.surface) {
                        continue;
                    }
                    if let Some(landing) = self.landing_on_node(entity, node, ceiling) {
                        return Ok(Some(landing));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Highest enabled physical surface at or below the current height.
    pub(crate) fn support_height_below(
        &self,
        pose: SpatialPose,
        budget: &mut usize,
    ) -> Result<Option<SimFixed>, ()> {
        Ok(self.support_below(pose, budget)?.map(|(_, z)| z))
    }

    /// Recheck whether a blocked landing has become admissible again without
    /// emitting another obstruction event. An explicit deck support may only
    /// retry on that same physical surface; ground contact may search nearby
    /// cells using automatic top-surface selection.
    pub(crate) fn blocked_landing_available(
        &self,
        entity: SlotHandle,
        old: SpatialPose,
        center: Option<CellCoord>,
        limit: u8,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some((node, _)) = self.support_below(old, budget)? else {
            return Ok(false);
        };
        let ceiling = Some(old.z);
        let (center, surface) = if node.surface.0 == 0 {
            (center.unwrap_or(node.cell), None)
        } else {
            (node.cell, Some(node.surface))
        };
        Ok(self
            .try_landing_cell(entity, center, limit, ceiling, surface, Some(budget))?
            .is_some())
    }

    pub(crate) fn support_below(
        &self,
        pose: SpatialPose,
        budget: &mut usize,
    ) -> Result<Option<(SurfaceNode, SimFixed)>, ()> {
        self.support_at(pose.position, Some(pose.z), Some(budget))
    }

    /// Highest enabled support at this exact point, no higher than the probe.
    /// The caller must restrict dynamic terrain queries to observed cells.
    pub fn surface_below(
        &self,
        position: Position,
        ceiling: SimFixed,
    ) -> Option<(SurfaceNode, SimFixed)> {
        self.support_at(position, Some(ceiling), None)
            .ok()
            .flatten()
    }

    /// No passability or occupancy lookup here. At equal height the explicit
    /// surface wins both for exact XY descent and for alternative cell centers.
    fn support_at(
        &self,
        position: Position,
        ceiling: Option<SimFixed>,
        mut budget: Option<&mut usize>,
    ) -> Result<Option<(SurfaceNode, SimFixed)>, ()> {
        let Some(map) = self.map.as_deref() else {
            return Ok(None);
        };
        let cell = position.cell_floor();
        let mut best = self
            .terrain_z(position)
            .filter(|&z| ceiling.is_none_or(|limit| z <= limit))
            .map(|z| {
                (
                    SurfaceNode {
                        surface: SurfaceId(0),
                        cell,
                    },
                    z,
                )
            });
        for cell in map.additional_surface_cells_at(position.cell_floor()) {
            if let Some(work) = budget.as_deref_mut() {
                *work = work.checked_sub(1).ok_or(())?;
            }
            if !self.surface_enabled(cell.node) {
                continue;
            }
            let z = crate::world::entity_view::terrain_height(cell.terrain, position);
            let better = best.is_none_or(|(old_node, old_z)| {
                (z, cell.node.surface.0) > (old_z, old_node.surface.0)
            });
            if ceiling.is_none_or(|limit| z <= limit) && better {
                best = Some((cell.node, z));
            }
        }
        Ok(best)
    }
}
