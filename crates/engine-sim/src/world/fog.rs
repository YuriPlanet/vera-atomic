// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional map-bounded visibility, updated only by sight changes and expiries.
use crate::{CellCoord, HouseId, Sim, hash::Fnv};
use engine_map::CellBounds;
use engine_schema::FogMode;
use std::{cmp::Reverse, collections::BinaryHeap};
#[cfg(test)]
mod tests;

const MAX_RADIUS: u16 = 64;
const MAX_TIMED: usize = 32_768;
const MAX_PENDING_EXPIRY_WORK: usize = 262_144;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FogCell {
    Unexplored,
    Fog,
    Visible,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FogOp {
    pub house_mask: u32,
    pub center: CellCoord,
    pub radius: u16,
    pub duration: u32,
    pub reveal: bool,
    pub full_map: bool,
}

pub(crate) struct PreparedFog(Vec<FogOp>);

type Expiry = Reverse<(u64, u32, i32, i32, u16)>;
#[derive(Default)]
struct Edge {
    removed: Vec<(i16, i16)>,
    added: Vec<(i16, i16)>,
}

pub(crate) struct FogState {
    bounds: CellBounds,
    houses: usize,
    explored: Vec<u32>,
    visible: Vec<u32>,
    counts: Vec<u16>,
    offsets: Vec<Option<Vec<(i16, i16)>>>,
    edges: Vec<[Option<Edge>; 8]>,
    timers: BinaryHeap<Expiry>,
    expiry_work: usize,
    allied_masks: [u32; 32],
    // A transient observation callback; never part of state hashes or saves.
    pub(crate) probe: Option<fn(crate::FogOperation, bool)>,
}

impl FogState {
    pub(crate) fn new(bounds: CellBounds, houses: usize, mode: FogMode) -> Option<Self> {
        let len = bounds.len();
        let count_len = len.checked_mul(houses)?;
        let mut explored = Vec::new();
        let mut visible = Vec::new();
        let mut counts = Vec::new();
        explored.try_reserve_exact(len).ok()?;
        visible.try_reserve_exact(len).ok()?;
        counts.try_reserve_exact(count_len).ok()?;
        let all = if houses == 32 {
            u32::MAX
        } else {
            (1_u32 << houses) - 1
        };
        explored.resize(len, if mode == FogMode::FogOnly { all } else { 0 });
        visible.resize(len, 0);
        counts.resize(count_len, 0);
        Some(Self {
            bounds,
            houses,
            explored,
            visible,
            counts,
            offsets: vec![None; usize::from(MAX_RADIUS) + 1],
            edges: (0..=MAX_RADIUS)
                .map(|_| std::array::from_fn(|_| None))
                .collect(),
            timers: BinaryHeap::new(),
            expiry_work: 0,
            allied_masks: [0; 32],
            probe: None,
        })
    }

    fn ensure_offsets(&mut self, radius: u16) {
        self.offsets[usize::from(radius)].get_or_insert_with(|| {
            let r = i32::from(radius);
            let mut points = Vec::new();
            for y in -r..=r {
                for x in -r..=r {
                    if x * x + y * y <= r * r {
                        points.push((x as i16, y as i16));
                    }
                }
            }
            points
        });
    }

    fn change(&mut self, house: u32, center: CellCoord, radius: u16, delta: i8, explore: bool) {
        self.ensure_offsets(radius);
        let count = self.offsets[usize::from(radius)].as_ref().unwrap().len();
        for point in 0..count {
            let (dx, dy) = self.offsets[usize::from(radius)].as_ref().unwrap()[point];
            let Some(x) = center.x.checked_add(i32::from(dx)) else {
                continue;
            };
            let Some(y) = center.y.checked_add(i32::from(dy)) else {
                continue;
            };
            self.change_cell(house, CellCoord { x, y }, delta, explore);
        }
    }

    fn change_cell(&mut self, house: u32, cell: CellCoord, delta: i8, explore: bool) {
        let Some(index) = self.bounds.index(cell).map(|i| i.as_usize()) else {
            return;
        };
        let bit = 1_u32 << house;
        if explore {
            self.explored[index] |= bit;
        }
        if delta == 0 {
            return;
        }
        let count = &mut self.counts[index * self.houses + house as usize];
        if delta > 0 {
            *count = count.checked_add(1).expect("bounded sight contributions");
        } else {
            *count = count.checked_sub(1).expect("balanced sight contributions");
        }
        if *count == 0 {
            self.visible[index] &= !bit;
        } else {
            self.visible[index] |= bit;
        }
    }

    fn move_sight(&mut self, house: u32, old: CellCoord, new: CellCoord, radius: u16) {
        let dx = i64::from(new.x) - i64::from(old.x);
        let dy = i64::from(new.y) - i64::from(old.y);
        if dx.abs() > 1 || dy.abs() > 1 {
            self.change(house, old, radius, -1, false);
            self.change(house, new, radius, 1, true);
            return;
        }
        if dx == 0 && dy == 0 {
            return;
        }
        let key = ((dy + 1) * 3 + dx + 1) as usize;
        let key = if key > 4 { key - 1 } else { key };
        self.ensure_offsets(radius);
        let r = i32::from(radius);
        if self.edges[usize::from(radius)][key].is_none() {
            let mut edge = Edge::default();
            for &(x, y) in self.offsets[usize::from(radius)].as_ref().unwrap() {
                let (x, y) = (i32::from(x), i32::from(y));
                let (dx, dy) = (dx as i32, dy as i32);
                if (x - dx).pow(2) + (y - dy).pow(2) > r * r {
                    edge.removed.push((x as i16, y as i16));
                }
                if (x + dx).pow(2) + (y + dy).pow(2) > r * r {
                    edge.added.push((x as i16, y as i16));
                }
            }
            self.edges[usize::from(radius)][key] = Some(edge);
        }
        for add in [false, true] {
            let len = {
                let edge = self.edges[usize::from(radius)][key].as_ref().unwrap();
                if add {
                    edge.added.len()
                } else {
                    edge.removed.len()
                }
            };
            for i in 0..len {
                let edge = self.edges[usize::from(radius)][key].as_ref().unwrap();
                let (x, y) = if add { edge.added[i] } else { edge.removed[i] };
                let base = if add { new } else { old };
                if let (Some(x), Some(y)) = (
                    base.x.checked_add(i32::from(x)),
                    base.y.checked_add(i32::from(y)),
                ) {
                    self.change_cell(house, CellCoord { x, y }, if add { 1 } else { -1 }, add);
                }
            }
        }
    }

    fn shroud(&mut self, mask: u32, center: CellCoord, radius: u16) {
        self.ensure_offsets(radius);
        for &(dx, dy) in self.offsets[usize::from(radius)].as_ref().unwrap() {
            let (Some(x), Some(y)) = (
                center.x.checked_add(i32::from(dx)),
                center.y.checked_add(i32::from(dy)),
            ) else {
                continue;
            };
            if let Some(index) = self.bounds.index(CellCoord { x, y }) {
                self.explored[index.as_usize()] &= !mask;
            }
        }
    }

    pub(crate) fn expire(&mut self, frame: u64) {
        while self
            .timers
            .peek()
            .is_some_and(|Reverse((end, ..))| *end <= frame)
        {
            let Reverse((_, house, x, y, radius)) = self.timers.pop().unwrap();
            let side = usize::from(radius) * 2 + 1;
            self.expiry_work -= side * side;
            self.change(house, CellCoord { x, y }, radius, -1, false);
        }
    }

    pub(crate) fn refresh_alliances(&mut self, setups: &[crate::HouseSetup]) {
        self.allied_masks = [0; 32];
        for (i, own) in setups.iter().enumerate() {
            self.allied_masks[i] = setups.iter().enumerate().fold(0, |mask, (j, other)| {
                mask | if own.alliance == other.alliance {
                    1_u32 << j
                } else {
                    0
                }
            });
        }
    }

    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u64(self.explored.len() as u64);
        for &mask in &self.explored {
            h.u32(mask);
        }
        for &mask in &self.visible {
            h.u32(mask);
        }
        h.u64(self.counts.len() as u64);
        for &count in &self.counts {
            h.u16(count);
        }
        let timers = self.timers.clone().into_sorted_vec();
        h.u64(self.expiry_work as u64);
        h.u64(timers.len() as u64);
        for Reverse((end, house, x, y, radius)) in timers {
            h.u64(end);
            h.u32(house);
            h.u32(x as u32);
            h.u32(y as u32);
            h.u32(u32::from(radius));
        }
    }
}

