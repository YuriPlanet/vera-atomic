// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic formation destination assignment.

mod blocked;
mod orders;

use super::*;
use crate::search::{FORMATION_LIMIT, formation_candidates};

// Match terrain and slot layout classes, without constructing a map-wide graph.
const FORMATION_CLASSES: usize = 27;
struct FormationGroup {
    mask: u32,
    layout: usize,
    nav_clearance: u8,
    waiting: Vec<usize>,
    assigned: Vec<(usize, Vec<usize>)>,
}

impl FormationGroup {
    fn assign(&mut self, class: usize, actor: usize) -> usize {
        match self.assigned.binary_search_by_key(&class, |entry| entry.0) {
            Ok(index) => {
                let bucket = &mut self.assigned[index].1;
                let slot = bucket.len();
                bucket.push(actor);
                slot
            }
            Err(index) => {
                self.assigned.insert(index, (class, vec![actor]));
                0
            }
        }
    }

    fn unassign(&mut self, class: usize, slot: usize, actor: usize) -> Option<usize> {
        let index = self
            .assigned
            .binary_search_by_key(&class, |entry| entry.0)
            .expect("assigned class");
        let bucket = &mut self.assigned[index].1;
        assert_eq!(bucket.swap_remove(slot), actor, "augment assignment");
        let displaced = bucket.get(slot).copied();
        if bucket.is_empty() {
            self.assigned.remove(index);
        }
        displaced
    }
}

struct FormationMatcher {
    groups: Vec<FormationGroup>,
    preassigned: bool,
    free: Vec<Vec<CellCoord>>,
    blocked: Vec<bool>,
    offered: Vec<usize>,
    clearances: Vec<u8>,
    actor_clearances: Vec<u8>,
    minimum: [u8; FORMATION_CLASSES],
    destinations: Vec<Option<CellCoord>>,
    classes: Vec<Option<usize>>,
    assigned_slots: Vec<Option<usize>>,
    remaining: usize,
    remaining_by_layout: [usize; 3],
}

fn formation_spend(checked: &mut usize) -> Result<(), ()> {
    if *checked >= FORMATION_LIMIT {
        return Err(());
    }
    *checked += 1;
    Ok(())
}

fn formation_snapshot<'a>(
    sim: &Sim,
    snapshots: &'a mut DenseSparseSet<CellSnapshot>,
    members: &[SlotHandle],
    cell: CellCoord,
) -> &'a mut CellSnapshot {
    let index = sim
        .map
        .as_ref()
        .and_then(|map| map.bounds())
        .and_then(|bounds| bounds.index(cell))
        .expect("formation cell is in bounds")
        .as_usize() as u32;
    if snapshots.get(index).is_none() {
        let mut snapshot = sim.movement.cell_snapshot(cell);
        for owner in sim.movement.occupants(cell).into_iter().flatten() {
            if members.binary_search(&owner).is_ok() {
                snapshot.exclude(owner);
            }
        }
        snapshots.insert(index, snapshot);
    }
    snapshots.get_mut(index).expect("snapshot inserted")
}

fn layout_class(access: GroundAccess) -> usize {
    match access.slots {
        engine_schema::SubCellSlots::One => 0,
        engine_schema::SubCellSlots::Three => 1,
        engine_schema::SubCellSlots::Five => 2,
    }
}

fn claim_formation_slot(snapshot: &mut CellSnapshot, access: GroundAccess) -> bool {
    snapshot
        .select(access, None)
        .is_some_and(|slot| snapshot.claim(access, slot))
}

impl FormationMatcher {
    fn preassign(&mut self, actor: usize, class: usize, cell: CellCoord, mask: u32, layout: usize) {
        let clearance = self.actor_clearances[actor];
        let group_index = self
            .groups
            .binary_search_by_key(&(mask.count_ones(), mask, layout, clearance), |group| {
                (
                    group.mask.count_ones(),
                    group.mask,
                    group.layout,
                    group.nav_clearance,
                )
            })
            .expect("known actor group");
        let group = &mut self.groups[group_index];
        self.classes[actor] = Some(class);
        self.assigned_slots[actor] = Some(group.assign(class, actor));
        self.destinations[actor] = Some(cell);
        self.preassigned = true;
        self.remaining -= 1;
        self.remaining_by_layout[group.layout] -= 1;
    }

