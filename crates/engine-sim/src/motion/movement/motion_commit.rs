// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn commit_motion(&mut self, delta: MotionDelta) {
        let MotionDelta { entity, action } = delta;
        if !self.rules.pathfinding.passage_rules.is_empty() {
            let actual = self.entities.positions[entity.slot as usize].cell_floor();
            let surface = engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]);
            let mut nodes = [None, None];
            match action {
                MotionAction::Straight { crossed, .. } => {
                    nodes = crossed
                        .map(|cell| cell.map(|cell| engine_map::SurfaceNode { surface, cell }));
                }
                MotionAction::Travel { lease, .. } | MotionAction::Teleport { lease } => {
                    if lease.cell != actual || lease.surface != surface {
                        nodes[0] = Some(lease.node());
                    }
                }
                MotionAction::SurfaceLink { to, .. } => {
                    nodes[0] = Some(to.node());
                }
                MotionAction::Retreat { position, .. } => {
                    let cell = position.cell_floor();
                    if cell != actual {
                        nodes[0] = Some(engine_map::SurfaceNode { surface, cell });
                    }
                }
                _ => {}
            }
            for node in nodes.into_iter().flatten() {
                let before = self.movement.passage_budget;
                let mut remaining = before;
                let blocked = self.passage_entry_blocked(entity, node, &mut remaining);
                self.movement.passage_budget = remaining;
                self.movement.work.passage_checks += before - remaining;
                if blocked != Ok(false) {
                    if blocked.is_err()
                        && !self.movement.diagnostics.iter().any(|diagnostic| {
                            diagnostic.frame == self.frame
                                && diagnostic.kind == MovementDiagnosticKind::ContactBudget
                        })
                    {
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: None,
                            kind: MovementDiagnosticKind::ContactBudget,
                        });
                    }
                    let from = self.movement.anchors[entity.slot as usize]
                        .as_ref()
                        .and_then(|anchor| anchor.cell());
                    let reserved = self
                        .movement
                        .units
                        .get(entity.slot)
                        .and_then(|unit| unit.reserved_cell());
                    let fallback = match (from, reserved) {
                        (Some(from), Some(reserved)) if actual == from || actual == reserved => {
                            MotionAction::ReleaseInvalidReservation { from, actual }
                        }
                        _ if matches!(
                            action,
                            MotionAction::Straight { .. } | MotionAction::Travel { .. }
                        ) =>
                        {
                            MotionAction::StraightBlocked
                        }
                        _ => MotionAction::Blocked(None),
                    };
                    self.commit_motion(MotionDelta {
                        entity,
                        action: fallback,
                    });
                    return;
                }
            }
        }
        if let MotionAction::SurfaceLink { from, to } = action {
            if !self.commit_surface_link(entity, from, to) {
                self.commit_motion(MotionDelta {
                    entity,
                    action: MotionAction::Blocked(None),
                });
            }
            return;
        }
        if let MotionAction::Teleport { lease } = action {
            if !self.commit_teleport_order(entity, lease) {
                self.commit_motion(MotionDelta {
                    entity,
                    action: MotionAction::Blocked(None),
                });
            }
            return;
        }
        if let MotionAction::Contact { targets, node, .. } = action {
            if targets
                .iter()
                .all(|&target| self.has_attempted_contact_node(entity, node, target))
            {
                self.commit_motion(MotionDelta {
                    entity,
                    action: MotionAction::Blocked(None),
                });
            }
            return;
        }
        if matches!(action, MotionAction::ContactDeferred) {
            self.commit_motion(MotionDelta {
                entity,
                action: MotionAction::Blocked(None),
            });
            return;
        }
        if matches!(action, MotionAction::CancelPendingYield) {
            self.movement.cancel_pending_yield(entity);
            return;
        }
        let i = entity.slot as usize;
        if let MotionAction::Turn(facing) = action
            && self.entities.attachment_children.get(entity.slot).is_some()
            && let Some(pose) = self.spatial_pose_slot(entity)
            && !topology::attachment_positions_representable(
                &self.rules,
                &self.entities,
                entity,
                pose,
                facing,
            )
        {
            let from = self.movement.anchors[i]
                .as_ref()
                .and_then(|anchor| anchor.cell());
            let reserved = self
                .movement
                .units
                .get(entity.slot)
                .and_then(|unit| unit.reserved_cell());
            let actual = pose.position.cell_floor();
            let fallback = match (from, reserved) {
                (Some(from), Some(reserved)) if actual == from || actual == reserved => {
                    MotionAction::ReleaseInvalidReservation { from, actual }
                }
                _ => MotionAction::Blocked(None),
            };
            self.commit_motion(MotionDelta {
                entity,
                action: fallback,
            });
            return;
        }
        if matches!(action, MotionAction::Blocked(Some(_))) && self.should_settle_near_goal(entity)
        {
            let cell = self.movement.anchors[i]
                .as_ref()
                .and_then(|anchor| anchor.cell())
                .expect("ground anchor");
            let unit = self
                .movement
                .units
                .get_mut(entity.slot)
                .expect("active unit");
            let order = unit.orders.front_mut().expect("eligible move");
            order.points[order.index] = cell;
            unit.path.clear();
            unit.retries = 0;
            unit.replans = 0;
            unit.projected_goal = None;
            self.commit_motion(MotionDelta {
                entity,
                action: MotionAction::Ready,
            });
            return;
        }
        // A topology link consumes the last actual cell edge, not the net
        // displacement across an entire direct or residual movement segment.
        let crossed_heading = if self.map.as_ref().is_some_and(|map| map.has_topology()) {
            match action {
                MotionAction::Straight { from, crossed, .. } => {
                    let mut previous = from;
                    let mut heading = None;
                    for cell in crossed.into_iter().flatten() {
                        heading = crate::search::heading_index(previous, cell).or(heading);
                        previous = cell;
                    }
                    heading
                }
                MotionAction::Travel { position, .. } | MotionAction::Retreat { position, .. } => {
                    crate::search::heading_index(
                        self.entities.positions[i].cell_floor(),
                        position.cell_floor(),
                    )
                }
                _ => None,
            }
        } else {
            None
        };
        if let MotionAction::Travel { position, .. }
        | MotionAction::Recenter { position, .. }
        | MotionAction::Retreat { position, .. }
        | MotionAction::Straight { position, .. } = &action
        {
            self.movement.forget_contact(entity);
            self.movement.moved_this_frame.set(i, true);
            let mut pose = self.spatial_pose_slot(entity).expect("active unit");
            let destination_cell = position.cell_floor();
            let entered_cell =
                pose.position.cell_floor() != destination_cell && pose.layer == Layer::Ground;
            if pose.position.cell_floor() != destination_cell {
                pose.z = self
                    .map
                    .as_ref()
                    .and_then(|map| {
                        map.surface_cell(engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(pose.surface_id),
                            cell: destination_cell,
                        })
                    })
                    .map(|cell| engine_math::terrain_level_z(cell.height))
                    .expect("ground movement stays on terrain");
            }
            pose.position = *position;
            self.commit_spatial_pose(entity, pose);
            if entered_cell {
                if let MotionAction::Straight { crossed, .. } = &action {
                    for cell in crossed.iter().flatten() {
                        self.note_cell_entry(entity, *cell);
                    }
                } else {
                    self.note_cell_entry(entity, destination_cell);
                }
            }
        }
        let resume_compatible = if matches!(action, MotionAction::ReleaseInvalidReservation { .. })
        {
            self.ground_node_compatible(
                entity,
                engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(self.entities.surfaces[i]),
                    cell: self.entities.positions[i].cell_floor(),
                },
            )
        } else {
            false
        };
        let mut access = self.ground_access(entity);
        if self.movement.anchors[i]
            .as_ref()
            .is_some_and(|anchor| anchor.nonexclusive)
        {
            access.slots = engine_schema::SubCellSlots::One;
        }
        let movement = &mut self.movement;
        let unit = movement.units.get_mut(i as u32).expect("active unit");
        if let Some(heading) = crossed_heading {
            unit.entry_heading = Some(heading);
        }
        let anchor = movement.anchors[i].as_mut().expect("active anchor");
        let exclusive = !anchor.nonexclusive;
        match action {
            MotionAction::Contact { .. }
            | MotionAction::ContactDeferred
            | MotionAction::Teleport { .. }
            | MotionAction::SurfaceLink { .. } => unreachable!(),
            MotionAction::CancelPendingYield => unreachable!(),
            MotionAction::ReleaseInvalidReservation { from, actual } => {
                let current = anchor.placement.expect("active ground lease");
                let next = unit.reserved.expect("reserved ground lease");
                let (retained, released) = if actual == from {
                    (current, next)
                } else {
                    (next, current)
                };
                if exclusive {
                    movement.occupancy.release_lease(entity, released);
                }
                anchor.placement = Some(retained);
                unit.reserved = None;
                unit.retreat = false;
                unit.straight = false;
                unit.path.clear();
                unit.surface_paused = true;
                unit.replans = unit.replans.saturating_add(1);
                if unit
                    .orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::YieldPending)
                {
                    unit.orders.pop_front();
                }
                movement.active.set(i, resume_compatible);
                return;
            }
            MotionAction::Recenter { arrived, .. } => {
                if !arrived {
                    return;
                }
                unit.path.pop_front();
                unit.straight = false;
            }
            MotionAction::ResumeSurface => {
                unit.surface_paused = false;
                if unit.orders.is_empty() && unit.chase_destination.is_none() {
                    movement.active.set(i, false);
                    return;
                }
                if self.entities.positions[i]
                    != slot_center(anchor.placement.unwrap(), access.slots).unwrap()
                {
                    unit.path
                        .set_single_node(anchor.placement.expect("ground lease").node());
                    unit.straight = true;
                } else if unit.request.is_none() {
                    let request = (self.frame, entity);
                    unit.request = Some(request);
                    movement.requests.insert(request);
                }
                return;
            }
            MotionAction::StraightBlocked => {
                unit.straight = false;
                unit.path.clear();
                unit.replans = unit.replans.saturating_add(1);
                // Octile waypoints assume a cell-center departure. A direct
                // segment can stop elsewhere in its owned cell; recenter there
                // before asking the ordinary path follower to reserve a step.
                let request = (
                    self.frame
                        .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                    entity,
                );
                unit.request = Some(request);
                movement.requests.insert(request);
                if self.entities.positions[i]
                    != slot_center(anchor.placement.unwrap(), access.slots).unwrap()
                {
                    unit.path
                        .set_single_node(anchor.placement.expect("ground lease").node());
                    unit.straight = true;
                    return;
                }
                return;
            }
            MotionAction::Straight {
                from,
                to,
                facing,
                arrived,
                ..
            } => {
                if from != to {
                    let old = anchor.placement.expect("ground lease");
                    let next = CellLease {
                        surface: engine_map::SurfaceId(0),
                        cell: to,
                        slot: old.slot,
                    };
                    if exclusive {
                        movement.occupancy.release_lease(entity, old);
                        assert!(movement.occupancy.occupy_lease(entity, access, next));
                    }
                    anchor.placement = Some(next);
                    unit.retries = 0;
                    unit.replans = 0;
                }
                anchor.facing = facing;
                if arrived {
                    unit.path.pop_front();
                    unit.straight = matches!(unit.path, route::Route::Flat(_))
                        && unit
                            .path
                            .front()
                            .is_some_and(|next| kinematics::is_straight(to, *next));
                }
            }
            MotionAction::Turn(facing) => {
                anchor.facing = facing;
                return;
            }
            MotionAction::BeginRetreat => {
                unit.retreat = true;
                return;
            }
            MotionAction::Retreat { arrived, .. } => {
                if arrived {
                    let to = unit
                        .reserved
                        .take()
                        .expect("retreat retains destination reservation");
                    if exclusive {
                        movement.occupancy.release_lease(entity, to);
                    }
                    unit.retreat = false;
                    unit.path.clear();
                    unit.replans = unit.replans.saturating_add(1);
                    if unit.orders.is_empty() && unit.chase_destination.is_none() {
                        movement.active.set(i, false);
                    } else {
                        let request = (
                            self.frame
                                .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                            entity,
                        );
                        unit.request = Some(request);
                        movement.requests.insert(request);
                    }
                }
                return;
            }
            MotionAction::Blocked(_) => {
                unit.retries = unit.retries.saturating_add(1);
                if unit.retries >= self.rules.pathfinding.path_delay.max(1) {
                    unit.retries = 0;
                    unit.path.clear();
                    let exhausted = unit.replans
                        >= self.rules.pathfinding.replan_urgency_steps[2].max(RETRY_LIMIT);
                    unit.replans = unit.replans.saturating_add(1);
                    if exhausted {
                        if unit.force_movement
                            || unit
                                .orders
                                .front()
                                .is_some_and(|order| order.kind == OrderKind::Guard)
                        {
                            unit.guard_retry_at = Some(
                                self.frame
                                    .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                            );
                            if unit.chase_destination.is_some() {
                                unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                            }
                            movement.active.set(i, false);
                            movement.diagnostics.push(MovementDiagnostic {
                                frame: self.frame,
                                entity: self.registry.id(entity),
                                kind: MovementDiagnosticKind::Congested,
                            });
                            return;
                        }
                        unit.orders.pop_front();
                        unit.projected_goal = None;
                        unit.combat_target = None;
                        unit.combat_paused = false;
                        unit.chase_destination = None;
                        unit.chase_candidate_target = None;
                        unit.chase_attempt = 0;
                        unit.replans = 0;
                        let armed = !self.rules.templates()[self.entities.templates[i].0 as usize]
                            .weapon_slots
                            .is_empty();
                        movement.combat.set(
                            i,
                            unit.orders.front().is_some_and(|order| {
                                order.kind == OrderKind::Guard
                                    || (armed && order.kind == OrderKind::AttackMove)
                            }),
                        );
                    }
                    if unit.orders.is_empty() && unit.chase_destination.is_none() {
                        movement.active.set(i, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        movement.requests.insert(request);
                    }
                    movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::Congested,
                    });
                }
                return;
            }
            MotionAction::Ready => {}
            MotionAction::Travel {
                to,
                lease,
                position: _,
                facing,
                reserve,
                arrived,
            } => {
                if let Some(order) = unit.orders.front_mut()
                    && order.kind == OrderKind::YieldPending
                {
                    order.kind = OrderKind::Yielding;
                }
                if reserve {
                    if exclusive {
                        assert!(movement.occupancy.occupy_lease(entity, access, lease));
                    }
                    unit.reserved = Some(lease);
                }
                anchor.facing = facing;
                if arrived {
                    if exclusive {
                        movement
                            .occupancy
                            .release_lease(entity, anchor.placement.expect("ground lease"));
                    }
                    unit.reserved = None;
                    unit.entry_heading = crate::search::heading_index(
                        anchor.placement.expect("ground lease").cell,
                        lease.cell,
                    )
                    .or(unit.entry_heading);
                    anchor.placement = Some(lease);
                    unit.path.pop_front();
                    unit.straight = unit
                        .path
                        .front()
                        .is_some_and(|next| kinematics::is_straight(to, *next));
                    unit.retries = 0;
                    unit.replans = 0;
                }
            }
        }
        if !unit.path.is_empty() || unit.request.is_some() {
            return;
        }
        let current_target = unit
            .chase_destination
            .or_else(|| unit.orders.front().map(|order| order.points[order.index]));
        let current_target = current_target.map(|target| unit.effective_path_goal(target));
        if current_target.is_none() {
            movement.active.set(i, false);
            return;
        }
        let expected_surface = unit.orders.front().and_then(|order| order.surface);
        if current_target != anchor.cell()
            || expected_surface.is_some_and(|surface| {
                anchor
                    .placement
                    .is_none_or(|lease| lease.surface != surface)
            })
        {
            if unit.request.is_none() {
                let request = (self.frame, entity);
                unit.request = Some(request);
                movement.requests.insert(request);
            }
            return;
        }
        unit.retries = 0;
        unit.replans = 0;
        if unit.chase_destination.is_some()
            || unit
                .orders
                .front()
                .is_some_and(|order| matches!(order.kind, OrderKind::Guard | OrderKind::ForceHold))
        {
            movement.active.set(i, false);
            return;
        }
        unit.projected_goal = None;
        let order = unit.orders.front_mut().expect("active unit has an order");
        if matches!(
            order.kind,
            OrderKind::Move | OrderKind::Patrol | OrderKind::AttackMove
        ) {
            unit.arrivals = unit.arrivals.saturating_add(1);
        }
        order.index += 1;
        if order.index == order.points.len() {
            if order.kind == OrderKind::Patrol {
                order.index = 0;
                unit.cycles = unit.cycles.saturating_add(1);
                if unit.orders.len() > 1 {
                    let patrol = unit.orders.pop_front().expect("front patrol");
                    unit.orders.push_back(patrol);
                }
            } else {
                unit.orders.pop_front();
            }
        }
        if unit.orders.is_empty() && unit.force_movement {
            unit.orders.push_back(Order {
                threat_avoidance: None,
                surface: None,
                points: vec![anchor.cell().expect("active anchor")],
                kind: OrderKind::ForceHold,
                index: 0,
                forward_yield_used: false,
            });
            movement.active.set(i, false);
        } else if unit.orders.is_empty() {
            movement.active.set(i, false);
        } else {
            let request = (self.frame, entity);
            unit.request = Some(request);
            movement.requests.insert(request);
        }
        unit.combat_target = None;
        unit.combat_paused = false;
        unit.chase_destination = None;
        unit.chase_candidate_target = None;
        unit.chase_attempt = 0;
        let armed = !self.rules.templates()[self.entities.templates[i].0 as usize]
            .weapon_slots
            .is_empty();
        movement.combat.set(
            i,
            unit.force_movement
                || unit.orders.front().is_some_and(|order| {
                    order.kind == OrderKind::Guard || (armed && order.kind == OrderKind::AttackMove)
                }),
        );
    }
}
