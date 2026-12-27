// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exact ground-cell leases and small transaction-local occupancy snapshots.

use super::*;
use engine_math::SimFixed;
use engine_schema::SubCellSlots;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubSlot {
    Whole,
    Shared(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellLease {
    pub cell: CellCoord,
    pub surface: engine_map::SurfaceId,
    pub slot: SubSlot,
}

impl CellLease {
    pub(crate) fn node(self) -> engine_map::SurfaceNode {
        engine_map::SurfaceNode {
            surface: self.surface,
            cell: self.cell,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroundAccess {
    pub house: HouseId,
    pub slots: SubCellSlots,
}

/// One touched cell, including existing leases and transaction-local claims.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CellSnapshot {
    pub(super) valid: bool,
    pub(super) whole: Option<SlotHandle>,
    pub(super) access: Option<GroundAccess>,
    pub(super) shared: [Option<SlotHandle>; 5],
    pub(super) held: u8,
    pub(super) whole_held: bool,
}

/// A single initially empty ground cell for preflight before a world exists.
/// Holds only transaction-local claims. The live movement store still owns
/// the actual leases, slot selection and offsets when commands are submitted.
pub struct GroundReservation(CellSnapshot);

impl Default for GroundReservation {
    fn default() -> Self {
        Self(CellSnapshot {
            valid: true,
            ..Default::default()
        })
    }
}

impl GroundReservation {
    /// A failed claim leaves all slots available to their eligible occupants.
    pub fn reserve(&mut self, house: HouseId, slots: SubCellSlots) -> bool {
        self.0
            .claim_available(GroundAccess { house, slots }, None)
            .is_some()
    }
}

impl CellSnapshot {
    /// Reserve the whole cell for a separately validated transaction write.
    pub(crate) fn block_whole(&mut self) {
        self.whole_held = true;
    }

    pub(super) fn is_occupied(&self) -> bool {
        self.whole.is_some()
            || self.whole_held
            || self.held != 0
            || self.shared.iter().any(Option::is_some)
    }

    pub(super) fn reserve(
        &mut self,
        entity: SlotHandle,
        access: GroundAccess,
        slot: SubSlot,
    ) -> bool {
        if !self.claim(access, slot) {
            return false;
        }
        match slot {
            SubSlot::Whole => {
                self.whole_held = false;
                self.whole = Some(entity);
            }
            SubSlot::Shared(index) => {
                self.held &= !(1 << index);
                self.shared[index as usize] = Some(entity);
            }
        }
        true
    }

    pub(super) fn release(&mut self, entity: SlotHandle, slot: SubSlot) -> bool {
        let matches = match slot {
            SubSlot::Whole => self.whole == Some(entity),
            SubSlot::Shared(index) => self.shared.get(index as usize) == Some(&Some(entity)),
        };
        if matches {
            self.exclude(entity);
        }
        matches
    }

    pub(crate) fn exclude(&mut self, entity: SlotHandle) {
        if self.whole == Some(entity) {
            self.whole = None;
        }
        for owner in &mut self.shared {
            if *owner == Some(entity) {
                *owner = None;
            }
        }
        if self.held == 0 && self.shared.iter().all(Option::is_none) {
            self.access = None;
        }
    }

    pub(crate) fn select(
        &self,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<SubSlot> {
        if !self.valid {
            return None;
        }
        if self.whole.is_some() || self.whole_held {
            return None;
        }
        if access.slots == SubCellSlots::One {
            return (self.held == 0 && self.shared.iter().all(Option::is_none))
                .then_some(SubSlot::Whole);
        }
        if self.access.is_some_and(|existing| existing != access) {
            return None;
        }
        let count = slot_count(access.slots);
        let free = |index: usize| self.shared[index].is_none() && self.held & (1 << index) == 0;
        if let Some(SubSlot::Shared(index)) = preferred
            && usize::from(index) < count
            && free(usize::from(index))
        {
            return Some(SubSlot::Shared(index));
        }
        (0..count)
            .find(|&index| free(index))
            .map(|index| SubSlot::Shared(index as u8))
    }

    /// Claim the preferred slot if possible, otherwise the first legal one.
    pub(crate) fn claim_available(
        &mut self,
        access: GroundAccess,
        preferred: Option<SubSlot>,
    ) -> Option<SubSlot> {
        let slot = self.select(access, preferred)?;
        self.hold(access, slot);
        Some(slot)
    }

    /// A preselected lease cannot substitute a different free slot.
    pub(crate) fn claim(&mut self, access: GroundAccess, slot: SubSlot) -> bool {
        if self.select(access, Some(slot)) != Some(slot) {
            return false;
        }
        self.hold(access, slot);
        true
    }

    fn hold(&mut self, access: GroundAccess, slot: SubSlot) {
        match slot {
            SubSlot::Whole => self.whole_held = true,
            SubSlot::Shared(index) => {
                self.access = Some(access);
                self.held |= 1 << index;
            }
        }
    }
}

pub(super) fn slot_count(slots: SubCellSlots) -> usize {
    match slots {
        SubCellSlots::One => 1,
        SubCellSlots::Three => 3,
        SubCellSlots::Five => 5,
    }
}

/// Position is authoritative; callers must not apply this offset again.
pub(crate) fn slot_center(lease: CellLease, slots: SubCellSlots) -> Option<Position> {
    const QUARTER: i64 = 1 << 30;
    // sqrt(3)/12 in Q32.32, rounded once; the triangle is symmetric.
    const THIRD_HEIGHT: i64 = 619_925_131;
    let (dx, dy) = match (slots, lease.slot) {
        (SubCellSlots::One, SubSlot::Whole) => (0, 0),
        (SubCellSlots::Three, SubSlot::Shared(0)) => (-QUARTER, -THIRD_HEIGHT),
        (SubCellSlots::Three, SubSlot::Shared(1)) => (QUARTER, -THIRD_HEIGHT),
        (SubCellSlots::Three, SubSlot::Shared(2)) => (0, 2 * THIRD_HEIGHT),
        (SubCellSlots::Five, SubSlot::Shared(0)) => (0, 0),
        (SubCellSlots::Five, SubSlot::Shared(1)) => (-QUARTER, -QUARTER),
        (SubCellSlots::Five, SubSlot::Shared(2)) => (QUARTER, -QUARTER),
        (SubCellSlots::Five, SubSlot::Shared(3)) => (-QUARTER, QUARTER),
        (SubCellSlots::Five, SubSlot::Shared(4)) => (QUARTER, QUARTER),
        _ => return None,
    };
    Some(Position {
        x: SimFixed::from_bits((i64::from(lease.cell.x) << 32) + (1_i64 << 31) + dx),
        y: SimFixed::from_bits((i64::from(lease.cell.y) << 32) + (1_i64 << 31) + dy),
    })
}

impl Movement {
    pub(crate) fn cell_snapshot_node(&self, node: engine_map::SurfaceNode) -> CellSnapshot {
        self.occupancy.snapshot_node(node)
    }

    pub(crate) fn occupants_node(&self, node: engine_map::SurfaceNode) -> [Option<SlotHandle>; 5] {
        self.occupancy.occupants_node(node)
    }

    pub(crate) fn cell_snapshot(&self, cell: CellCoord) -> CellSnapshot {
        self.occupancy.snapshot(cell)
    }

    pub(crate) fn select_lease_node(
        &self,
        node: engine_map::SurfaceNode,
        access: GroundAccess,
        exclude: Option<SlotHandle>,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        if node.surface.0 == 0 {
            return self.select_lease(node.cell, access, exclude, preferred);
        }
        let mut snapshot = self.cell_snapshot_node(node);
        if let Some(entity) = exclude {
            snapshot.exclude(entity);
        }
        snapshot.select(access, preferred).map(|slot| CellLease {
            surface: node.surface,
            cell: node.cell,
            slot,
        })
    }

    pub(crate) fn select_lease(
        &self,
        cell: CellCoord,
        access: GroundAccess,
        exclude: Option<SlotHandle>,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        if access.slots == SubCellSlots::One && self.occupancy.whole_available(cell, exclude) {
            return Some(CellLease {
                surface: engine_map::SurfaceId(0),
                cell,
                slot: SubSlot::Whole,
            });
        }
        let mut snapshot = self.cell_snapshot(cell);
        if let Some(entity) = exclude {
            snapshot.exclude(entity);
        }
        snapshot.select(access, preferred).map(|slot| CellLease {
            surface: engine_map::SurfaceId(0),
            cell,
            slot,
        })
    }

    pub(crate) fn occupy_lease(
        &mut self,
        entity: SlotHandle,
        access: GroundAccess,
        lease: CellLease,
    ) -> bool {
        self.occupancy.occupy_lease(entity, access, lease)
    }

    pub(crate) fn release_lease(&mut self, entity: SlotHandle, lease: CellLease) -> bool {
        if self.occupancy.lease_for_node(lease.node(), entity) != Some(lease) {
            return false;
        }
        if lease.slot == SubSlot::Whole && lease.surface.0 == 0 {
            self.set_zone_structure(lease.cell, false);
        }
        self.occupancy.release_lease(entity, lease)
    }

    pub(crate) fn occupants(&self, cell: CellCoord) -> [Option<SlotHandle>; 5] {
        self.occupancy.occupants(cell)
    }

    pub(crate) fn cell_occupied(&self, cell: CellCoord) -> bool {
        self.occupancy.any(cell)
    }

    pub(crate) fn entity_leases(&self, entity: SlotHandle) -> [Option<CellLease>; 2] {
        let anchor = self
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref);
        if anchor.is_none_or(|anchor| anchor.nonexclusive) {
            return [None, None];
        }
        let current = anchor
            .and_then(|anchor| anchor.placement)
            .filter(|lease| self.occupancy.lease_for_node(lease.node(), entity) == Some(*lease));
        let reserved = self
            .units
            .get(entity.slot)
            .and_then(|unit| unit.reserved())
            .filter(|lease| self.occupancy.lease_for_node(lease.node(), entity) == Some(*lease));
        [current, reserved]
    }

    pub(crate) fn set_lease_house(&mut self, entity: SlotHandle, house: HouseId) {
        for lease in self.entity_leases(entity).into_iter().flatten() {
            self.occupancy.set_lease_house(entity, lease, house);
        }
    }

    pub(crate) fn spawn_with_lease(
        &mut self,
        entity: SlotHandle,
        access: GroundAccess,
        lease: CellLease,
    ) -> bool {
        if !self.occupy_lease(entity, access, lease) {
            return false;
        }
        let index = entity.slot as usize;
        if self.anchors.len() <= index {
            self.anchors.resize_with(index + 1, || None);
        }
        self.anchors[index] = Some(Anchor {
            placement: Some(lease),
            ..Anchor::default()
        });
        true
    }
}
impl Sim {
    pub(crate) fn ground_access_for_template(
        &self,
        template: TemplateId,
        house: HouseId,
    ) -> GroundAccess {
        let template = &self.rules.templates()[template.0 as usize];
        let slots = template.sub_cell_slots;
        GroundAccess { house, slots }
    }

    pub(crate) fn ground_access(&self, entity: SlotHandle) -> GroundAccess {
        let index = entity.slot as usize;
        self.ground_access_for_template(self.entities.templates[index], self.entities.owners[index])
    }

    /// Return the current ground-cell slot, excluding air and nonexclusive entities.
    pub fn ground_subcell(
        &self,
        entity: EntityId,
    ) -> Option<(CellCoord, u8, engine_schema::SubCellSlots)> {
        let handle = self.registry.get(entity)?;
        let pose = self.spatial_pose_slot(handle)?;
        if pose.layer != Layer::Ground {
            return None;
        }
        let lease = self
            .movement
            .entity_leases(handle)
            .into_iter()
            .flatten()
            .find(|lease| lease.cell == pose.position.cell_floor())?;
        let index = match lease.slot {
            SubSlot::Whole => 0,
            SubSlot::Shared(index) => index,
        };
        Some((lease.cell, index, self.ground_access(handle).slots))
    }

    pub(crate) fn actual_ground_occupants(&self, cell: CellCoord) -> [Option<SlotHandle>; 5] {
        self.actual_ground_occupants_node(engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        })
    }
    pub(crate) fn actual_ground_occupants_node(
        &self,
        node: engine_map::SurfaceNode,
    ) -> [Option<SlotHandle>; 5] {
        let cell = node.cell;
        let mut occupants = self.movement.occupants_node(node);
        for entity in &mut occupants {
            if !entity.is_some_and(|handle| {
                self.is_alive_slot(handle)
                    && (self.movement.occupancy.is_footprint_node(node)
                        || self.spatial_pose_slot(handle).is_some_and(|pose| {
                            pose.layer == Layer::Ground
                                && pose.surface_id == node.surface.0
                                && pose.position.cell_floor() == cell
                        }))
            }) {
                *entity = None;
            }
        }
        occupants.sort_unstable_by_key(|entity| {
            entity.map_or(u64::MAX, |handle| u64::from(handle.slot))
        });
        occupants
    }
}