    fn new(
        masks: &[u32],
        layouts: &[usize],
        clearances: &[u8],
        destinations: Vec<Option<CellCoord>>,
        map: &StaticMap,
    ) -> Self {
        let mut levels = clearances.to_vec();
        levels.sort_unstable();
        levels.dedup();
        let count = FORMATION_CLASSES * levels.len();
        let mut minimum = [u8::MAX; FORMATION_CLASSES];
        for (&mask, &clearance) in masks.iter().zip(clearances) {
            for (class, value) in minimum.iter_mut().enumerate() {
                if mask & (1 << class) != 0 {
                    *value = (*value).min(clearance);
                }
            }
        }
        let mut distinct: Vec<_> = masks
            .iter()
            .copied()
            .zip(layouts.iter().copied())
            .zip(clearances.iter().copied())
            .map(|((mask, layout), clearance)| (mask, layout, clearance))
            .collect();
        distinct.sort_unstable_by_key(|(mask, layout, clearance)| {
            (mask.count_ones(), *mask, *layout, *clearance)
        });
        distinct.dedup();
        let mut groups: Vec<_> = distinct
            .iter()
            .map(|&(mask, layout, nav_clearance)| FormationGroup {
                mask,
                layout,
                nav_clearance,
                waiting: Vec::new(),
                assigned: Vec::new(),
            })
            .collect();
        let mut remaining = 0;
        let mut remaining_by_layout = [0; 3];
        let mut classes = vec![None; destinations.len()];
        let mut assigned_slots = vec![None; destinations.len()];
        for (actor, (((&mask, &layout), &clearance), destination)) in masks
            .iter()
            .zip(layouts)
            .zip(clearances)
            .zip(&destinations)
            .enumerate()
        {
            let group = distinct
                .binary_search_by_key(
                    &(mask.count_ones(), mask, layout, clearance),
                    |(mask, layout, clearance)| (mask.count_ones(), *mask, *layout, *clearance),
                )
                .expect("known profile");
            if let Some(cell) = destination {
                let land =
                    usize::from(map.cell(*cell).expect("assigned cell").land_type) + layout * 9;
                let class = Self::class_for(&levels, map, *cell, land);
                classes[actor] = Some(class);
                assigned_slots[actor] = Some(groups[group].assign(class, actor));
            } else {
                groups[group].waiting.push(actor);
                remaining += 1;
                remaining_by_layout[layout] += 1;
            }
        }
        for group in &mut groups {
            group.waiting.reverse();
        }
        Self {
            groups,
            preassigned: false,
            free: vec![Vec::new(); count],
            blocked: vec![false; count],
            offered: Vec::new(),
            clearances: levels,
            actor_clearances: clearances.to_vec(),
            minimum,
            destinations,
            classes,
            assigned_slots,
            remaining,
            remaining_by_layout,
        }
    }

