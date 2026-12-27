// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    CellCoord, CellLease, CellSnapshot, DenseSparseSet, GroundAccess, SlotHandle, StaticMap,
    SubSlot,
};
use engine_map::{SurfaceId, SurfaceNode};

fn ground(cell: CellCoord) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(0),
        cell,
    }
}

impl super::Movement {
    pub(crate) fn mark_surface_change(&mut self, node: SurfaceNode) {
        self.zones.mark_surface_change(node);
    }
}

struct SharedCell {
    access: GroundAccess,
    owners: [Option<SlotHandle>; 5],
}

#[derive(Default)]
pub(super) struct MotionReservations {
    overrides: Vec<Option<bool>>,
    touched: Vec<usize>,
    nonexclusive: bool,
    shared: DenseSparseSet<CellSnapshot>,
    shared_touched: Vec<u32>,
}

impl MotionReservations {
    pub(super) fn start(&mut self, occupancy: &Occupancy) {
        self.overrides.resize(occupancy.owners.len(), None);
        for index in self.touched.drain(..) {
            self.overrides[index] = None;
        }
        for index in self.shared_touched.drain(..) {
            self.shared.remove(index);
        }
    }

    pub(super) fn occupied(&self, occupancy: &Occupancy, cell: CellCoord) -> bool {
        self.occupied_node(occupancy, ground(cell))
    }

    pub(super) fn occupied_node(&self, occupancy: &Occupancy, node: SurfaceNode) -> bool {
        if self.nonexclusive {
            return false;
        }
        let Some(index) = occupancy.node_index(node) else {
            return true;
        };
        if let Some(snapshot) = self.shared.get(index as u32) {
            return snapshot.is_occupied();
        }
        self.overrides[index].unwrap_or_else(|| {
            if node.surface.0 == 0 {
                occupancy.any(node.cell)
            } else {
                occupancy.snapshot_node(node).is_occupied()
            }
        })
    }

    pub(super) fn set(&mut self, occupancy: &Occupancy, cell: CellCoord, occupied: bool) {
        self.set_node(occupancy, ground(cell), occupied);
    }

    pub(super) fn set_node(&mut self, occupancy: &Occupancy, node: SurfaceNode, occupied: bool) {
        if self.nonexclusive {
            return;
        }
        let index = occupancy.node_index(node).expect("reservation node exists");
        if let Some(snapshot) = self.shared.get_mut(index as u32) {
            snapshot.whole_held = occupied;
            if !occupied {
                snapshot.whole = None;
            }
            return;
        }
        if self.overrides[index].replace(occupied).is_none() {
            self.touched.push(index);
        }
    }
    pub(super) fn set_nonexclusive(&mut self, nonexclusive: bool) {
        self.nonexclusive = nonexclusive;
    }

    fn snapshot_mut(
        &mut self,
        occupancy: &Occupancy,
        node: SurfaceNode,
    ) -> Option<&mut CellSnapshot> {
        let index = occupancy.node_index(node)?;
        if self.shared.get(index as u32).is_none() {
            let mut snapshot = occupancy.snapshot_node(node);
            if let Some(occupied) = self.overrides[index].take() {
                if occupied {
                    snapshot.whole_held = true;
                } else if !occupied {
                    snapshot.whole = None;
                }
            }
            self.shared.insert(index as u32, snapshot);
            self.shared_touched.push(index as u32);
        }
        self.shared.get_mut(index as u32)
    }

    pub(super) fn select_lease(
        &self,
        occupancy: &Occupancy,
        cell: CellCoord,
        access: GroundAccess,
        entity: SlotHandle,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        self.select_lease_node(occupancy, ground(cell), access, entity, preferred)
    }

    pub(super) fn select_lease_node(
        &self,
        occupancy: &Occupancy,
        node: SurfaceNode,
        access: GroundAccess,
        entity: SlotHandle,
        preferred: Option<SubSlot>,
    ) -> Option<CellLease> {
        occupancy.node_index(node)?;
        if self.nonexclusive {
            return Some(CellLease {
                surface: node.surface,
                cell: node.cell,
                slot: SubSlot::Whole,
            });
        }
        let mut snapshot = self.preview_node(occupancy, node)?;
        snapshot.exclude(entity);
        snapshot.select(access, preferred).map(|slot| CellLease {
            surface: node.surface,
            cell: node.cell,
            slot,
        })
    }

    pub(super) fn has_other(
        &self,
        occupancy: &Occupancy,
        cell: CellCoord,
        entity: SlotHandle,
    ) -> bool {
        self.preview(occupancy, cell).is_none_or(|mut snapshot| {
            snapshot.exclude(entity);
            snapshot.is_occupied()
        })
    }

