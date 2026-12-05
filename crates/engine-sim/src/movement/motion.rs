// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn plan_motion(&mut self) -> usize {
        self.plan_motion_with_contact_limit(contact::CONTACT_WORK_PER_FRAME)
    }

    pub(super) fn plan_motion_with_contact_limit(&mut self, contact_limit: usize) -> usize {
        self.movement.reservations.start(&self.movement.occupancy);
        let mut contact_budget = contact_limit;
        let mut contact_exhausted = false;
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
                let nonexclusive = self.movement.anchors[i]
                    .as_ref()
                    .is_some_and(|anchor| anchor.nonexclusive);
                let placement = self.movement.anchors[i]
                    .as_ref()
                    .and_then(|anchor| anchor.placement)
                    .expect("active ground anchor");
                let shared = !nonexclusive && matches!(placement.slot, SubSlot::Shared(_));
                let access = if shared {
                    self.ground_access(entity)
                } else {
                    GroundAccess {
                        house: self.entities.owners[i],
                        slots: engine_schema::SubCellSlots::One,
                    }
                };
                self.movement.reservations.set_nonexclusive(nonexclusive);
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
                let mut residual_speed = 0;
                let mut residual_spent = None;
                let mut residual_prop_speed = 0_i128;
                let action = if let Some(to) = unit.path.front().copied() {
                    let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten()
                    else {
                        if let Some(reserved) = unit.reserved_cell() {
                            let from = self.movement.anchors[i]
                                .as_ref()
                                .unwrap()
                                .cell()
                                .expect("active anchor");
                            let actual = self.entities.positions[i].cell_floor();
                            if actual == from || actual == reserved {
                                let released = if actual == from { reserved } else { from };
                                if shared {
                                    let lease = if actual == from {
                                        unit.reserved.unwrap()
                                    } else {
                                        placement
                                    };
                                    self.movement.reservations.release_lease(
                                        &self.movement.occupancy,
                                        lease,
                                        entity,
                                    );
                                } else {
                                    self.movement.reservations.set(
                                        &self.movement.occupancy,
                                        released,
                                        false,
                                    );
                                }
                                self.movement.deltas.push(MotionDelta {
                                    entity,
                                    action: MotionAction::ReleaseInvalidReservation {
                                        from,
                                        actual,
                                    },
                                });
                            }
                        }
                        continue;
                    };
                    let locomotor = &self.rules.locomotors[locomotor.0 as usize];
                    if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                        && unit.reserved.is_none()
                    {
                        // A zero effective movement factor suspends the order;
                        // positive factors do not scale a discrete teleport.
                        if self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed)
                            <= 0
                        {
                            continue;
                        }
                        let from = self.movement.anchors[i]
                            .as_ref()
                            .and_then(|anchor| anchor.cell())
                            .expect("active ground anchor");
                        let map = self.map.as_ref().expect("moving entity has map");
                        let valid = self.can_relocate_topology(entity)
                            && self.spatial_pose_slot(entity).is_some_and(|pose| {
                                pose.layer == Layer::Ground
                                    && pose.surface_id == 0
                                    && pose.position.cell_floor() == from
                            })
                            && (nonexclusive
                                || self.movement.occupancy.lease_for(from, entity)
                                    == Some(placement))
                            && map
                                .cell(to)
                                .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain));
                        let lease = if from == to {
                            Some(placement)
                        } else if shared {
                            self.movement.reservations.select_lease(
                                &self.movement.occupancy,
                                to,
                                access,
                                entity,
                                Some(placement.slot),
                            )
                        } else if !self
                            .movement
                            .reservations
                            .occupied(&self.movement.occupancy, to)
                        {
                            Some(CellLease {
                                cell: to,
                                slot: SubSlot::Whole,
                            })
                        } else {
                            None
                        };
                        let action = if let (true, Some(lease)) = (valid, lease) {
                            if from != to {
                                if shared {
                                    self.movement.reservations.reserve_lease(
                                        &self.movement.occupancy,
                                        lease,
                                        access,
                                        entity,
                                    );
                                    self.movement.reservations.release_lease(
                                        &self.movement.occupancy,
                                        placement,
                                        entity,
                                    );
                                } else {
                                    self.movement.reservations.set(
                                        &self.movement.occupancy,
                                        from,
                                        false,
                                    );
                                    self.movement.reservations.set(
                                        &self.movement.occupancy,
                                        to,
                                        true,
                                    );
                                }
                            }
                            MotionAction::Teleport { lease }
                        } else {
                            MotionAction::Blocked(None)
                        };
                        self.movement.deltas.push(MotionDelta { entity, action });
                        continue;
                    }
                    let base_speed = locomotor.speed.unwrap_or(0);
                    let factor =
                        self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed);
                    let from = self.movement.anchors[i]
                        .as_ref()
                        .unwrap()
                        .cell()
                        .expect("unit has a ground anchor");
                    let terrain_speed = self
                        .map
                        .as_ref()
                        .and_then(|map| map.cell(self.entities.positions[i].cell_floor()))
                        .and_then(|cell| locomotor.speed_by_land.get(cell.land_type as usize))
                        .copied()
                        .unwrap_or(0);
                    let prop_speed = (i128::from(base_speed) * i128::from(factor)) >> 32;
                    let map = self.map.as_ref().expect("moving entity has map");
                    let slope = if locomotor.uphill_speed_factor == 1_i64 << 32
                        && locomotor.downhill_speed_factor == 1_i64 << 32
                    {
                        1_i64 << 32
                    } else if unit.straight {
                        let mut factor = 1_i64 << 32;
                        straight::trace(
                            self.entities.positions[i],
                            straight::center(to),
                            &mut 1,
                            |a, b| {
                                factor = kinematics::slope_factor(map, locomotor, a, b);
                                false
                            },
                        );
                        factor
                    } else {
                        kinematics::slope_factor(map, locomotor, from, to)
                    };
                    let speed = kinematics::terrain_speed(prop_speed, terrain_speed, slope);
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
                        if let Some(reserved) = unit.reserved_cell() {
                            let actual = self.entities.positions[i].cell_floor();
                            if actual != from && actual != reserved {
                                continue;
                            }
                            let released = if actual == from { reserved } else { from };
                            if shared {
                                let lease = if actual == from {
                                    unit.reserved.unwrap()
                                } else {
                                    placement
                                };
                                self.movement.reservations.release_lease(
                                    &self.movement.occupancy,
                                    lease,
                                    entity,
                                );
                            } else {
                                self.movement.reservations.set(
                                    &self.movement.occupancy,
                                    released,
                                    false,
                                );
                            }
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::ReleaseInvalidReservation { from, actual },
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
                        let target = if shared {
                            slot_center(
                                CellLease {
                                    cell: to,
                                    slot: placement.slot,
                                },
                                access.slots,
                            )
                            .expect("valid current slot")
                        } else {
                            straight::center(to)
                        };
                        let desired_facing = straight::facing(current, target);
                        let current_facing = self.movement.anchors[i].as_ref().unwrap().facing;
                        let (facing, moving, _) = kinematics::turn_and_speed(
                            current_facing,
                            desired_facing,
                            locomotor.turn_rate,
                            locomotor.move_while_turning_angle,
                            speed,
                            locomotor.corner_speed_factor,
                        );
                        let Some(speed) = moving.filter(|speed| *speed > 0) else {
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::Turn(facing),
                            });
                            continue;
                        };
                        let (position, arrived) = straight::step(current, target, speed);
                        let mut crossed = [None; 2];
                        let mut count = 0;
                        let mut contact_target = None;
                        let mut contact_deferred = false;
                        let mut contact_unserviceable = false;
                        let mut yield_request = None;
                        let map = self.map.as_ref().expect("moving entity has map");
                        let clear = straight::trace(current, position, &mut 2, |a, b| {
                            let same_slot_available = !shared
                                || subcell_motion::straight_open(
                                    &self.movement.reservations,
                                    &self.movement.occupancy,
                                    b,
                                    to,
                                    entity,
                                    access,
                                    placement.slot,
                                );
                            if count == crossed.len()
                                || !straight::open_cross(
                                    map,
                                    a,
                                    b,
                                    locomotor.surfaces.0,
                                    &locomotor.speed_by_land,
                                    |cell| {
                                        if shared && cell == b {
                                            !same_slot_available
                                        } else {
                                            self.movement
                                                .reservations
                                                .occupied(&self.movement.occupancy, cell)
                                        }
                                    },
                                )
                            {
                                if !shared
                                    && count == 0
                                    && a == from
                                    && straight::open_cross(
                                        map,
                                        a,
                                        b,
                                        locomotor.surfaces.0,
                                        &locomotor.speed_by_land,
                                        |_| false,
                                    )
                                {
                                    let side = (a.x != b.x && a.y != b.y)
                                        .then_some([
                                            CellCoord { x: a.x, y: b.y },
                                            CellCoord { x: b.x, y: a.y },
                                        ])
                                        .into_iter()
                                        .flatten()
                                        .find(|&cell| {
                                            self.movement
                                                .reservations
                                                .occupied(&self.movement.occupancy, cell)
                                        });
                                    let blocked = side.or_else(|| {
                                        self.movement
                                            .reservations
                                            .occupied(&self.movement.occupancy, b)
                                            .then_some(b)
                                    });
                                    if let Some(blocked) = blocked {
                                        if blocked == b {
                                            let before = contact_budget;
                                            match self.contact_candidates(
                                                entity,
                                                b,
                                                &mut contact_budget,
                                            ) {
                                                Ok(Some(target)) => {
                                                    contact_target = Some((target, b))
                                                }
                                                Err(()) => {
                                                    contact_exhausted = true;
                                                    contact_unserviceable = before == contact_limit;
                                                    contact_deferred = !contact_unserviceable;
                                                }
                                                Ok(None) => {}
                                            }
                                        }
                                        if contact_target.is_none()
                                            && !contact_deferred
                                            && !contact_unserviceable
                                        {
                                            yield_request = Some(YieldRequest {
                                                from: a,
                                                to: b,
                                                blocked,
                                                lookahead: kinematics::lookahead(unit, current, b),
                                            });
                                        }
                                    }
                                }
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
                        let action = if contact_unserviceable {
                            MotionAction::Blocked(None)
                        } else if contact_deferred {
                            MotionAction::ContactDeferred
                        } else if let Some((targets, cell)) = contact_target {
                            MotionAction::Contact { targets, cell }
                        } else if let Some(request) = yield_request {
                            MotionAction::Blocked(Some(request))
                        } else if !clear || !attachments_fit {
                            MotionAction::StraightBlocked
                        } else {
                            if count > 0 {
                                if shared {
                                    let mut previous = placement;
                                    for cell in crossed.into_iter().flatten() {
                                        let lease = CellLease {
                                            cell,
                                            slot: placement.slot,
                                        };
                                        assert!(self.movement.reservations.reserve_lease(
                                            &self.movement.occupancy,
                                            lease,
                                            access,
                                            entity
                                        ));
                                        assert!(self.movement.reservations.release_lease(
                                            &self.movement.occupancy,
                                            previous,
                                            entity
                                        ));
                                        previous = lease;
                                    }
                                } else {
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
                        self.plan_residual(entity, action, current, speed, prop_speed, None);
                        continue;
                    }
                    if unit.retreat {
                        if speed == 0 {
                            continue;
                        }
                        let target =
                            slot_center(placement, access.slots).expect("valid current slot");
                        let (position, arrived) = if shared && from.x != to.x && from.y != to.y {
                            let (position, arrived, _) = subcell_motion::step(
                                self.entities.positions[i],
                                to,
                                from,
                                target,
                                speed,
                            );
                            (position, arrived)
                        } else {
                            straight::step(self.entities.positions[i], target, speed)
                        };
                        if position.cell_floor() != from && position.cell_floor() != to {
                            continue;
                        }
                        if arrived {
                            if shared {
                                self.movement.reservations.release_lease(
                                    &self.movement.occupancy,
                                    unit.reserved.unwrap(),
                                    entity,
                                );
                            } else {
                                self.movement
                                    .reservations
                                    .set(&self.movement.occupancy, to, false);
                            }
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
                        if shared {
                            self.movement.reservations.release_lease(
                                &self.movement.occupancy,
                                unit.reserved.expect("yield reservation"),
                                entity,
                            );
                        } else {
                            self.movement
                                .reservations
                                .set(&self.movement.occupancy, to, false);
                        }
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
                    let (facing, moving, _) = kinematics::turn_and_speed(
                        facing,
                        desired_facing,
                        locomotor.turn_rate,
                        locomotor.move_while_turning_angle,
                        speed,
                        locomotor.corner_speed_factor,
                    );
                    let Some(speed) = moving.filter(|speed| *speed > 0) else {
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::Turn(facing),
                        });
                        continue;
                    };
                    residual_speed = speed;
                    residual_prop_speed = prop_speed;
                    let reserve = unit.reserved.is_none();
                    let side_blocked = (to.x != from.x && to.y != from.y)
                        .then_some([
                            CellCoord { x: to.x, y: from.y },
                            CellCoord { x: from.x, y: to.y },
                        ])
                        .into_iter()
                        .flatten()
                        .find(|&side| {
                            self.movement
                                .reservations
                                .occupied(&self.movement.occupancy, side)
                        });
                    let lease = if !reserve {
                        unit.reserved
                    } else if shared {
                        self.movement.reservations.select_lease(
                            &self.movement.occupancy,
                            to,
                            access,
                            entity,
                            Some(placement.slot),
                        )
                    } else if !self
                        .movement
                        .reservations
                        .occupied(&self.movement.occupancy, to)
                    {
                        Some(CellLease {
                            cell: to,
                            slot: SubSlot::Whole,
                        })
                    } else {
                        None
                    };
                    if reserve && side_blocked.is_none() && lease.is_none() {
                        let before = contact_budget;
                        match self.contact_candidates(entity, to, &mut contact_budget) {
                            Ok(Some(targets)) => MotionAction::Contact { targets, cell: to },
                            Err(()) => {
                                contact_exhausted = true;
                                if before == contact_limit {
                                    MotionAction::Blocked(None)
                                } else {
                                    MotionAction::ContactDeferred
                                }
                            }
                            Ok(None) => MotionAction::Blocked(Some(YieldRequest {
                                from,
                                to,
                                blocked: to,
                                lookahead: kinematics::lookahead(
                                    unit,
                                    self.entities.positions[i],
                                    to,
                                ),
                            })),
                        }
                    } else if reserve && side_blocked.is_some() {
                        MotionAction::Blocked(Some(YieldRequest {
                            from,
                            to,
                            blocked: side_blocked.expect("blocked side"),
                            lookahead: kinematics::lookahead(unit, self.entities.positions[i], to),
                        }))
                    } else {
                        let lease = lease.expect("available destination lease");
                        let movement = &mut self.movement;
                        let target =
                            slot_center(lease, access.slots).expect("valid destination slot");
                        let (position, arrived) = if shared && from.x != to.x && from.y != to.y {
                            let (position, arrived, spent) = subcell_motion::step(
                                self.entities.positions[i],
                                from,
                                to,
                                target,
                                speed,
                            );
                            residual_spent = Some(spent);
                            (position, arrived)
                        } else {
                            straight::step(self.entities.positions[i], target, speed)
                        };
                        if position.cell_floor() != from && position.cell_floor() != to {
                            continue;
                        }
                        if !reserve
                            && side_blocked.is_some()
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
                                if shared {
                                    movement.reservations.reserve_lease(
                                        &movement.occupancy,
                                        lease,
                                        access,
                                        entity,
                                    );
                                } else {
                                    movement.reservations.set(&movement.occupancy, to, true);
                                }
                            }
                            if arrived {
                                if shared {
                                    movement.reservations.release_lease(
                                        &movement.occupancy,
                                        placement,
                                        entity,
                                    );
                                } else {
                                    movement.reservations.set(&movement.occupancy, from, false);
                                }
                            }
                            MotionAction::Travel {
                                to,
                                lease,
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
                self.plan_residual(
                    entity,
                    action,
                    self.entities.positions[i],
                    residual_speed,
                    residual_prop_speed,
                    residual_spent,
                );
            }
        }
        if contact_exhausted {
            self.movement.diagnostics.push(MovementDiagnostic {
                frame: self.frame,
                entity: None,
                kind: MovementDiagnosticKind::ContactBudget,
            });
        }
        contact_limit - contact_budget
    }
}