    fn class_for(levels: &[u8], map: &StaticMap, cell: CellCoord, terrain_class: usize) -> usize {
        let rank = if levels.len() == 1 && levels[0] == 1 {
            0
        } else {
            let value = map.clearance(engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            });
            let Some(rank) = levels
                .partition_point(|&level| level <= value)
                .checked_sub(1)
            else {
                return usize::MAX;
            };
            rank
        };
        terrain_class * levels.len() + rank
    }

    fn class(&self, map: &StaticMap, cell: CellCoord, terrain_class: usize) -> usize {
        Self::class_for(&self.clearances, map, cell, terrain_class)
    }

    fn accepts(&self, class: usize) -> bool {
        class != usize::MAX
            && self.clearances[class % self.clearances.len()]
                >= self.minimum[class / self.clearances.len()]
    }

    fn compatible(&self, group: &FormationGroup, class: usize) -> bool {
        group.mask & (1 << (class / self.clearances.len())) != 0
            && self.clearances[class % self.clearances.len()] >= group.nav_clearance
    }

    fn augment(&mut self, root: usize, checked: &mut usize) -> Result<bool, ()> {
        if self.preassigned {
            for group in &mut self.groups {
                while group
                    .waiting
                    .last()
                    .is_some_and(|&actor| self.destinations[actor].is_some())
                {
                    group.waiting.pop();
                }
            }
        }
        let mut queue = vec![0_usize; self.free.len()];
        let mut parent = vec![None; self.free.len()];
        let mut seen = vec![false; self.free.len()];
        queue[0] = root;
        seen[root] = true;
        let (mut head, mut tail) = (0, 1);
        let mut found = None;
        while head < tail && found.is_none() {
            let current = queue[head];
            head += 1;
            for (index, group) in self.groups.iter().enumerate() {
                formation_spend(checked)?;
                if self.compatible(group, current) && !group.waiting.is_empty() {
                    found = Some((current, index));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
            for (index, group) in self.groups.iter().enumerate() {
                formation_spend(checked)?;
                if !self.compatible(group, current) {
                    continue;
                }
                for (old, actors) in &group.assigned {
                    formation_spend(checked)?;
                    if !seen[*old] {
                        seen[*old] = true;
                        parent[*old] =
                            Some((current, index, *actors.last().expect("nonempty class")));
                        queue[tail] = *old;
                        tail += 1;
                    }
                }
            }
        }
        let Some((end, waiting_group)) = found else {
            return Ok(false);
        };
        let mut path = vec![(0_usize, 0_usize, 0_usize); self.free.len()];
        let mut length = 0;
        let mut cursor = end;
        while cursor != root {
            let (previous, group, actor) = parent[cursor].expect("augment path");
            path[length] = (previous, group, actor);
            length += 1;
            cursor = previous;
        }
        let mut free_cell = self.free[root].pop().expect("available cell");
        for &(new, group, actor) in path[..length].iter().rev() {
            let old = self.classes[actor].replace(new).expect("assigned class");
            let slot = self.assigned_slots[actor].expect("assigned slot");
            if let Some(displaced) = self.groups[group].unassign(old, slot, actor) {
                self.assigned_slots[displaced] = Some(slot);
            }
            free_cell = self.destinations[actor]
                .replace(free_cell)
                .expect("assigned destination");
            self.assigned_slots[actor] = Some(self.groups[group].assign(new, actor));
        }
        let actor = self.groups[waiting_group]
            .waiting
            .pop()
            .expect("waiting actor");
        self.destinations[actor] = Some(free_cell);
        self.classes[actor] = Some(end);
        self.assigned_slots[actor] = Some(self.groups[waiting_group].assign(end, actor));
        self.remaining -= 1;
        self.remaining_by_layout[self.groups[waiting_group].layout] -= 1;
        Ok(true)
    }

    fn offer(&mut self, cell: CellCoord, land: usize, checked: &mut usize) -> Result<(), ()> {
        if let Err(index) = self.offered.binary_search(&land) {
            self.offered.insert(index, land);
        }
        self.free[land].push(cell);
        loop {
            let mut progress = false;
            for index in 0..self.offered.len() {
                formation_spend(checked)?;
                let kind = self.offered[index];
                if self.blocked[kind] || self.free[kind].is_empty() {
                    continue;
                }
                if self.augment(kind, checked)? {
                    self.blocked.fill(false);
                    progress = true;
                    break;
                }
                self.blocked[kind] = true;
            }
            if !progress || self.remaining == 0 {
                break;
            }
        }
        Ok(())
    }
}

impl Sim {
    /// Resolve once against existing occupancy and cells claimed by this bucket.
    pub(crate) fn preflight_single_movement(
        &self,
        entity: SlotHandle,
        target: CellCoord,
        claims: &mut crate::topology::lease::LeaseTransaction<'_>,
        remaining: &mut usize,
    ) -> Result<Option<(CellCoord, Option<CellLease>)>, ()> {
        let Some(map) = self.map.as_ref() else {
            return Ok(None);
        };
        if !self.is_alive_slot(entity)
            || self.entities.surfaces[entity.slot as usize] != 0
            || self
                .entities
                .vector_bodies
                .get(entity.slot)
                .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
            || !self.can_move_topology(entity)
            || !map.cell(target).is_some_and(|cell| !cell.blocked)
        {
            return Ok(None);
        }
        let locomotor_id = self.effective_ground_locomotor(entity).ok().flatten();
        if locomotor_id
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_none_or(|locomotor| !is_ground_mode(locomotor.mode))
            || self
                .movement
                .anchors
                .get(entity.slot as usize)
                .and_then(Option::as_ref)
                .and_then(Anchor::cell)
                .is_none()
        {
            return Ok(None);
        }
        let locomotor = &self.rules.locomotors[locomotor_id.unwrap().0 as usize];
        let nonexclusive = self.nonexclusive_entity(entity);
        let mut available = |cell| {
            if !crate::search::clearance_ok(map, cell, locomotor.nav_clearance)
                || !map.cell(cell).is_some_and(|c| {
                    c.allows_surface(locomotor.surfaces.0)
                        && locomotor
                            .speed_by_land
                            .get(c.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                })
            {
                return None;
            }
            if nonexclusive {
                Some((cell, None))
            } else {
                claims
                    .claim(cell, self.ground_access(entity), None)
                    .map(|lease| (cell, Some(lease)))
            }
        };
        let Some(bounds) = map.bounds() else {
            return Ok(None);
        };
        let mut found = None;
        let mut checked = 0;
        let mut exhausted = false;
        let mut visit = |cell| {
            if *remaining == 0 || checked == FORMATION_LIMIT {
                exhausted = true;
                return false;
            }
            *remaining -= 1;
            checked += 1;
            found = available(cell);
            found.is_none()
        };
        if visit(target) {
            formation_candidates(bounds, target, visit);
        }
        if exhausted { Err(()) } else { Ok(found) }
    }
}
#[cfg(test)]
mod formation_tests;
