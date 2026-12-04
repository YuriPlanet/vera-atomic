// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic formation destination assignment.

use super::*;
use crate::search::{FORMATION_LIMIT, formation_candidates};

// Assign by the nine terrain classes, not by a map-cell bipartite graph.
// An augmenting path contains at most nine terrain classes.
struct FormationGroup {
    mask: u16,
    waiting: Vec<usize>,
    assigned: [Vec<usize>; 9],
}

struct FormationMatcher {
    groups: Vec<FormationGroup>,
    free: [Vec<CellCoord>; 9],
    blocked: [bool; 9],
    destinations: Vec<Option<CellCoord>>,
    remaining: usize,
}

fn formation_spend(checked: &mut usize) -> Result<(), ()> {
    if *checked >= FORMATION_LIMIT {
        return Err(());
    }
    *checked += 1;
    Ok(())
}

impl FormationMatcher {
    fn new(masks: &[u16], destinations: Vec<Option<CellCoord>>, map: &StaticMap) -> Self {
        let mut distinct = masks.to_vec();
        distinct.sort_unstable_by_key(|mask| (mask.count_ones(), *mask));
        distinct.dedup();
        let mut groups: Vec<_> = distinct
            .iter()
            .map(|&mask| FormationGroup {
                mask,
                waiting: Vec::new(),
                assigned: std::array::from_fn(|_| Vec::new()),
            })
            .collect();
        let mut remaining = 0;
        for (actor, (&mask, destination)) in masks.iter().zip(&destinations).enumerate() {
            let group = distinct
                .binary_search_by_key(&(mask.count_ones(), mask), |mask| {
                    (mask.count_ones(), *mask)
                })
                .expect("known mask");
            if let Some(cell) = destination {
                let land = usize::from(map.cell(*cell).expect("assigned cell").land_type);
                groups[group].assigned[land].push(actor);
            } else {
                groups[group].waiting.push(actor);
                remaining += 1;
            }
        }
        for group in &mut groups {
            group.waiting.reverse();
        }
        Self {
            groups,
            free: std::array::from_fn(|_| Vec::new()),
            blocked: [false; 9],
            destinations,
            remaining,
        }
    }

    fn augment(&mut self, root: usize, checked: &mut usize) -> Result<bool, ()> {
        let mut queue = [0_usize; 9];
        let mut parent = [None; 9];
        let mut seen = [false; 9];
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
                for old in 0..9 {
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
        let mut path = [(0_usize, 0_usize, 0_usize); 9];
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
        Ok(true)
    }

    fn offer(&mut self, cell: CellCoord, land: usize, checked: &mut usize) -> Result<(), ()> {
        self.free[land].push(cell);
        loop {
            let mut progress = false;
            for kind in 0..9 {
                if self.blocked[kind] || self.free[kind].is_empty() {
                    continue;
                }
                if self.augment(kind, checked)? {
                    self.blocked = [false; 9];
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
        claims: &[CellCoord],
        remaining: &mut usize,
    ) -> Result<Option<CellCoord>, ()> {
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
                .and_then(|anchor| anchor.cell)
                .is_none()
        {
            return Ok(None);
        }
        let locomotor = &self.rules.locomotors[locomotor_id.unwrap().0 as usize];
        let nonexclusive = self.nonexclusive_entity(entity);
        let available = |cell| {
            (nonexclusive || claims.binary_search(&cell).is_err())
                && map.cell(cell).is_some_and(|c| {
                    c.allows_surface(locomotor.surfaces.0)
                        && locomotor
                            .speed_by_land
                            .get(c.land_type as usize)
                            .is_some_and(|speed| *speed > 0)
                })
                && (nonexclusive
                    || self
                        .movement
                        .occupancy
                        .owner(cell)
                        .is_none_or(|owner| owner == entity))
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
            if available(cell) {
                found = Some(cell);
            }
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
            && self.actual_ground_occupant(points[0]).is_some()
        {
            let mut remaining = FORMATION_LIMIT;
            let candidate = self.contact_candidate_fresh(source[0], points[0], &mut remaining);
            contact_checks = FORMATION_LIMIT - remaining;
            match candidate {
                Ok(target) => target.map(|target| (points[0], target)),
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
                .cell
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
        let occupancy = &self.movement.occupancy;
        let nonexclusive: Vec<_> = members
            .iter()
            .map(|&entity| self.nonexclusive_entity(entity))
            .collect();
        let masks: Vec<u16> = source
            .iter()
            .map(|entity| {
                let id = profiles[members.binary_search(entity).expect("validated actor")];
                let locomotor = &self.rules.locomotors[id.0 as usize];
                (0..9).fold(0_u16, |mask, land| {
                    let surface = if land == 3 { 2 } else { 1 };
                    if locomotor.surfaces.0 & surface != 0 && locomotor.speed_by_land[land] > 0 {
                        mask | (1 << land)
                    } else {
                        mask
                    }
                })
            })
            .collect();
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
            }) && (nonexclusive[index]
                || occupancy.owner(cell).is_none_or(|owner| {
                    members.binary_search(&owner).is_ok() || direct_contact == Some((cell, owner))
                }))
        };
        self.movement.picked.resize(bounds.len(), 0);
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for &target in points {
            if self.movement.pick_stamp == u32::MAX {
                self.movement.picked.fill(0);
                self.movement.pick_stamp = 0;
            }
            self.movement.pick_stamp += 1;
            let stamp = self.movement.pick_stamp;
            let picked = &mut self.movement.picked;
            let mut destinations = vec![None; source.len()];
            let mut checked = contact_checks;
            let mut exhausted = false;
            for (i, cell) in cells.iter().enumerate() {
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
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        break;
                    }
                    if picked[index.as_usize()] != stamp && available(source[i], destination) {
                        picked[index.as_usize()] = stamp;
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
                let mut matcher = FormationMatcher::new(&masks, destinations, map);
                formation_candidates(bounds, target, |cell| {
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        return false;
                    }
                    let index = bounds.index(cell).expect("local candidate is inside grid");
                    if picked[index.as_usize()] == stamp {
                        return true;
                    }
                    let Some(terrain) = map.cell(cell) else {
                        return true;
                    };
                    let land = usize::from(terrain.land_type);
                    if terrain.blocked
                        || land >= 9
                        || occupancy
                            .owner(cell)
                            .is_some_and(|owner| members.binary_search(&owner).is_err())
                    {
                        return true;
                    }
                    picked[index.as_usize()] = stamp;
                    if matcher.offer(cell, land, &mut checked).is_err() {
                        exhausted = true;
                        return false;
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
