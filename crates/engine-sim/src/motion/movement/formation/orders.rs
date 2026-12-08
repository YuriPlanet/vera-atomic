// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::motion::movement) fn issue_movement_kind(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
        kind: OrderKind,
    ) -> bool {
        self.issue_movement_kind_with_threat(house, entities, points, (append, kind, None))
    }

    pub(in crate::motion::movement) fn issue_movement_kind_with_threat(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        (append, kind, coefficient): (bool, OrderKind, Option<std::num::NonZeroU32>),
    ) -> bool {
        let mut orders = Vec::with_capacity(entities.len());
        if !self.plan_movement_kind(house, entities, points, (append, kind), &mut orders) {
            return false;
        }
        self.finish_formation_orders(orders, append, coefficient);
        true
    }

    fn plan_movement_kind(
        &mut self,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        (append, kind): (bool, OrderKind),
        planned: &mut Vec<PlannedOrder>,
    ) -> bool {
        let formation_work_before = self.movement.work.candidate_checks;
        let Some(map) = self.map.clone() else {
            self.reject_move();
            return false;
        };
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || points.iter().any(|&p| map.cell(p).is_none())
        {
            self.reject_move();
            return false;
        }
        let mut source = entities.to_vec();
        source.sort_unstable();
        if source.windows(2).any(|w| w[0] == w[1])
            || source.iter().any(|&e| {
                if !self.movement_actor_valid_on_surface(house, e) {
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
        let outside_access = |entity: SlotHandle| {
            self.rules
                .pathfinding
                .outside_playable_tag
                .is_some_and(|tag| self.has_tag_slot(SlotTarget::Entity(entity), tag))
        };
        if map.has_outside_playable_cells()
            && points.iter().any(|&cell| {
                map.is_playable(cell) == Some(false)
                    && source.iter().any(|&entity| {
                        !self.path_cell_playable(
                            entity,
                            engine_map::SurfaceNode {
                                surface: engine_map::SurfaceId(
                                    self.entities.surfaces[entity.slot as usize],
                                ),
                                cell,
                            },
                        )
                    })
            })
        {
            self.reject_move();
            return false;
        }
        let all_outside_access = !map.has_outside_playable_cells()
            || source.iter().all(|&entity| outside_access(entity));
        let mixed_outside_access = map.has_outside_playable_cells()
            && source
                .iter()
                .any(|&entity| outside_access(entity) != outside_access(source[0]));
        if mixed_outside_access
            && source.len() > 1
            && source
                .iter()
                .all(|entity| self.entities.surfaces[entity.slot as usize] == 0)
        {
            let Some(orders) =
                self.plan_layered_formation(&map, &source, points, (append, kind, None))
            else {
                return false;
            };
            planned.extend(orders);
            return true;
        }
        if source.len() == 1 && self.entities.surfaces[source[0].slot as usize] != 0 {
            let entity = source[0];
            let armed = self
                .weapons
                .template_has_weapon(self.entities.templates[entity.slot as usize]);
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            let surface = engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]);
            planned.push(PlannedOrder {
                entity,
                points: points.to_vec(),
                kind: entity_kind,
                surface: Some(surface),
            });
            return true;
        }
        if source.len() > 1
            && source
                .iter()
                .any(|entity| self.entities.surfaces[entity.slot as usize] != 0)
        {
            let (ground, upper): (Vec<_>, Vec<_>) = source
                .iter()
                .copied()
                .partition(|entity| self.entities.surfaces[entity.slot as usize] == 0);
            if !ground.is_empty()
                && !self.plan_movement_kind(house, &ground, points, (append, kind), planned)
            {
                return false;
            }
            if !upper.is_empty() {
                let Some(orders) =
                    self.plan_layered_formation(&map, &upper, points, (append, kind, None))
                else {
                    return false;
                };
                planned.extend(orders);
            }
            return true;
        }
        if source
            .iter()
            .any(|entity| self.entities.surfaces[entity.slot as usize] != 0)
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
            let candidate = self.contact_candidates(source[0], points[0], &mut remaining);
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
        // Check authored targets with the same hard/soft occupancy rules as
        // the path runner, excluding members of this formation.
        let mut target_blocked = vec![vec![false; members.len()]; points.len()];
        let mut target_budget = FORMATION_LIMIT.saturating_sub(contact_checks);
        let mut target_checks = 0;
        for (point_index, &point) in points.iter().enumerate() {
            for (member_index, (&entity, &id)) in members.iter().zip(&profiles).enumerate() {
                let locomotor = &self.rules.locomotors[id.0 as usize];
                let profile = crate::search::SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    corner_mode: self.rules.pathfinding.corner_mode,
                    speed_by_land: &locomotor.speed_by_land,
                    nav_clearance: locomotor.nav_clearance,
                };
                let context = super::super::path_cost::PathCostContext {
                    mover: entity,
                    profile: &profile,
                    nonexclusive: self.nonexclusive_entity(entity),
                    urgency: 0,
                    access: self.ground_access(entity),
                    excluded: &members,
                };
                match self.path_goal_blocked(
                    &context,
                    point,
                    &mut target_budget,
                    &mut target_checks,
                ) {
                    Ok(blocked) => target_blocked[point_index][member_index] = blocked,
                    Err(_) => {
                        self.movement.work.path_cost_checks += target_checks;
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: None,
                            kind: MovementDiagnosticKind::FormationBudget,
                        });
                        return false;
                    }
                }
            }
        }
        self.movement.work.path_cost_checks += target_checks;
        let entry_checks = FORMATION_LIMIT - target_budget;
        if source.len() == 1
            && (target_blocked.iter().any(|blocked| blocked[0])
                || (kind == OrderKind::Move
                    && points.len() == 1
                    && self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Fail))
        {
            let entity = source[0];
            let armed = self
                .weapons
                .template_has_weapon(self.entities.templates[entity.slot as usize]);
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            planned.push(PlannedOrder {
                entity,
                points: points.to_vec(),
                kind: entity_kind,
                surface: map.has_topology().then_some(engine_map::SurfaceId(
                    self.entities.surfaces[entity.slot as usize],
                )),
            });
            return true;
        }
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
        let clearances: Vec<u8> = source
            .iter()
            .map(|entity| {
                let id = profiles[members.binary_search(entity).expect("validated actor")];
                self.rules.locomotors[id.0 as usize].nav_clearance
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
        let mut assigned = vec![Vec::with_capacity(points.len()); source.len()];
        for (point_index, &target) in points.iter().enumerate() {
            let blocked_target = target_blocked[point_index].iter().any(|&blocked| blocked);
            if blocked_target {
                let per_actor: Vec<_> = source
                    .iter()
                    .map(|entity| {
                        target_blocked[point_index]
                            [members.binary_search(entity).expect("validated actor")]
                    })
                    .collect();
                let destinations =
                    if self.rules.pathfinding.blocked_goal == engine_schema::BlockedGoal::Fail {
                        vec![target; source.len()]
                    } else {
                        let starts: Vec<_> = cells
                            .iter()
                            .zip(&assigned)
                            .map(|(&cell, path)| path.last().copied().unwrap_or(cell))
                            .collect();
                        let whole_cell_count = source
                            .iter()
                            .enumerate()
                            .filter(|(i, entity)| {
                                !self.nonexclusive_entity(**entity)
                                    && accesses[*i].slots == engine_schema::SubCellSlots::One
                            })
                            .count();
                        let result = if whole_cell_count > 8 {
                            Err(MovementDiagnosticKind::FormationFull)
                        } else {
                            self.blocked_formation_destinations(
                                &map,
                                &source,
                                &members,
                                &starts,
                                &accesses,
                                &layouts,
                                target,
                                &per_actor,
                                entry_checks,
                            )
                        };
                        match result {
                            Ok(destinations) => destinations,
                            Err(MovementDiagnosticKind::FormationFull) => {
                                let spent = (self.movement.work.candidate_checks
                                    - formation_work_before)
                                    .max(entry_checks);
                                let Some(mut orders) = self.plan_layered_formation_with_budget(
                                    &map,
                                    &members,
                                    points,
                                    (append, kind, Some(engine_map::SurfaceId(0))),
                                    FORMATION_LIMIT.saturating_sub(spent),
                                ) else {
                                    return false;
                                };
                                if !map.has_topology() {
                                    for order in &mut orders {
                                        order.surface = None;
                                    }
                                }
                                planned.extend(orders);
                                return true;
                            }
                            Err(kind) => {
                                self.movement.diagnostics.push(MovementDiagnostic {
                                    frame: self.frame,
                                    entity: None,
                                    kind,
                                });
                                return false;
                            }
                        }
                    };
                for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                    assigned.push(destination);
                }
                continue;
            }
            let available = |entity: SlotHandle, cell: CellCoord| {
                let index = members.binary_search(&entity).expect("validated actor");
                let id = profiles[index];
                let locomotor = &self.rules.locomotors[id.0 as usize];
                (!map.has_outside_playable_cells()
                    || self.path_cell_playable(
                        entity,
                        engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(0),
                            cell,
                        },
                    ))
                    && crate::search::clearance_ok(&map, cell, locomotor.nav_clearance)
                    && map.cell(cell).is_some_and(|c| {
                        c.allows_surface(locomotor.surfaces.0)
                            && locomotor
                                .speed_by_land
                                .get(c.land_type as usize)
                                .is_some_and(|speed| *speed > 0)
                    })
            };
            let mut snapshots = DenseSparseSet::default();
            let mut any_assigned = DenseSparseSet::<()>::default();
            let mut nonexclusive_assigned = DenseSparseSet::<()>::default();
            let mut destinations = vec![None; source.len()];
            let mut checked = entry_checks;
            let mut exhausted = false;
            let mut angular_used = 0;
            // Failed rays remain unavailable as the transaction claims more
            // slots. Cache only homogeneous groups, where every actor has the
            // same terrain and occupancy gates.
            let cache_rays = profiles.iter().all(|&id| id == profiles[0])
                && accesses.iter().all(|&access| access == accesses[0])
                && nonexclusive.iter().all(|&value| value == nonexclusive[0]);
            let mut full_rays = DenseSparseSet::<()>::default();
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
                // Prefer compact directional probes for Gather. PreserveOffset
                // remains available to scenarios that author relative spacing.
                let gather =
                    self.rules.pathfinding.group_formation == engine_schema::GroupFormation::Gather;
                let ray_key = (gather && cache_rays && !angular::worth_attempting(source.len()))
                    .then(|| gather_ray::direction_key(dx, dy, bounds.width(), bounds.height()))
                    .flatten();
                if ray_key.is_some_and(|key| full_rays.get(key).is_some()) {
                    continue;
                }
                let probe_count = if gather {
                    u32::from(self.rules.pathfinding.gather_ray_steps) + 1
                } else {
                    2
                };
                let mut previous = None;
                for probe in 0..probe_count {
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        break;
                    }
                    if gather && probe > 0 && dx == 0 && dy == 0 {
                        break;
                    }
                    let (ox, oy) = if gather {
                        gather_ray::offset(dx, dy, probe as u16)
                    } else if probe == 0 {
                        (dx, dy)
                    } else {
                        (dx.signum(), dy.signum())
                    };
                    if previous == Some((ox, oy)) {
                        continue;
                    }
                    previous = Some((ox, oy));
                    let x = i64::from(target.x) + ox;
                    let y = i64::from(target.y) + oy;
                    let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) else {
                        continue;
                    };
                    let destination = CellCoord { x, y };
                    let Some(index) = bounds.index(destination) else {
                        if gather {
                            break;
                        }
                        continue;
                    };
                    let index = index.as_usize() as u32;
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
                    if !gather && dx == dx.signum() && dy == dy.signum() {
                        break;
                    }
                }
                if destinations[i].is_none()
                    && !exhausted
                    && let Some(key) = ray_key
                {
                    full_rays.insert(key, ());
                }
                if gather
                    && angular::worth_attempting(source.len())
                    && destinations[i].is_none()
                    && !exhausted
                {
                    for radius in 1..bounds.width().saturating_add(bounds.height()) {
                        let limit = angular::LIMIT
                            .saturating_sub(angular_used)
                            .min(FORMATION_LIMIT.saturating_sub(checked));
                        if limit == 0 {
                            break;
                        }
                        let mut work = 0;
                        let candidates =
                            match angular::ring(bounds, target, (dx, dy), radius, &mut work, limit)
                            {
                                Ok(candidates) => candidates,
                                Err(()) => {
                                    checked += work;
                                    angular_used += work;
                                    break;
                                }
                            };
                        checked += work;
                        angular_used += work;
                        for destination in candidates {
                            if !available(source[i], destination) {
                                continue;
                            }
                            let index = bounds
                                .index(destination)
                                .expect("ring cell in bounds")
                                .as_usize() as u32;
                            let can_claim = if nonexclusive[i] {
                                if any_assigned.get(index).is_none() {
                                    nonexclusive_assigned.insert(index, ());
                                    true
                                } else {
                                    false
                                }
                            } else if nonexclusive_assigned.get(index).is_some() {
                                false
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
                        }
                        if destinations[i].is_some() {
                            break;
                        }
                    }
                }
                if exhausted {
                    break;
                }
            }
            if !exhausted && destinations.iter().any(Option::is_none) {
                let mut matcher =
                    FormationMatcher::new(&masks, &layouts, &clearances, destinations, &map);
                formation_candidates(bounds, target, |cell| {
                    if formation_spend(&mut checked).is_err() {
                        exhausted = true;
                        return false;
                    }
                    let Some(terrain) = map.cell(cell) else {
                        return true;
                    };
                    if map.has_outside_playable_cells()
                        && !all_outside_access
                        && map.is_playable(cell) == Some(false)
                    {
                        return true;
                    }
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
                        let class = matcher.class(&map, cell, land + 9 * layout);
                        if matcher.accepts(class)
                            && matcher.remaining_by_layout[layout] != 0
                            && layout_land[layout] & (1 << (land + 9 * layout)) != 0
                            && snapshot.select(candidate, None).is_some()
                        {
                            access = Some(candidate);
                            break;
                        }
                    }
                    if let Some(access) = access {
                        let class = matcher.class(&map, cell, land + 9 * layout_class(access));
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
            if source.len() > 1
                && self.rules.pathfinding.group_formation == engine_schema::GroupFormation::Gather
            {
                let starts: Vec<_> = cells
                    .iter()
                    .zip(&assigned)
                    .map(|(&cell, path)| path.last().copied().unwrap_or(cell))
                    .collect();
                let disconnected = match self.gather_disconnected(
                    &map,
                    &source,
                    &members,
                    &profiles,
                    &starts,
                    &destinations,
                    FORMATION_LIMIT.saturating_sub(checked),
                ) {
                    Ok(value) => value,
                    Err(()) => {
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: None,
                            kind: MovementDiagnosticKind::FormationBudget,
                        });
                        return false;
                    }
                };
                if disconnected {
                    let spent = (self.movement.work.candidate_checks - formation_work_before)
                        .max(entry_checks);
                    let Some(mut orders) = self.plan_layered_formation_with_budget(
                        &map,
                        &members,
                        points,
                        (append, kind, Some(engine_map::SurfaceId(0))),
                        FORMATION_LIMIT.saturating_sub(spent),
                    ) else {
                        return false;
                    };
                    if !map.has_topology() {
                        for order in &mut orders {
                            order.surface = None;
                        }
                    }
                    planned.extend(orders);
                    return true;
                }
            }
            for (assigned, destination) in assigned.iter_mut().zip(destinations) {
                assigned.push(destination.expect("every actor has a destination"));
            }
        }
        for (entity, destinations) in source.into_iter().zip(assigned) {
            let armed = self
                .weapons
                .template_has_weapon(self.entities.templates[entity.slot as usize]);
            let entity_kind = if kind == OrderKind::AttackMove && !armed {
                OrderKind::Move
            } else {
                kind
            };
            planned.push(PlannedOrder {
                entity,
                points: destinations,
                kind: entity_kind,
                surface: map.has_topology().then_some(engine_map::SurfaceId(
                    self.entities.surfaces[entity.slot as usize],
                )),
            });
        }
        true
    }
}
