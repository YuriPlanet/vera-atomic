// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn plan_motion(&mut self) {
        self.movement.reservations.start(&self.movement.occupancy);
        // Reservations are resolved sequentially in ascending slot order. Parallel intent
        // calculation requires a separate deterministic arbitration before commit.
        for word in 0..self.movement.active.0.len() {
            let mut active = self.movement.active.0[word];
            while active != 0 {
                let i = word * 64 + active.trailing_zeros() as usize;
                active &= active - 1;
                let entity = SlotHandle {
                    slot: i as u32,
                    generation: self.entities.generations[i],
                };
                let unit = self.movement.units.get(i as u32).expect("active unit");
                // Finish an already reserved cell before pausing between cells.
                if unit.combat_paused && unit.reserved.is_none() {
                    continue;
                }
                if unit.surface_paused {
                    let Some(id) = self.effective_ground_locomotor(entity).ok().flatten() else {
                        continue;
                    };
                    let locomotor = &self.rules.locomotors[id.0 as usize];
                    let actual = self.entities.positions[i].cell_floor();
                    if self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(actual))
                        .is_some_and(|cell| {
                            cell.allows_surface(locomotor.surfaces.0)
                                && locomotor.speed_by_land[usize::from(cell.land_type)] > 0
                        })
                    {
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::ResumeSurface,
                        });
                    }
                    continue;
                }
                if unit.request.is_some() {
                    continue;
                }
                let action = if let Some(to) = unit.path.front().copied() {
                    let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten()
                    else {
                        if let Some(reserved) = unit.reserved {
                            let from = self.movement.anchors[i]
                                .as_ref()
                                .unwrap()
                                .cell
                                .expect("active anchor");
                            let actual = self.entities.positions[i].cell_floor();
                            if actual == from || actual == reserved {
                                let released = if actual == from { reserved } else { from };
                                self.movement.reservations.set(
                                    &self.movement.occupancy,
                                    released,
                                    false,
                                );
                                self.movement.deltas.push(MotionDelta {
                                    entity,
                                    action: MotionAction::ReleaseInvalidReservation {
                                        from,
                                        reserved,
                                        actual,
                                    },
                                });
                            }
                        }
                        continue;
                    };
                    let locomotor = &self.rules.locomotors[locomotor.0 as usize];
                    let base_speed = locomotor.speed.unwrap_or(0);
                    let factor =
                        self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed);
                    let from = self.movement.anchors[i]
                        .as_ref()
                        .unwrap()
                        .cell
                        .expect("unit has a ground anchor");
                    let terrain_speed = self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(self.entities.positions[i].cell_floor()))
                        .and_then(|cell| locomotor.speed_by_land.get(cell.land_type as usize))
                        .copied()
                        .unwrap_or(0);
                    let speed = ((((i128::from(base_speed) * i128::from(factor)) >> 32)
                        * i128::from(terrain_speed))
                        >> 32)
                        .clamp(0, 1i128 << 32) as i64;
                    let map = self.map.as_ref().expect("moving entity has map");
                    let allows = |cell| {
                        map.cell(cell).is_some_and(|terrain| {
                            terrain.allows_surface(locomotor.surfaces.0)
                                && locomotor.speed_by_land[usize::from(terrain.land_type)] > 0
                        })
                    };
                    let invalid_transition = !unit.straight
                        && (!map.can_cross_surfaces(from, to, locomotor.surfaces.0)
                            || (from.x != to.x
                                && from.y != to.y
                                && (!allows(CellCoord { x: from.x, y: to.y })
                                    || !allows(CellCoord { x: to.x, y: from.y })))
                            || !allows(to));
                    if !allows(from) || invalid_transition {
                        if let Some(reserved) = unit.reserved {
                            let actual = self.entities.positions[i].cell_floor();
                            if actual != from && actual != reserved {
                                continue;
                            }
                            let released = if actual == from { reserved } else { from };
                            self.movement.reservations.set(
                                &self.movement.occupancy,
                                released,
                                false,
                            );
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::ReleaseInvalidReservation {
                                    from,
                                    reserved,
                                    actual,
                                },
                            });
                            continue;
                        }
                        if !allows(from) {
                            continue;
                        }
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::StraightBlocked,
                        });
                        continue;
                    }
                    if unit.straight {
                        if speed == 0 {
                            continue;
                        }
                        let current = self.entities.positions[i];
                        let target = straight::center(to);
                        let desired_facing = straight::facing(current, target);
                        let current_facing = self.movement.anchors[i].as_ref().unwrap().facing;
                        let difference = desired_facing.wrapping_sub(current_facing) as i16 as i32;
                        let turn = difference.clamp(
                            -i32::from(locomotor.turn_rate),
                            i32::from(locomotor.turn_rate),
                        );
                        let facing = current_facing.wrapping_add(turn as u16);
                        if facing != desired_facing {
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::Turn(facing),
                            });
                            continue;
                        }
                        let (position, arrived) = straight::step(current, target, speed);
                        let mut crossed = [None; 2];
                        let mut count = 0;
                        let map = self.map.as_ref().expect("moving entity has map");
                        let clear = straight::trace(current, position, &mut 2, |a, b| {
                            if count == crossed.len()
                                || !straight::open_cross(
                                    map,
                                    a,
                                    b,
                                    locomotor.surfaces.0,
                                    &locomotor.speed_by_land,
                                    |cell| {
                                        self.movement
                                            .reservations
                                            .occupied(&self.movement.occupancy, cell)
                                    },
                                )
                            {
                                return false;
                            }
                            crossed[count] = Some(b);
                            count += 1;
                            true
                        });
                        let destination = position.cell_floor();
                        let attachments_fit = if !clear {
                            false
                        } else if self.entities.attachment_children.get(entity.slot).is_none() {
                            true
                        } else {
                            let z = map
                                .cell(destination)
                                .map(|cell| engine_math::terrain_level_z(cell.height))
                                .expect("ground movement stays on terrain");
                            topology::attachment_positions_representable(
                                &self.rules,
                                &self.entities,
                                entity,
                                SpatialPose {
                                    position,
                                    z,
                                    layer: self.entities.layers[i],
                                    surface_id: self.entities.surfaces[i],
                                },
                                facing,
                            )
                        };
                        let action = if !clear || !attachments_fit {
                            MotionAction::StraightBlocked
                        } else {
                            if count > 0 {
                                self.movement.reservations.set(
                                    &self.movement.occupancy,
                                    from,
                                    false,
                                );
                                for cell in crossed.into_iter().flatten() {
                                    self.movement.reservations.set(
                                        &self.movement.occupancy,
                                        cell,
                                        true,
                                    );
                                }
                            }
                            MotionAction::Straight {
                                from,
                                to: destination,
                                position,
                                facing,
                                arrived,
                                crossed,
                            }
                        };
                        self.movement.deltas.push(MotionDelta { entity, action });
                        continue;
                    }
                    if unit.retreat {
                        if speed == 0 {
                            continue;
                        }
                        let target = Position {
                            x: SimFixed::from_bits((i64::from(from.x) << 32) + (1 << 31)),
                            y: SimFixed::from_bits((i64::from(from.y) << 32) + (1 << 31)),
                        };
                        let (position, arrived) =
                            straight::step(self.entities.positions[i], target, speed);
                        if position.cell_floor() != from && position.cell_floor() != to {
                            continue;
                        }
                        if arrived {
                            self.movement
                                .reservations
                                .set(&self.movement.occupancy, to, false);
                        }
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::Retreat { position, arrived },
                        });
                        continue;
                    }
                    let pending_yield = unit
                        .orders
                        .front()
                        .is_some_and(|order| order.kind == OrderKind::YieldPending);
                    // A pending yield must not keep its early reservation if immobilized.
                    if pending_yield && (speed == 0 || !self.can_relocate_topology(entity)) {
                        self.movement
                            .reservations
                            .set(&self.movement.occupancy, to, false);
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::CancelPendingYield,
                        });
                        continue;
                    }
                    if speed == 0 {
                        continue;
                    }
                    let desired_facing: u16 = match (to.x - from.x, to.y - from.y) {
                        (1, 0) => 0,
                        (1, 1) => 8192,
                        (0, 1) => 16384,
                        (-1, 1) => 24576,
                        (-1, 0) => 32768,
                        (-1, -1) => 40960,
                        (0, -1) => 49152,
                        (1, -1) => 57344,
                        _ => unreachable!("path moves to a neighboring cell"),
                    };
                    let facing = self.movement.anchors[i].as_ref().unwrap().facing;
                    let difference = desired_facing.wrapping_sub(facing) as i16 as i32;
                    let step = difference.clamp(
                        -i32::from(locomotor.turn_rate),
                        i32::from(locomotor.turn_rate),
                    );
                    let facing = facing.wrapping_add(step as u16);
                    if facing != desired_facing {
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::Turn(facing),
                        });
                        continue;
                    }
                    let reserve = unit.reserved.is_none();
                    let side_blocked = to.x != from.x
                        && to.y != from.y
                        && [
                            CellCoord { x: to.x, y: from.y },
                            CellCoord { x: from.x, y: to.y },
                        ]
                        .into_iter()
                        .any(|side| {
                            self.movement
                                .reservations
                                .occupied(&self.movement.occupancy, side)
                        });
                    if reserve
                        && (side_blocked
                            || self
                                .movement
                                .reservations
                                .occupied(&self.movement.occupancy, to))
                    {
                        MotionAction::Blocked(Some(YieldRequest {
                            from,
                            to,
                            next: unit.path.get(1).copied(),
                        }))
                    } else {
                        let movement = &mut self.movement;
                        let tx = (i64::from(to.x) << 32) + (1 << 31);
                        let ty = (i64::from(to.y) << 32) + (1 << 31);
                        let target = Position {
                            x: SimFixed::from_bits(tx),
                            y: SimFixed::from_bits(ty),
                        };
                        let (position, arrived) =
                            straight::step(self.entities.positions[i], target, speed);
                        if position.cell_floor() != from && position.cell_floor() != to {
                            continue;
                        }
                        if !reserve
                            && side_blocked
                            && self.entities.positions[i].cell_floor() == from
                            && position.cell_floor() != from
                        {
                            movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::BeginRetreat,
                            });
                            continue;
                        }
                        let attachments_fit =
                            if self.entities.attachment_children.get(entity.slot).is_none() {
                                true
                            } else {
                                let z = if self.entities.positions[i].cell_floor()
                                    != position.cell_floor()
                                {
                                    self.map
                                        .as_ref()
                                        .and_then(|map| map.cell(position.cell_floor()))
                                        .map(|cell| engine_math::terrain_level_z(cell.height))
                                        .expect("ground movement stays on terrain")
                                } else {
                                    self.entities.heights[i]
                                };
                                let pose = SpatialPose {
                                    position,
                                    z,
                                    layer: self.entities.layers[i],
                                    surface_id: self.entities.surfaces[i],
                                };
                                topology::attachment_positions_representable(
                                    &self.rules,
                                    &self.entities,
                                    entity,
                                    pose,
                                    facing,
                                )
                            };
                        if !attachments_fit {
                            MotionAction::Blocked(None)
                        } else {
                            if reserve {
                                movement.reservations.set(&movement.occupancy, to, true);
                            }
                            if arrived {
                                movement.reservations.set(&movement.occupancy, from, false);
                            }
                            MotionAction::Travel {
                                from,
                                to,
                                position,
                                facing,
                                reserve,
                                arrived,
                            }
                        }
                    }
                } else {
                    MotionAction::Ready
                };
                self.movement.deltas.push(MotionDelta { entity, action });
            }
        }
    }

    pub(super) fn commit_motion(&mut self, delta: MotionDelta) {
        let MotionDelta { entity, action } = delta;
        if matches!(action, MotionAction::CancelPendingYield) {
            self.movement.cancel_pending_yield(entity);
            return;
        }
        let i = entity.slot as usize;
        if let MotionAction::Travel { position, .. }
        | MotionAction::Retreat { position, .. }
        | MotionAction::Straight { position, .. } = &action
        {
            self.movement.moved_this_frame.set(i, true);
            let mut pose = self.spatial_pose_slot(entity).expect("active unit");
            let destination_cell = position.cell_floor();
            let entered_cell = pose.position.cell_floor() != destination_cell
                && pose.layer == Layer::Ground
                && pose.surface_id == 0;
            if pose.position.cell_floor() != destination_cell {
                pose.z = self
                    .terrain_z(*position)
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
            self.effective_ground_locomotor(entity)
                .ok()
                .flatten()
                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                .zip(
                    self.map
                        .as_ref()
                        .and_then(|map| map.cell(self.entities.positions[i].cell_floor())),
                )
                .is_some_and(|(locomotor, terrain)| terrain_allows(Some(locomotor), terrain))
        } else {
            false
        };
        let movement = &mut self.movement;
        let unit = movement.units.get_mut(i as u32).expect("active unit");
        let anchor = movement.anchors[i].as_mut().expect("active anchor");
        match action {
            MotionAction::CancelPendingYield => unreachable!(),
            MotionAction::ReleaseInvalidReservation {
                from,
                reserved,
                actual,
            } => {
                let released = if actual == from { reserved } else { from };
                movement.occupancy.remove(released, entity);
                anchor.cell = Some(actual);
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
            MotionAction::ResumeSurface => {
                unit.surface_paused = false;
                if unit.orders.is_empty() && unit.chase_destination.is_none() {
                    movement.active.set(i, false);
                    return;
                }
                let cell = anchor.cell.expect("active ground anchor");
                if self.entities.positions[i] != straight::center(cell) {
                    unit.path.clear();
                    unit.path.push_back(cell);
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
                let cell = anchor.cell.expect("active ground anchor");
                if self.entities.positions[i] != straight::center(cell) {
                    unit.path.push_back(cell);
                    unit.straight = true;
                    return;
                }
                let request = (self.frame, entity);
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
                    movement.occupancy.remove(from, entity);
                    movement.occupancy.insert(to, entity);
                    anchor.cell = Some(to);
                }
                anchor.facing = facing;
                if arrived {
                    unit.path.clear();
                    unit.straight = false;
                    unit.retries = 0;
                    unit.replans = 0;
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
                    movement.occupancy.remove(to, entity);
                    unit.retreat = false;
                    unit.path.clear();
                    unit.replans = unit.replans.saturating_add(1);
                    if unit.orders.is_empty() && unit.chase_destination.is_none() {
                        movement.active.set(i, false);
                    } else {
                        let request = (self.frame, entity);
                        unit.request = Some(request);
                        movement.requests.insert(request);
                    }
                }
                return;
            }
            MotionAction::Blocked(_) => {
                unit.retries += 1;
                if unit.retries >= RETRY_LIMIT {
                    unit.retries = 0;
                    unit.path.clear();
                    unit.replans += 1;
                    if unit.replans >= RETRY_LIMIT {
                        if unit.force_movement
                            || unit
                                .orders
                                .front()
                                .is_some_and(|order| order.kind == OrderKind::Guard)
                        {
                            unit.guard_retry_at =
                                Some(self.frame.saturating_add(u64::from(RETRY_LIMIT)));
                            if unit.chase_destination.is_some() {
                                unit.chase_attempt = unit.chase_attempt.wrapping_add(1);
                            }
                            unit.replans = 0;
                            movement.active.set(i, false);
                            movement.diagnostics.push(MovementDiagnostic {
                                frame: self.frame,
                                entity: self.registry.id(entity),
                                kind: MovementDiagnosticKind::Congested,
                            });
                            return;
                        }
                        unit.orders.pop_front();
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
                    if unit.orders.is_empty() {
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
                from,
                to,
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
                    movement.occupancy.insert(to, entity);
                    unit.reserved = Some(to);
                }
                anchor.facing = facing;
                if arrived {
                    movement.occupancy.remove(from, entity);
                    unit.reserved = None;
                    anchor.cell = Some(to);
                    unit.path.pop_front();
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
        if current_target.is_none() {
            movement.active.set(i, false);
            return;
        }
        if current_target != anchor.cell {
            let request = (self.frame, entity);
            unit.request = Some(request);
            movement.requests.insert(request);
            return;
        }
        if unit.chase_destination.is_some()
            || unit
                .orders
                .front()
                .is_some_and(|order| matches!(order.kind, OrderKind::Guard | OrderKind::ForceHold))
        {
            movement.active.set(i, false);
            return;
        }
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
                points: vec![anchor.cell.expect("active anchor")],
                kind: OrderKind::ForceHold,
                index: 0,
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
