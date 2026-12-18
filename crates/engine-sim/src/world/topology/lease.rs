// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-transaction views of only the ground cells touched by a write set.
//!
//! The movement index remains authoritative. These snapshots remove only the
//! captured generations that the transaction will release and record pending
//! claims until all participants have been validated.

use super::*;
use crate::movement::{CellLease, CellSnapshot, GroundAccess, SubSlot};
use crate::storage::DenseSparseSet;
use engine_map::CellBounds;

pub(crate) struct LeaseTransaction<'a> {
    sim: &'a Sim,
    bounds: Option<CellBounds>,
    first: Option<(u32, CellSnapshot)>,
    cells: DenseSparseSet<CellSnapshot>,
    excluded: Vec<SlotHandle>,
}

impl<'a> LeaseTransaction<'a> {
    pub(crate) fn new(sim: &'a Sim, excluded: &[SlotHandle]) -> Self {
        let bounds = sim.map.as_deref().and_then(StaticMap::bounds);
        let mut excluded = excluded.to_vec();
        excluded.sort_unstable();
        excluded.dedup();
        Self {
            sim,
            bounds,
            first: None,
            cells: DenseSparseSet::default(),
            excluded,
        }
    }

    fn snapshot(&mut self, cell: CellCoord) -> Option<&mut CellSnapshot> {
        self.snapshot_node(engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        })
    }

    fn snapshot_node(&mut self, node: engine_map::SurfaceNode) -> Option<&mut CellSnapshot> {
        let index = if node.surface.0 == 0 {
            self.bounds?.index(node.cell)?.as_usize()
        } else {
            self.sim.map.as_deref()?.node_index(node)?.as_usize()
        };
        let index = u32::try_from(index).ok()?;
        if self.first.as_ref().is_some_and(|entry| entry.0 == index) {
            return self.first.as_mut().map(|entry| &mut entry.1);
        }
        if self.first.is_none() || self.cells.get(index).is_none() {
            let mut snapshot = self.sim.movement.cell_snapshot_node(node);
            for entity in self.sim.movement.occupants_node(node).into_iter().flatten() {
                if self.excluded.binary_search(&entity).is_ok() {
                    snapshot.exclude(entity);
                }
            }
            if self.first.is_none() {
                self.first = Some((index, snapshot));
                return self.first.as_mut().map(|entry| &mut entry.1);
            }
            self.cells.insert(index, snapshot);
        }
        self.cells.get_mut(index)
    }

    /// Select and hold an exact slot; no authoritative occupancy is changed.
    pub(crate) fn claim(
        &mut self,
        cell: CellCoord,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        self.claim_node(
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            access,
            preferred,
        )
    }

    pub(crate) fn claim_node(
        &mut self,
        node: engine_map::SurfaceNode,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        let snapshot = self.snapshot_node(node)?;
        let slot = snapshot.select(access, preferred)?;
        snapshot.claim(access, slot).then_some(CellLease {
            surface: node.surface,
            cell: node.cell,
            slot,
        })
    }

    fn select(
        &mut self,
        cell: CellCoord,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        self.snapshot(cell)?
            .select(access, preferred)
            .map(|slot| CellLease {
                surface: engine_map::SurfaceId(0),
                cell,
                slot,
            })
    }

    /// Hold a slot already selected by another participant in the same plan.
    pub(crate) fn claim_exact(&mut self, lease: CellLease, access: GroundAccess) -> bool {
        self.snapshot_node(lease.node())
            .is_some_and(|snapshot| snapshot.claim(access, lease.slot))
    }

    pub(crate) fn block_whole(&mut self, node: engine_map::SurfaceNode) {
        if let Some(snapshot) = self.snapshot_node(node) {
            snapshot.block_whole();
        }
    }

    pub(crate) fn release_entity(&mut self, entity: SlotHandle) {
        let leases = self.sim.movement.entity_leases(entity);
        for lease in leases.into_iter().flatten() {
            if let Some(snapshot) = self.snapshot_node(lease.node()) {
                snapshot.exclude(entity);
            }
        }
        let template = self.sim.entities.templates[entity.slot as usize];
        if self.sim.rules.templates()[template.0 as usize]
            .footprint
            .len()
            > 1
            && let Some(anchor) = leases[0]
            && let Some(cells) = self.sim.template_cells(template, anchor.cell)
        {
            for cell in cells {
                if let Some(snapshot) = self.snapshot(cell) {
                    snapshot.exclude(entity);
                }
            }
        }
    }

    pub(crate) fn claim_cells(
        &mut self,
        cells: &[CellCoord],
        center: CellCoord,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        if cells == [center] {
            return self.claim(center, access, preferred);
        }
        let mut claims = Vec::with_capacity(cells.len());
        for &cell in cells {
            let wanted = if cell == center { preferred } else { None };
            let lease = self.select(cell, access, wanted)?;
            claims.push(lease);
        }
        let anchor = claims.iter().copied().find(|lease| lease.cell == center)?;
        for lease in claims {
            assert!(
                self.claim_exact(lease, access),
                "selected lease remains free"
            );
        }
        Some(anchor)
    }
}