    fn preview(&self, occupancy: &Occupancy, cell: CellCoord) -> Option<CellSnapshot> {
        self.preview_node(occupancy, ground(cell))
    }

    fn preview_node(&self, occupancy: &Occupancy, node: SurfaceNode) -> Option<CellSnapshot> {
        let index = occupancy.node_index(node)?;
        let snapshot = if let Some(snapshot) = self.shared.get(index as u32) {
            *snapshot
        } else {
            let mut snapshot = occupancy.snapshot_node(node);
            if let Some(occupied) = self.overrides[index] {
                if occupied {
                    snapshot.whole_held = true;
                } else if !occupied {
                    snapshot.whole = None;
                }
            }
            snapshot
        };
        Some(snapshot)
    }

    pub(super) fn reserve_lease(
        &mut self,
        occupancy: &Occupancy,
        lease: CellLease,
        access: GroundAccess,
        entity: SlotHandle,
    ) -> bool {
        self.nonexclusive
            || self
                .snapshot_mut(occupancy, lease.node())
                .is_some_and(|snapshot| snapshot.reserve(entity, access, lease.slot))
    }

    pub(super) fn release_lease(
        &mut self,
        occupancy: &Occupancy,
        lease: CellLease,
        entity: SlotHandle,
    ) -> bool {
        self.nonexclusive
            || self
                .snapshot_mut(occupancy, lease.node())
                .is_some_and(|snapshot| snapshot.release(entity, lease.slot))
    }
}

