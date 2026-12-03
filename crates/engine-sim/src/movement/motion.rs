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
                if unit.request.is_some() {
                    continue;
                }
                let action = if let Some(to) = unit.path.front().copied() {
                    let locomotor = self.rules.templates()
                        [self.entities.templates[entity.slot as usize].0 as usize]
                        .locomotor
                        .expect("active unit has a locomotor");
                    let base_speed = self.rules.locomotors[locomotor.0 as usize]
                        .speed
                        .unwrap_or(0);
                    let kind = engine_schema::ModifierKind::MoveSpeed;
                    let base_factor = self.entities.modifiers.factor(entity, kind);
                    let mut budget = usize::MAX;
                    let base_factor = self
                        .entities
                        .data_links
                        .factor_bounded(&self.rules, entity, kind, base_factor, &mut budget)
                        .expect("unlimited movement data-link modifier work");
                    let factor = self
                        .entities
                        .statuses
                        .factor_bounded(&self.rules, entity, kind, base_factor, &mut budget)
                        .expect("unlimited movement modifier work");
                    let mut speed = ((i128::from(base_speed) * i128::from(factor)) >> 32)
                        .clamp(0, 1i128 << 32) as i64;
                    let from = self.movement.anchors[i]
                        .as_ref()
                        .unwrap()
                        .cell
                        .expect("unit has a ground anchor");
                    // Mode semantics apply only while traversing an allowed uphill edge;
                    // the map's edge mask remains the authority for traversability.
                    if self.map.as_ref().is_some_and(|map| {
                        map.cell(from)
                            .zip(map.cell(to))
                            .is_some_and(|(a, b)| b.height > a.height)
                    }) {
                        speed = match self.rules.locomotors[locomotor.0 as usize].mode {
                            Some(engine_schema::LocomotorMode::Infantry) => speed - speed / 4,
                            Some(engine_schema::LocomotorMode::GroundWheel) => speed - speed / 2,
                            _ => speed,
                        };
                    }
                    let pending_yield = unit
                        .orders
                        .front()
                        .is_some_and(|order| order.kind == OrderKind::YieldPending);
                    // Roots may immobilize or attach the unit before it takes the first step.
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
                    let reserve = unit.reserved.is_none();
                    if reserve
                        && self
                            .movement
                            .reservations
                            .occupied(&self.movement.occupancy, to)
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
                        let (x, y) = (
                            self.entities.positions[i].x.to_bits(),
                            self.entities.positions[i].y.to_bits(),
                        );
                        let x = x + (tx - x).clamp(-speed, speed);
                        let y = y + (ty - y).clamp(-speed, speed);
                        let facing = match (to.x - from.x, to.y - from.y) {
                            (1, 0) => 0,
                            (0, 1) => 16384,
                            (-1, 0) => 32768,
                            (0, -1) => 49152,
                            _ => unreachable!("path moves to a neighboring cell"),
                        };
                        let position = Position {
                            x: SimFixed::from_bits(x),
                            y: SimFixed::from_bits(y),
                        };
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
                            let arrived = x == tx && y == ty;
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
        if let MotionAction::Travel { position, .. } = &action {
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
                self.note_cell_entry(entity, destination_cell);
            }
        }
        let movement = &mut self.movement;
        let unit = movement.units.get_mut(i as u32).expect("active unit");
        let anchor = movement.anchors[i].as_mut().expect("active anchor");
        match action {
            MotionAction::CancelPendingYield => unreachable!(),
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