impl Sim {
    /// Validate and claim one additional-surface node; flat callers keep their existing path.
    pub(crate) fn plan_spawn_lease_on_surface(
        &self,
        transaction: &mut LeaseTransaction<'_>,
        template: TemplateId,
        house: HouseId,
        location: (Position, engine_map::SurfaceId),
        placed: bool,
        preferred: Option<SubSlot>,
    ) -> Result<Option<CellLease>, ()> {
        let (position, surface) = location;
        if surface.0 == 0 {
            // Only trusted initial placements can use an authored fixture anchor.
            // The ordinary transaction still arbitrates every exclusive claim.
            let center = position.cell_floor();
            let def = &self.rules.templates()[template.0 as usize];
            let fixture = placed
                && !def.blueprint
                && def.locomotor.is_none()
                && (def.footprint.is_empty() || def.footprint.as_slice() == [(0, 0)]);
            // A non-occupying map fixture can be anchored to the section even
            // when its substrate is impassable. It stays outside deck eviction
            // so the same handle receives later repair and damage events.
            if fixture
                && self.nonexclusive_template(template)
                && let Some(map) = self.map.as_ref()
                && let Some(mut substrate) = map.cell(center).filter(|t| t.blocked)
                && self
                    .surface_passability
                    .linked(center)
                    .any(|id| self.surface_passability.section(id).center() == center)
            {
                substrate.blocked = false;
                return substrate
                    .allows_surface(
                        def.footprint_surfaces
                            .unwrap_or(engine_schema::SurfaceMask::GROUND)
                            .0,
                    )
                    .then_some(None)
                    .ok_or(());
            }
            if fixture
                && !self.nonexclusive_template(template)
                && let Some(map) = self.map.as_ref().filter(|m| m.fixture_anchor(center))
                && let Some(mut substrate) = map.cell(center)
            {
                substrate.blocked = false;
                if !substrate.allows_surface(
                    def.footprint_surfaces
                        .unwrap_or(engine_schema::SurfaceMask::GROUND)
                        .0,
                ) {
                    return Err(());
                }
                return transaction
                    .claim(
                        center,
                        self.ground_access_for_template(template, house),
                        preferred,
                    )
                    .map(Some)
                    .ok_or(());
            }
            return self.plan_spawn_lease(
                transaction,
                template,
                house,
                position,
                placed,
                preferred,
            );
        }
        let def = &self.rules.templates()[template.0 as usize];
        if self.airborne_spawn_profile(template).is_some()
            || def.blueprint
            || def.footprint.len() > 1
            || movement::ground_spawn_cell_at_center(position).is_none()
        {
            return Err(());
        }
        let node = engine_map::SurfaceNode {
            surface,
            cell: position.cell_floor(),
        };
        if !self.surface_enabled(node) {
            return Err(());
        }
        let map = self.map.as_deref().ok_or(())?;
        let locomotor = def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize));
        if !self.template_terrain_node_allows(template, node, false)
            || locomotor.is_some_and(|profile| {
                profile.nav_clearance > 1 && map.clearance(node) < profile.nav_clearance
            })
        {
            return Err(());
        }
        if self.nonexclusive_template(template) {
            return Ok(None);
        }
        transaction
            .claim_node(
                node,
                self.ground_access_for_template(template, house),
                preferred,
            )
            .map(Some)
            .ok_or(())
    }

    /// Validate spawn geometry independently of temporary or actual claims.
    pub(super) fn spawn_geometry_valid(
        &self,
        template: TemplateId,
        position: Position,
        placed: bool,
    ) -> bool {
        if self.airborne_spawn_profile(template).is_some() {
            return self.air_spawn_pose(template, position).is_some();
        }
        if self.map.is_none() {
            return true;
        }
        let def = &self.rules.templates()[template.0 as usize];
        if def.blueprint && !placed {
            // The temporary anchor belongs to the producer. The finished
            // footprint is checked against the requested site on placement.
            return movement::ground_spawn_cell_at_center(position).is_some()
                && self
                    .map
                    .as_ref()
                    .and_then(|map| {
                        map.surface_cell(engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(0),
                            cell: position.cell_floor(),
                        })
                    })
                    .is_some_and(|t| !t.blocked);
        }
        let clearance_valid = def
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_none_or(|profile| {
                profile.nav_clearance <= 1
                    || self.map.as_ref().is_some_and(|map| {
                        map.clearance(engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(0),
                            cell: position.cell_floor(),
                        }) >= profile.nav_clearance
                    })
            });
        movement::ground_spawn_cell_at_center(position).is_some()
            && clearance_valid
            && self.template_terrain_allows(template, position.cell_floor())
    }

    /// Check geometry and hold all resulting claims in the transaction view.
    /// Air, unplaced blueprints, and nonexclusive entities claim no ground.
    pub(crate) fn plan_spawn_lease(
        &self,
        transaction: &mut LeaseTransaction<'_>,
        template: TemplateId,
        house: HouseId,
        position: Position,
        placed: bool,
        preferred: Option<SubSlot>,
    ) -> Result<Option<CellLease>, ()> {
        if !self.spawn_geometry_valid(template, position, placed) {
            return Err(());
        }
        let def = &self.rules.templates()[template.0 as usize];
        if self.map.is_none()
            || self.airborne_spawn_profile(template).is_some()
            || def.blueprint && !placed
            || self.nonexclusive_template(template)
        {
            return Ok(None);
        }
        let center = position.cell_floor();
        let access = self.ground_access_for_template(template, house);
        if def.footprint.is_empty() || def.footprint.as_slice() == [(0, 0)] {
            return transaction
                .claim(center, access, preferred)
                .map(Some)
                .ok_or(());
        }
        let cells = self.template_cells(template, center).ok_or(())?;
        transaction
            .claim_cells(&cells, center, access, preferred)
            .map(Some)
            .ok_or(())
    }
}