impl Sim {
    pub fn fog_mode(&self) -> Option<FogMode> {
        self.fog.as_ref().map(|_| self.rules.fog_of_war().mode)
    }
    pub fn fog_allied_mask(&self, observer: HouseId) -> Option<u32> {
        self.house_setup.get(observer.0 as usize)?;
        if !self.rules.fog_of_war().share_alliance_vision {
            return Some(1 << observer.0);
        }
        self.allied_houses_mask(observer)
    }
    pub fn allied_houses_mask(&self, observer: HouseId) -> Option<u32> {
        let own = self.house_setup.get(observer.0 as usize)?;
        if let Some(fog) = &self.fog {
            return Some(fog.allied_masks[observer.0 as usize]);
        }
        Some(
            self.house_setup
                .iter()
                .enumerate()
                .fold(0, |mask, (i, house)| {
                    mask | if house.alliance == own.alliance {
                        1_u32 << i
                    } else {
                        0
                    }
                }),
        )
    }
    pub(crate) fn fog_refresh_alliances(&mut self) {
        if let Some(fog) = &mut self.fog {
            fog.refresh_alliances(&self.house_setup);
        }
    }
    pub fn fog_cell_with_mask(&self, mask: u32, cell: CellCoord) -> FogCell {
        let Some(fog) = &self.fog else {
            return FogCell::Visible;
        };
        let Some(index) = fog.bounds.index(cell).map(|i| i.as_usize()) else {
            return FogCell::Unexplored;
        };
        if fog.visible[index] & mask != 0 {
            FogCell::Visible
        } else if fog.explored[index] & mask != 0 {
            FogCell::Fog
        } else {
            FogCell::Unexplored
        }
    }
    pub fn fog_at(&self, observer: HouseId, cell: CellCoord) -> Option<FogCell> {
        self.fog_allied_mask(observer)
            .map(|mask| self.fog_cell_with_mask(mask, cell))
    }
    pub(crate) fn fog_sight(
        &mut self,
        house: HouseId,
        template: crate::TemplateId,
        cell: CellCoord,
        add: bool,
    ) {
        let Some(fog) = &mut self.fog else {
            return;
        };
        let radius = self.rules.templates()[template.0 as usize].vision_radius;
        if radius != 0 {
            if let Some(probe) = fog.probe {
                probe(crate::FogOperation::Sight, true);
            }
            fog.change(house.0, cell, radius, if add { 1 } else { -1 }, add);
            if let Some(probe) = fog.probe {
                probe(crate::FogOperation::Sight, false);
            }
        }
    }
    pub(crate) fn fog_move_sight(
        &mut self,
        house: HouseId,
        template: crate::TemplateId,
        old: CellCoord,
        new: CellCoord,
    ) {
        let Some(fog) = &mut self.fog else {
            return;
        };
        let radius = self.rules.templates()[template.0 as usize].vision_radius;
        if radius != 0 {
            if let Some(probe) = fog.probe {
                probe(crate::FogOperation::MoveSight, true);
            }
            fog.move_sight(house.0, old, new, radius);
            if let Some(probe) = fog.probe {
                probe(crate::FogOperation::MoveSight, false);
            }
        }
    }
    pub(crate) fn fog_prepare(&self, ops: &[FogOp], budget: &mut usize) -> Result<PreparedFog, ()> {
        let Some(fog) = &self.fog else {
            return Ok(PreparedFog(Vec::new()));
        };
        let valid_mask = if fog.houses == 32 {
            u32::MAX
        } else {
            (1_u32 << fog.houses) - 1
        };
        let mut timers = fog.timers.len();
        let mut expiry_work = fog.expiry_work;
        let mut work = 0_usize;
        for op in ops {
            if op.radius > MAX_RADIUS || op.house_mask & !valid_mask != 0 {
                return Err(());
            }
            if op.full_map {
                // Bulk bitmap pass, charged by 64-byte cache line.
                work = work
                    .checked_add(fog.explored.len().div_ceil(16))
                    .ok_or(())?;
                continue;
            }
            if op.reveal && op.duration != 0 {
                self.frame.checked_add(u64::from(op.duration)).ok_or(())?;
                timers = timers
                    .checked_add(op.house_mask.count_ones() as usize)
                    .ok_or(())?;
                let side = usize::from(op.radius) * 2 + 1;
                expiry_work = expiry_work
                    .checked_add(side * side * op.house_mask.count_ones() as usize)
                    .ok_or(())?;
            }
            let side = usize::from(op.radius) * 2 + 1;
            let passes = if op.reveal {
                op.house_mask.count_ones() as usize
            } else {
                usize::from(op.house_mask != 0)
            };
            work = work.checked_add(side * side * passes).ok_or(())?;
        }
        if timers > MAX_TIMED || expiry_work > MAX_PENDING_EXPIRY_WORK || work > *budget {
            return Err(());
        }
        *budget -= work;
        Ok(PreparedFog(ops.to_vec()))
    }
    pub(crate) fn fog_commit(&mut self, prepared: PreparedFog) {
        let Some(fog) = &mut self.fog else {
            return;
        };
        let probe = fog.probe.filter(|_| !prepared.0.is_empty());
        if let Some(probe) = probe {
            probe(crate::FogOperation::Commit, true);
        }
        for op in prepared
            .0
            .iter()
            .filter(|op| !op.reveal && op.house_mask != 0)
        {
            fog.shroud(op.house_mask, op.center, op.radius);
        }
        for op in prepared.0.iter().filter(|op| op.reveal) {
            if op.full_map {
                for bits in &mut fog.explored {
                    *bits |= op.house_mask;
                }
                continue;
            }
            for house in 0..fog.houses as u32 {
                if op.house_mask & (1 << house) == 0 {
                    continue;
                }
                fog.change(
                    house,
                    op.center,
                    op.radius,
                    i8::from(op.duration != 0),
                    true,
                );
                if op.duration != 0 {
                    let side = usize::from(op.radius) * 2 + 1;
                    fog.expiry_work += side * side;
                    fog.timers.push(Reverse((
                        self.frame + u64::from(op.duration),
                        house,
                        op.center.x,
                        op.center.y,
                        op.radius,
                    )));
                }
            }
        }
        if let Some(probe) = probe {
            probe(crate::FogOperation::Commit, false);
        }
    }
}
