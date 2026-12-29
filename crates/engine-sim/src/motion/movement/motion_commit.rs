// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn commit_motion(&mut self, delta: MotionDelta) {
        let MotionDelta { entity, action } = delta;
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
            } else {
                self.decay_stopped_speed(entity);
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
        let moving_ally_blocked = if let MotionAction::Blocked(Some(request)) = action {
            self.owner_slot(entity).is_some_and(|house| {
                self.movement
                    .occupants_node(request.blocked)
                    .into_iter()
                    .flatten()
                    .any(|other| {
                        other != entity
                            && (self.movement.active.contains(other.slot as usize)
                                || self.movement.units.get(other.slot).is_some_and(|unit| {
                                    unit.orders
                                        .front()
                                        .is_some_and(|order| order.kind == OrderKind::YieldWaiting)
                                }))
                            && self.owner_slot(other).is_some_and(|owner| {
                                self.house_setup[house.0 as usize].alliance
                                    == self.house_setup[owner.0 as usize].alliance
                            })
                    })
            })
        } else {
            false
        };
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
        if let MotionAction::Blocked(Some(request)) = action
            && self.should_settle_near_goal(entity, request.blocked)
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
        | MotionAction::AnchoredTravel { position, .. }
        | MotionAction::Retreat { position, .. }
        | MotionAction::Straight { position, .. }
        | MotionAction::ArcAdvance { position, .. } = &action
        {
            self.movement.forget_contact(entity);
            self.movement.moved_this_frame.set(i, true);
            let mut pose = self.spatial_pose_slot(entity).expect("active unit");
            let destination_cell = position.cell_floor();
            if let MotionAction::Travel { lease, .. } = &action
                && destination_cell == lease.cell
            {
                pose.surface_id = lease.surface.0;
            }
            let entered_cell =
                pose.position.cell_floor() != destination_cell && pose.layer == Layer::Ground;
            pose.z = self
                .map
                .as_ref()
                .and_then(|map| {
                    step_core::terrain_height(
                        map,
                        engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(pose.surface_id),
                            cell: destination_cell,
                        },
                        *position,
                    )
                })
                .expect("ground movement stays on terrain");
            pose.position = *position;
            let crossed: &[Option<CellCoord>] = match &action {
                MotionAction::Straight { crossed, .. } => crossed,
                _ => &[],
            };
            self.commit_spatial_path(entity, pose, crossed);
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
        if matches!(
            action,
            MotionAction::Turn(_) | MotionAction::Blocked(_) | MotionAction::StraightBlocked
        ) {
            self.decay_stopped_speed(entity);
        }
        let movement = &mut self.movement;
        let unit = movement.units.get_mut(i as u32).expect("active unit");
        if matches!(
            action,
            MotionAction::Ready
                | MotionAction::ReleaseInvalidReservation { .. }
                | MotionAction::BeginRetreat
                | MotionAction::ResumeSurface
        ) {
            unit.speed_fraction = 0;
        }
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
                let next = unit.reserved().expect("reserved ground lease");
                let (retained, released) = if actual == from {
                    (current, next)
                } else {
                    (next, current)
                };
                if exclusive {
                    movement.occupancy.release_lease(entity, released);
                }
                anchor.placement = Some(retained);
                unit.release_invalid_reservation();
                unit.path.clear();
                unit.set_surface_paused(true);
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
            MotionAction::AnchoredTravel {
                arrived, facing, ..
            } => {
                anchor.facing = facing;
                if !arrived {
                    return;
                }
                unit.path.pop_front();
                unit.set_straight(false);
            }
            MotionAction::ResumeSurface => {
                unit.set_surface_paused(false);
                if unit.orders.is_empty() && unit.chase_destination.is_none() {
                    movement.active.set(i, false);
                    return;
                }
                if self.entities.positions[i]
                    != slot_center(anchor.placement.unwrap(), access.slots).unwrap()
                {
                    unit.path
                        .set_single_node(anchor.placement.expect("ground lease").node());
                    unit.set_straight(true);
                } else if unit.request.is_none() {
                    let request = (self.frame, entity);
                    unit.request = Some(request);
                    movement.requests.insert(request);
                }
                return;
            }
            MotionAction::StraightBlocked => {
                unit.clear_arc_and_straight();
                unit.path.clear();
                unit.replans = unit.replans.saturating_add(1);
                // Replan from the actual position in the retained cell. A
                // blocked direct segment must not reverse to the cell center.
                let request = (
                    self.frame
                        .saturating_add(u64::from(self.rules.pathfinding.path_delay)),
                    entity,
                );
                unit.request = Some(request);
                movement.requests.insert(request);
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
                        surface: old.surface,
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
                    unit.set_straight(
                        matches!(unit.path, route::Route::Flat(_))
                            && unit
                                .path
                                .front()
                                .is_some_and(|next| kinematics::is_straight(to, *next)),
                    );
                }
            }
            MotionAction::Turn(facing) => {
                anchor.facing = facing;
                return;
            }
            MotionAction::BeginRetreat => {
                unit.begin_retreat();
                return;
            }
            MotionAction::Retreat { arrived, .. } => {
                if arrived {
                    let to = unit.finish_retreat();
                    if exclusive {
                        movement.occupancy.release_lease(entity, to);
                    }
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
                        if moving_ally_blocked
                            && unit
                                .orders
                                .front()
                                .is_some_and(|order| order.kind == OrderKind::Move)
                            && !unit.force_movement
                            && unit.chase_destination.is_none()
                        {
                            // A temporary queue of moving units may outlive the
                            // escalation threshold. Keep the order and retry on
                            // the existing path clock instead of silently losing it.
                            let request = (
                                self.frame.saturating_add(u64::from(
                                    self.rules.pathfinding.path_delay.max(1),
                                )),
                                entity,
                            );
                            unit.request = Some(request);
                            movement.requests.insert(request);
                            movement.diagnostics.push(MovementDiagnostic {
                                frame: self.frame,
                                entity: self.registry.id(entity),
                                kind: MovementDiagnosticKind::Congested,
                            });
                            return;
                        }
                        if unit.force_movement
                            || unit
                                .orders
                                .front()
                                .is_some_and(|order| order.kind.is_guard())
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
                        unit.set_combat_paused(false);
                        unit.chase_destination = None;
                        unit.chase_candidate_target = None;
                        unit.chase_attempt = 0;
                        unit.replans = 0;
                        let armed = self.weapons.template_has_weapon(self.entities.templates[i]);
                        movement.combat.set(
                            i,
                            unit.orders.front().is_some_and(|order| {
                                order.kind.is_guard()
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
                side_lease,
                position,
                facing,
                reserve,
                arrived,
                begin_arc,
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
                    unit.set_reserved(Some(lease));
                }
                if let Some(side) = side_lease {
                    assert!(exclusive && position.cell_floor() == side.cell);
                    assert!(movement.occupancy.occupy_lease(entity, access, side));
                    assert!(
                        movement
                            .occupancy
                            .release_lease(entity, anchor.placement.expect("ground lease"),)
                    );
                    anchor.placement = Some(side);
                }
                anchor.facing = facing;
                if position.cell_floor() == to && anchor.placement.expect("ground lease") != lease {
                    if exclusive {
                        movement
                            .occupancy
                            .release_lease(entity, anchor.placement.expect("ground lease"));
                    }
                    unit.set_reserved(None);
                    unit.entry_heading = crate::search::heading_index(
                        anchor.placement.expect("ground lease").cell,
                        lease.cell,
                    )
                    .or(unit.entry_heading);
                    anchor.placement = Some(lease);
                }
                if arrived {
                    if let Some(progress) = begin_arc {
                        unit.set_arc(Some(progress));
                    } else {
                        unit.path.pop_front();
                        unit.set_straight(
                            matches!(unit.path, route::Route::Flat(_))
                                && unit
                                    .path
                                    .front()
                                    .is_some_and(|next| kinematics::is_straight(to, *next)),
                        );
                    }
                    unit.retries = 0;
                    unit.replans = 0;
                }
            }
            MotionAction::ArcAdvance {
                facing,
                progress,
                arrived,
                ..
            } => {
                anchor.facing = facing;
                if arrived {
                    unit.clear_arc_and_straight();
                    unit.path.pop_front();
                } else {
                    unit.set_arc(Some(progress));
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
            unit.speed_fraction = 0;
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
        unit.speed_fraction = 0;
        unit.retries = 0;
        unit.replans = 0;
        if unit.chase_destination.is_some()
            || unit.orders.front().is_some_and(|order| {
                matches!(
                    order.kind,
                    OrderKind::Guard | OrderKind::Sentry | OrderKind::ForceHold
                )
            })
        {
            movement.active.set(i, false);
            return;
        }
        unit.guide = None;
        unit.projected_goal = None;
        let last_order = unit.orders.len() == 1;
        let order = unit.orders.front_mut().expect("active unit has an order");
        if matches!(
            order.kind,
            OrderKind::Move | OrderKind::Patrol | OrderKind::AttackMove
        ) {
            unit.arrivals = unit.arrivals.saturating_add(1);
        }
        order.index += 1;
        if order.index == order.points.len() {
            let bucket = crate::events::Bucket::ReachTarget;
            if order.kind == OrderKind::Move
                && last_order
                && self.event_rules.listens(bucket, self.entities.templates[i])
            {
                self.cell_entry_events.push(crate::events::Event {
                    bucket: Some(bucket),
                    subject: crate::SlotTarget::Entity(entity),
                    source: None,
                    caster_house: Some(self.entities.owners[i]),
                    target: None,
                    target_cell: anchor.cell(),
                    target_surface: None,
                    depth: 0,
                    sequence_parent: None,
                });
            }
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
                near_yielded: Vec::new(),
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
        unit.set_combat_paused(false);
        unit.chase_destination = None;
        unit.chase_candidate_target = None;
        unit.chase_attempt = 0;
        let armed = self.weapons.template_has_weapon(self.entities.templates[i]);
        movement.combat.set(
            i,
            unit.force_movement
                || unit.orders.front().is_some_and(|order| {
                    order.kind.is_guard() || (armed && order.kind == OrderKind::AttackMove)
                }),
        );
    }
}
