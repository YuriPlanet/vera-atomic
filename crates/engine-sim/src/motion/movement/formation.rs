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
    waiting: Vec<usize>,
    assigned: [Vec<usize>; FORMATION_CLASSES],
}

struct FormationMatcher {
    groups: Vec<FormationGroup>,
    preassigned: bool,
    free: [Vec<CellCoord>; FORMATION_CLASSES],
    blocked: [bool; FORMATION_CLASSES],
    destinations: Vec<Option<CellCoord>>,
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
        let group_index = self
            .groups
            .binary_search_by_key(&(mask.count_ones(), mask, layout), |group| {
                (group.mask.count_ones(), group.mask, group.layout)
            })
            .expect("known actor group");
        let group = &mut self.groups[group_index];
        group.assigned[class].push(actor);
        self.destinations[actor] = Some(cell);
        self.preassigned = true;
        self.remaining -= 1;
        self.remaining_by_layout[group.layout] -= 1;
    }

    fn new(
        masks: &[u32],
        layouts: &[usize],
        destinations: Vec<Option<CellCoord>>,
        map: &StaticMap,
    ) -> Self {
        let mut distinct: Vec<_> = masks.iter().copied().zip(layouts.iter().copied()).collect();
        distinct.sort_unstable_by_key(|(mask, layout)| (mask.count_ones(), *mask, *layout));
        distinct.dedup();
        let mut groups: Vec<_> = distinct
            .iter()
            .map(|&(mask, layout)| FormationGroup {
                mask,
                layout,
                waiting: Vec::new(),
                assigned: std::array::from_fn(|_| Vec::new()),
            })
            .collect();
        let mut remaining = 0;
        let mut remaining_by_layout = [0; 3];
        for (actor, ((&mask, &layout), destination)) in
            masks.iter().zip(layouts).zip(&destinations).enumerate()
        {
            let group = distinct
                .binary_search_by_key(&(mask.count_ones(), mask, layout), |(mask, layout)| {
                    (mask.count_ones(), *mask, *layout)
                })
                .expect("known mask");
            if let Some(cell) = destination {
                let land =
                    usize::from(map.cell(*cell).expect("assigned cell").land_type) + layout * 9;
                groups[group].assigned[land].push(actor);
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
            free: std::array::from_fn(|_| Vec::new()),
            blocked: [false; FORMATION_CLASSES],
            destinations,
            remaining,
            remaining_by_layout,
        }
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
        let mut queue = [0_usize; FORMATION_CLASSES];
        let mut parent = [None; FORMATION_CLASSES];
        let mut seen = [false; FORMATION_CLASSES];
        queue[0] = root;
        seen[root] = true;
        let (mut head, mut tail) = (0, 1);
        let mut found = None;
        while head < tail && found.is_none() {
            let current = queue[head];
            head += 1;
            for (index, group) in self.groups.iter().enumerate() {
                formation_spend(checked)?;
                if group.mask & (1 << current) != 0 && !group.waiting.is_empty() {
                    found = Some((current, index));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
            for (index, group) in self.groups.iter().enumerate() {
                formation_spend(checked)?;
                if group.mask & (1 << current) == 0 {
                    continue;
                }
                // Assignments never migrate between layouts, so only the
                // nine terrain classes of this group can be predecessors.
                for old in group.layout * 9..(group.layout + 1) * 9 {
                    formation_spend(checked)?;
                    if !seen[old] && !group.assigned[old].is_empty() {
                        seen[old] = true;
                        parent[old] = Some((current, index));
                        queue[tail] = old;
                        tail += 1;
                    }
                }
            }
        }
        let Some((end, waiting_group)) = found else {
            return Ok(false);
        };
        let mut path = [(0_usize, 0_usize, 0_usize); FORMATION_CLASSES];
        let mut length = 0;
        let mut cursor = end;
        while cursor != root {
            let (previous, group) = parent[cursor].expect("augment path");
            path[length] = (previous, cursor, group);
            length += 1;
            cursor = previous;
        }
        let mut free_cell = self.free[root].pop().expect("available cell");
        for &(new, old, group) in path[..length].iter().rev() {
            let actor = self.groups[group].assigned[old]
                .pop()
                .expect("augment assignment");
            free_cell = self.destinations[actor]
                .replace(free_cell)
                .expect("assigned destination");
            self.groups[group].assigned[new].push(actor);
        }
        let actor = self.groups[waiting_group]
            .waiting
            .pop()
            .expect("waiting actor");
        self.destinations[actor] = Some(free_cell);
        self.groups[waiting_group].assigned[end].push(actor);
        self.remaining -= 1;
        self.remaining_by_layout[self.groups[waiting_group].layout] -= 1;
        Ok(true)
    }

    fn offer(&mut self, cell: CellCoord, land: usize, checked: &mut usize) -> Result<(), ()> {
        self.free[land].push(cell);
        loop {
            let mut progress = false;
            for kind in 0..FORMATION_CLASSES {
                if self.blocked[kind] || self.free[kind].is_empty() {
                    continue;
                }
                if self.augment(kind, checked)? {
                    self.blocked = [false; FORMATION_CLASSES];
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
            if !map.cell(cell).is_some_and(|c| {
                c.allows_surface(locomotor.surfaces.0)
                    && locomotor
                        .speed_by_land
                        .get(c.land_type as usize)
                        .is_some_and(|speed| *speed > 0)
            }) {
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
