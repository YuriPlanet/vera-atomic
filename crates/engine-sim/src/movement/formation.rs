// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic formation destination assignment.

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
            free: std::array::from_fn(|_| Vec::new()),
            blocked: [false; FORMATION_CLASSES],
            destinations,
            remaining,
            remaining_by_layout,
        }
    }

    fn augment(&mut self, root: usize, checked: &mut usize) -> Result<bool, ()> {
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
    pub(super) fn issue_movement_kind(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
    ) -> bool {
        let Some(map) = self.map.as_ref() else {
            self.reject_move();
            return false;
        };
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || points
                .iter()
                .any(|&p| !map.cell(p).is_some_and(|c| !c.blocked))
        {
            self.reject_move();
            return false;
        }
        let mut source = entities.to_vec();
        source.sort_unstable();
        if source.windows(2).any(|w| w[0] == w[1])
            || source.iter().any(|&e| {
                if !self.movement_actor_valid(house, e) {
                    return true;
                }
                let queued = self.movement.units.get(e.slot).map_or(0, |unit| {
                    unit.orders
                        .iter()
                        .filter(|o| {
                            matches!(
                                o.kind,
                                OrderKind::Move
                                    | OrderKind::Patrol
                                    | OrderKind::AttackMove
                                    | OrderKind::Guard
                            )
                        })
                        .map(|o| o.points.len())
                        .sum::<usize>()
                });
                append && queued + points.len() > MAX_WAYPOINTS
            })
        {
            self.reject_move();
            return false;
        }
        let members = source.clone();
        // A single explicit Move may aim at an eligible occupant. The normal
        // contact transaction still decides whether that cell can be entered.
        let mut contact_checks = 0;
        let direct_contact = if source.len() == 1
            && points.len() == 1
            && kind == OrderKind::Move
            && self
                .actual_ground_occupants(points[0])
                .iter()
                .any(Option::is_some)
        {
            let mut remaining = FORMATION_LIMIT;
            let candidate = self.contact_candidates_fresh(source[0], points[0], &mut remaining);
            contact_checks = FORMATION_LIMIT - remaining;
            match candidate {
                Ok(targets) => targets.map(|_| points[0]),
                Err(()) => {
                    self.movement.work.candidate_checks += contact_checks;
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: None,
                        kind: MovementDiagnosticKind::FormationBudget,
                    });
                    return false;
                }
            }
        } else {
            None
        };
        let profiles: Vec<_> = members
            .iter()
            .map(|&entity| {
                self.effective_ground_locomotor(entity)
                    .ok()
                    .flatten()
                    .expect("validated actor")
            })
            .collect();
        let source_cell = |entity: SlotHandle| {
            self.movement.anchors[entity.slot as usize]
                .as_ref()
                .expect("validated anchor")
                .cell()
                .expect("validated cell")
        };
        let (sum_x, sum_y) = source.iter().fold((0_i128, 0_i128), |(x, y), &entity| {
            let cell = source_cell(entity);
            (x + i128::from(cell.x), y + i128::from(cell.y))
        });
        let count = source.len() as i128;
        let &anchor_entity = source
            .iter()
            .min_by_key(|&&entity| {
                let cell = source_cell(entity);
                let dx = i128::from(cell.x) * count - sum_x;
                let dy = i128::from(cell.y) * count - sum_y;
                (dx * dx + dy * dy, cell.y, cell.x, entity)
            })
            .expect("nonempty validated formation");
        let anchor = source_cell(anchor_entity);
        source.sort_unstable_by_key(|&entity| {
            let cell = source_cell(entity);
            let dx = i128::from(cell.x) - i128::from(anchor.x);
            let dy = i128::from(cell.y) - i128::from(anchor.y);
            (dx * dx + dy * dy, cell.y, cell.x, entity)
        });
        let cells: Vec<_> = source.iter().copied().map(source_cell).collect();
        let bounds = map
            .bounds()
            .expect("orders have valid points on a nonempty map");
        let accesses: Vec<_> = source
            .iter()
            .map(|&entity| self.ground_access(entity))
            .collect();
        let nonexclusive: Vec<_> = source
            .iter()
            .map(|&entity| self.nonexclusive_entity(entity))
            .collect();
        let layouts: Vec<_> = accesses.iter().copied().map(layout_class).collect();
        let masks: Vec<u32> = source
            .iter()
            .enumerate()
            .map(|(actor, entity)| {
                let id = profiles[members.binary_search(entity).expect("validated actor")];
                let locomotor = &self.rules.locomotors[id.0 as usize];
                let shift = 9 * layout_class(accesses[actor]);
                (0..9).fold(0_u32, |mask, land| {
                    let surface = if land == 3 { 2 } else { 1 };
                    if locomotor.surfaces.0 & surface != 0 && locomotor.speed_by_land[land] > 0 {
                        mask | (1 << (land + shift))
                    } else {
                        mask
                    }
                })
            })
            .collect();
        let mut layout_access = [None; 3];
        let mut layout_land = [0_u32; 3];
        let mut layout_order = Vec::new();
        for (i, &access) in accesses.iter().enumerate() {
            let layout = layouts[i];
            if layout_access[layout].is_none() {
                layout_access[layout] = Some(access);
                layout_order.push(layout);
            }
            layout_land[layout] |= masks[i];
        }
        let available = |entity: SlotHandle, cell: CellCoord| {
            let index = members.binary_search(&entity).expect("validated actor");
            let id = profiles[index];
            let locomotor = &self.rules.locomotors[id.0 as usize];
            map.cell(cell).is_some_and(|c| {
                c.allows_surface(locomotor.surfaces.0)
                    && locomotor
                        .speed_by_land
                        .get(c.land_type as usize)
                        .is_some_and(|speed| *speed > 0)
            })
        };
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for &target in points {
            let mut snapshots = DenseSparseSet::default();
            let mut any_assigned = DenseSparseSet::<()>::default();
            let mut nonexclusive_assigned = DenseSparseSet::<()>::default();
            let mut destinations = vec![None; source.len()];
            let mut checked = contact_checks;
            let mut exhausted = false;
            // A shared-layout move explicitly aimed at one cell first fills
            // that cell's compatible slots. Whole-cell formations retain the
            // original relative-position preference below.
            for (i, &entity) in source.iter().enumerate() {
                if nonexclusive[i]
                    || accesses[i].slots == engine_schema::SubCellSlots::One
                    || !available(entity, target)
                {
                    continue;
                }
                if formation_spend(&mut checked).is_err() {
                    exhausted = true;
                    break;
                }
                let snapshot = formation_snapshot(self, &mut snapshots, &members, target);
                if claim_formation_slot(snapshot, accesses[i]) {
                    destinations[i] = Some(target);
                    any_assigned.insert(
                        bounds.index(target).expect("valid target").as_usize() as u32,
                        (),
                    );
                }
            }
            for (i, cell) in cells.iter().enumerate() {
                if exhausted || destinations[i].is_some() {
                    continue;
                }
                let dx = i64::from(cell.x) - i64::from(anchor.x);
                let dy = i64::from(cell.y) - i64::from(anchor.y);
                // Preserve relative formation first, then try its radial direction.
                // Unassigned members share the single bounded augmenting search below.
                for (ox, oy) in [(dx, dy), (dx.signum(), dy.signum())] {
                    let x = i64::from(target.x) + ox;
                    let y = i64::from(target.y) + oy;
                    let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) else {
                        continue;
                    };
                    let destination = CellCoord { x, y };
                    let Some(index) = bounds.index(destination) else {
                        continue;
                    };
                    let index = index.as_usize() as u32;
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        break;
                    }
                    if !available(source[i], destination) {
                        continue;
                    }
                    let can_claim = if nonexclusive[i] {
                        if any_assigned.get(index).is_none() {
                            nonexclusive_assigned.insert(index, ());
                            true
                        } else {
                            false
                        }
                    } else if nonexclusive_assigned.get(index).is_some() {
                        false
                    } else if direct_contact == Some(destination) {
                        true
                    } else {
                        let snapshot =
                            formation_snapshot(self, &mut snapshots, &members, destination);
                        claim_formation_slot(snapshot, accesses[i])
                    };
                    if can_claim {
                        any_assigned.insert(index, ());
                        destinations[i] = Some(destination);
                        break;
                    }
                    if dx == dx.signum() && dy == dy.signum() {
                        break;
                    }
                }
                if exhausted {
                    break;
                }
            }
            if !exhausted && destinations.iter().any(Option::is_none) {
                let mut matcher = FormationMatcher::new(&masks, &layouts, destinations, map);
                formation_candidates(bounds, target, |cell| {
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        return false;
                    }
                    let Some(terrain) = map.cell(cell) else {
                        return true;
                    };
                    let land = usize::from(terrain.land_type);
                    if terrain.blocked || land >= 9 {
                        return true;
                    }
                    let index = bounds.index(cell).expect("candidate in bounds").as_usize() as u32;
                    if nonexclusive_assigned.get(index).is_some() {
                        return true;
                    }
                    let snapshot = formation_snapshot(self, &mut snapshots, &members, cell);
                    let mut access = None;
                    for &layout in &layout_order {
                        if formation_spend(&mut checked).is_err() {
                            exhausted = true;
                            return false;
                        }
                        let candidate = layout_access[layout].expect("known layout");
                        if matcher.remaining_by_layout[layout] != 0
                            && layout_land[layout] & (1 << (land + 9 * layout)) != 0
                            && snapshot.select(candidate, None).is_some()
                        {
                            access = Some(candidate);
                            break;
                        }
                    }
                    if let Some(access) = access {
                        let class = land + 9 * layout_class(access);
                        while claim_formation_slot(snapshot, access) {
                            if matcher.offer(cell, class, &mut checked).is_err() {
                                exhausted = true;
                                return false;
                            }
                            if matcher.remaining == 0 {
                                break;
                            }
                        }
                    }
                    matcher.remaining != 0
                });
                destinations = matcher.destinations;
            }
            self.movement.work.candidate_checks += checked;
            if destinations.iter().any(Option::is_none) {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: None,
                    kind: if exhausted {
                        MovementDiagnosticKind::FormationBudget
                    } else {
                        MovementDiagnosticKind::FormationFull
                    },
                });
                return false;
            }
            for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                assigned.push(destination.expect("every actor has a destination"));
            }
        }
        for (entity, destinations) in source.into_iter().zip(assigned) {
            let armed = !self.rules.templates()
                [self.entities.templates[entity.slot as usize].0 as usize]
                .weapon_slots
                .is_empty();
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            self.install_movement_order(entity, destinations, append, entity_kind);
        }
        self.movement.work.orders_accepted += 1;
        true
    }
}
#[cfg(test)]
mod formation_tests {
    use super::*;

    #[test]
    fn augmentation_can_reassign_across_multiple_land_types() {
        let cells: Vec<_> = (0..3)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    engine_map::TerrainCell {
                        land_type: x as u8,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect();
        let map = StaticMap::from_cells(cells).unwrap();
        let cell = |x| CellCoord { x, y: 0 };
        let mut matcher = FormationMatcher::new(
            &[0b011, 0b110, 0b100],
            &[0, 0, 0],
            vec![Some(cell(1)), Some(cell(2)), None],
            &map,
        );
        matcher.offer(cell(0), 0, &mut 0).unwrap();
        assert_eq!(
            matcher.destinations,
            [Some(cell(0)), Some(cell(1)), Some(cell(2))]
        );
        assert_eq!(matcher.remaining, 0);
    }
}