#[derive(Default)]
pub(super) struct Occupancy {
    bounds: Option<engine_map::CellBounds>,
    map: Option<std::sync::Arc<StaticMap>>,
    owners: Vec<Option<SlotHandle>>,
    shared: DenseSparseSet<SharedCell>,
    // Only walkable foundation cells need a separate owner. A mobile lease
    // can come and go there without erasing the static footprint index.
    passages: DenseSparseSet<SlotHandle>,
    footprint_words: Vec<u64>,
    footprint_count: usize,
    /// Stationary ground occupants used by the rebuildable zone index.
    structural_words: Vec<u64>,
    structural_count: usize,
}
impl Occupancy {
    pub(super) fn new(map: Option<std::sync::Arc<StaticMap>>) -> Self {
        let bounds = map.as_deref().and_then(StaticMap::bounds);
        let slots = map.as_deref().map_or(0, StaticMap::node_slots);
        Self {
            bounds,
            map,
            owners: vec![None; slots],
            shared: DenseSparseSet::default(),
            footprint_words: vec![0; bounds.map_or(0, |b| b.len().div_ceil(64))],
            footprint_count: 0,
            passages: DenseSparseSet::default(),
            structural_words: vec![0; bounds.map_or(0, |b| b.len().div_ceil(64))],
            structural_count: 0,
        }
    }
    pub(super) fn owner(&self, cell: CellCoord) -> Option<SlotHandle> {
        self.bounds
            .and_then(|b| b.index(cell))
            .and_then(|i| self.owners[i.as_usize()])
    }
    pub(super) fn passage(&self, cell: CellCoord) -> Option<SlotHandle> {
        let index = self.bounds?.index(cell)?.as_usize();
        self.passages.get(index as u32).copied()
    }
    pub(super) fn snapshot(&self, cell: CellCoord) -> CellSnapshot {
        self.snapshot_node(engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        })
    }
    pub(super) fn node_index(&self, node: engine_map::SurfaceNode) -> Option<usize> {
        crate::motion::node_index(node, self.map.as_deref(), || {
            self.bounds?.index(node.cell).map(|index| index.as_usize())
        })
    }
    pub(super) fn snapshot_node(&self, node: engine_map::SurfaceNode) -> CellSnapshot {
        let Some(index) = self.node_index(node) else {
            return CellSnapshot::default();
        };
        let shared = self.shared.get(index as u32);
        CellSnapshot {
            valid: true,
            whole: self.owners[index],
            access: shared.map(|group| group.access),
            shared: shared.map_or([None; 5], |group| group.owners),
            ..CellSnapshot::default()
        }
    }

    pub(super) fn occupants(&self, cell: CellCoord) -> [Option<SlotHandle>; 5] {
        self.occupants_node(engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        })
    }
    pub(super) fn occupants_node(&self, node: engine_map::SurfaceNode) -> [Option<SlotHandle>; 5] {
        let Some(index) = self.node_index(node) else {
            return [None; 5];
        };
        if let Some(owner) = self.owners[index] {
            [Some(owner), None, None, None, None]
        } else {
            self.shared
                .get(index as u32)
                .map_or([None; 5], |group| group.owners)
        }
    }

    pub(super) fn lease_for_node(
        &self,
        node: engine_map::SurfaceNode,
        entity: SlotHandle,
    ) -> Option<CellLease> {
        let cell = node.cell;
        let snapshot = self.snapshot_node(node);
        if snapshot.whole == Some(entity) {
            return Some(CellLease {
                surface: node.surface,
                cell,
                slot: SubSlot::Whole,
            });
        }
        snapshot
            .shared
            .iter()
            .position(|owner| *owner == Some(entity))
            .map(|slot| CellLease {
                surface: node.surface,
                cell,
                slot: SubSlot::Shared(slot as u8),
            })
    }

    pub(super) fn any(&self, cell: CellCoord) -> bool {
        let Some(index) = self.bounds.and_then(|bounds| bounds.index(cell)) else {
            return false;
        };
        self.owners[index.as_usize()].is_some()
            || self.shared.get(index.as_usize() as u32).is_some()
    }

    pub(super) fn whole_available(&self, cell: CellCoord, exclude: Option<SlotHandle>) -> bool {
        self.bounds
            .and_then(|bounds| bounds.index(cell))
            .is_some_and(|index| {
                let index = index.as_usize();
                self.shared.get(index as u32).is_none()
                    && self.owners[index].is_none_or(|owner| Some(owner) == exclude)
            })
    }

    pub(super) fn occupy_lease(
        &mut self,
        entity: SlotHandle,
        access: GroundAccess,
        lease: CellLease,
    ) -> bool {
        let Some(index) = self.node_index(lease.node()) else {
            return false;
        };
        if lease.slot == SubSlot::Whole && access.slots == engine_schema::SubCellSlots::One {
            if self.shared.get(index as u32).is_some() {
                return false;
            }
            return match self.owners[index] {
                Some(owner) => owner == entity,
                None => {
                    self.owners[index] = Some(entity);
                    true
                }
            };
        }
        let mut snapshot = self.snapshot_node(lease.node());
        // An existing exact lease is an idempotent commit, not a second slot.
        if match lease.slot {
            SubSlot::Whole => snapshot.whole == Some(entity),
            SubSlot::Shared(slot) => snapshot.shared.get(usize::from(slot)) == Some(&Some(entity)),
        } {
            return match lease.slot {
                SubSlot::Whole => access.slots == engine_schema::SubCellSlots::One,
                SubSlot::Shared(_) => snapshot.access == Some(access),
            };
        }
        if snapshot.shared.contains(&Some(entity)) || snapshot.whole == Some(entity) {
            return false;
        }
        if !snapshot.claim(access, lease.slot) {
            return false;
        }
        match lease.slot {
            SubSlot::Whole => self.owners[index] = Some(entity),
            SubSlot::Shared(slot) => {
                if self.shared.get(index as u32).is_none() {
                    self.shared.insert(
                        index as u32,
                        SharedCell {
                            access,
                            owners: [None; 5],
                        },
                    );
                }
                self.shared
                    .get_mut(index as u32)
                    .expect("inserted group")
                    .owners[slot as usize] = Some(entity);
            }
        }
        true
    }

    pub(super) fn release_lease(&mut self, entity: SlotHandle, lease: CellLease) -> bool {
        let Some(index) = self.node_index(lease.node()) else {
            return false;
        };
        match lease.slot {
            SubSlot::Whole if self.owners[index] == Some(entity) => {
                if lease.surface.0 == 0 {
                    self.remove(lease.cell, entity);
                } else {
                    self.owners[index] = None;
                }
                true
            }
            SubSlot::Shared(slot) => {
                let Some(group) = self.shared.get_mut(index as u32) else {
                    return false;
                };
                let Some(owner) = group.owners.get_mut(slot as usize) else {
                    return false;
                };
                if *owner != Some(entity) {
                    return false;
                }
                *owner = None;
                if group.owners.iter().all(Option::is_none) {
                    self.shared.remove(index as u32);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn set_lease_house(
        &mut self,
        entity: SlotHandle,
        lease: CellLease,
        house: super::HouseId,
    ) {
        let SubSlot::Shared(slot) = lease.slot else {
            return;
        };
        let Some(index) = self.node_index(lease.node()) else {
            return;
        };
        if let Some(group) = self.shared.get_mut(index as u32)
            && group.owners.get(slot as usize) == Some(&Some(entity))
        {
            group.access.house = house;
        }
    }
    pub(super) fn is_footprint(&self, cell: CellCoord) -> bool {
        self.bounds
            .and_then(|bounds| bounds.index(cell))
            .is_some_and(|index| {
                let index = index.as_usize();
                self.footprint_words[index / 64] & (1_u64 << (index % 64)) != 0
            })
    }

    #[inline]
    pub(super) fn is_footprint_node(&self, node: SurfaceNode) -> bool {
        node.surface.0 == 0 && self.is_footprint(node.cell) && self.passage(node.cell).is_none()
    }
    pub(super) fn is_structural(&self, cell: CellCoord) -> bool {
        self.bounds
            .and_then(|bounds| bounds.index(cell))
            .is_some_and(|index| {
                let index = index.as_usize();
                self.structural_words[index / 64] & (1_u64 << (index % 64)) != 0
            })
    }
    pub(super) fn has_structural(&self) -> bool {
        self.structural_count != 0
    }

    pub(super) fn set_structural(&mut self, cell: CellCoord, value: bool) -> bool {
        let index = self.index(cell);
        let bit = 1_u64 << (index % 64);
        let word = &mut self.structural_words[index / 64];
        let previous = *word & bit != 0;
        if value {
            assert!(
                self.owners[index].is_some(),
                "structural cell has no occupant"
            );
            *word |= bit;
        } else {
            *word &= !bit;
        }
        if previous != value {
            if value {
                self.structural_count += 1;
            } else {
                self.structural_count -= 1;
            }
        }
        previous != value
    }
    fn index(&self, cell: CellCoord) -> usize {
        self.bounds
            .and_then(|b| b.index(cell))
            .expect("occupied cell within map bounds")
            .as_usize()
    }
    pub(super) fn insert(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert!(
            self.owners[index].is_none() && self.shared.get(index as u32).is_none(),
            "cell already occupied"
        );
        self.owners[index] = Some(entity);
    }
    pub(super) fn mark_footprint(&mut self, cell: CellCoord, entity: SlotHandle, passable: bool) {
        let index = self.index(cell);
        if passable {
            self.passages.insert(index as u32, entity);
        } else {
            assert_eq!(self.owners[index], Some(entity), "footprint owner mismatch");
        }
        let bit = 1_u64 << (index % 64);
        assert_eq!(
            self.footprint_words[index / 64] & bit,
            0,
            "duplicate footprint cell"
        );
        self.footprint_words[index / 64] |= bit;
        self.footprint_count += 1;
    }
    pub(super) fn remove(&mut self, cell: CellCoord, entity: SlotHandle) {
        let index = self.index(cell);
        assert_eq!(self.owners[index], Some(entity), "occupancy owner mismatch");
        self.owners[index] = None;
        let bit = 1_u64 << (index % 64);
        if self.structural_words[index / 64] & bit != 0 {
            self.structural_words[index / 64] &= !bit;
            self.structural_count -= 1;
        }
        if self.footprint_words[index / 64] & bit != 0 && self.passages.get(index as u32).is_none()
        {
            self.clear_footprint(index);
        }
    }
    pub(super) fn release_passage(&mut self, cell: CellCoord, entity: SlotHandle) -> bool {
        let index = self.index(cell);
        if self.passages.get(index as u32) != Some(&entity) {
            return false;
        }
        self.passages.remove(index as u32);
        self.clear_footprint(index);
        true
    }
    fn clear_footprint(&mut self, index: usize) {
        let bit = 1_u64 << (index % 64);
        if self.footprint_words[index / 64] & bit != 0 {
            self.footprint_words[index / 64] &= !bit;
            self.footprint_count -= 1;
        }
    }

    pub(super) fn has_footprints(&self) -> bool {
        self.footprint_count != 0
    }

    /// Visit only actual multi-cell footprint occupancy in the clipped rectangle.
    pub(super) fn visit_footprints(
        &self,
        first: CellCoord,
        last: CellCoord,
        budget: &mut usize,
        mut visit: impl FnMut(CellCoord, SlotHandle, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let Some(bounds) = self.bounds.filter(|_| self.has_footprints()) else {
            return Ok(());
        };
        for y in first.y..=last.y {
            let start = bounds
                .index(CellCoord { x: first.x, y })
                .ok_or(())?
                .as_usize();
            let end = bounds
                .index(CellCoord { x: last.x, y })
                .ok_or(())?
                .as_usize();
            for word in start / 64..=end / 64 {
                crate::spatial::spend(budget)?;
                let low = if word == start / 64 { start % 64 } else { 0 };
                let high = if word == end / 64 { end % 64 } else { 63 };
                let mut bits =
                    self.footprint_words[word] & (u64::MAX << low) & (u64::MAX >> (63 - high));
                while bits != 0 {
                    crate::spatial::spend(budget)?;
                    let index = word * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let x = i64::from(bounds.min().x) + (index % bounds.width()) as i64;
                    let entity = self
                        .passages
                        .get(index as u32)
                        .copied()
                        .or(self.owners[index])
                        .expect("occupancy bit and owner stay synchronized");
                    visit(CellCoord { x: x as i32, y }, entity, budget)?;
                }
            }
        }
        Ok(())
    }
}
