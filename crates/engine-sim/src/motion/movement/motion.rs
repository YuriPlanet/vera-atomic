// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn plan_motion(&mut self) -> usize {
        self.plan_motion_with_contact_limit(contact::CONTACT_WORK_PER_FRAME)
    }

    pub(super) fn plan_motion_with_contact_limit(&mut self, contact_limit: usize) -> usize {
        self.movement.passage_budget = contact_limit;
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
                let previous_fraction = self
                    .movement
                    .units
                    .get(entity.slot)
                    .map_or(0, |unit| unit.speed_fraction);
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
                // Passage reads the shared, committed movement-phase prestate;
                // earlier planned moves do not change that view. Lease changes
                // are then arbitrated in slot order after admission succeeds.
                let next = if self.rules.pathfinding.passage_rules.is_empty() {
                    None
                } else {
                    self.movement.units.get(i as u32).and_then(|unit| {
                        if unit.surface_paused()
                            || unit.request.is_some()
                            || unit.arc().is_some_and(motion_wide_arc::is_wide)
                            || (unit.combat_paused() && unit.reserved().is_none())
                        {
                            return None;
                        }
                        if unit.retreat() {
                            return Some((placement.node(), false));
                        }
                        let step = unit.path.front_step()?;
                        let teleport = !step.via_link
                            && unit.reserved().is_none()
                            && self
                                .effective_ground_locomotor(entity)
                                .ok()
                                .flatten()
                                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                                .is_some_and(|locomotor| {
                                    locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                                });
                        if unit.straight() && !step.via_link && !teleport {
                            return None;
                        }
                        Some((step.node, step.via_link || teleport))
                    })
                };
                if let Some((next, destination_only)) = next {
                    let actual = engine_map::SurfaceNode {
                        surface: placement.surface,
                        cell: self.entities.positions[i].cell_floor(),
                    };
                    if next != actual {
                        match self.passage_plan_blocked(
                            entity,
                            next,
                            (!destination_only).then_some(actual),
                        ) {
                            Ok(false) => {}
                            blocked => {
                                contact_exhausted |= blocked.is_err();
                                if self
                                    .movement
                                    .units
                                    .get(i as u32)
                                    .and_then(|unit| unit.reserved())
                                    .is_some()
                                {
                                    self.release_invalid_ground_reservation(
                                        entity, placement, shared,
                                    );
                                } else {
                                    self.movement.deltas.push(MotionDelta {
                                        entity,
                                        action: MotionAction::StraightBlocked,
                                    });
                                }
                                continue;
                            }
                        }
                    }
                }
                let unit = self.movement.units.get(i as u32).expect("active unit");
                // Finish an already reserved cell before pausing between cells.
                if unit.combat_paused() && unit.reserved().is_none() {
                    continue;
                }
                if unit.surface_paused() {
                    let actual = engine_map::SurfaceNode {
                        surface: placement.surface,
                        cell: self.entities.positions[i].cell_floor(),
                    };
                    if self.ground_node_compatible(entity, actual) {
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
                let action = if let Some(step) = unit.path.front_step() {
                    let to = step.node.cell;
                    if step.via_link {
                        let action = self.plan_surface_link(
                            entity,
                            placement,
                            access,
                            step,
                            &mut contact_budget,
                        );
                        self.movement.deltas.push(MotionDelta { entity, action });
                        continue;
                    }
                    let Some(locomotor) = self.effective_ground_locomotor(entity).ok().flatten()
                    else {
                        self.release_invalid_ground_reservation(entity, placement, shared);
                        continue;
                    };
                    let locomotor_id = locomotor;
                    let locomotor = &self.rules.locomotors[locomotor.0 as usize];
                    if locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                        && unit.reserved().is_none()
                    {
                        self.plan_teleport_motion(motion_teleport::TeleportMotion {
                            entity,
                            locomotor_id,
                            to,
                            placement,
                            access,
                            nonexclusive,
                            shared,
                        });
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
                        .and_then(|map| {
                            map.surface_cell(engine_map::SurfaceNode {
                                surface: placement.surface,
                                cell: self.entities.positions[i].cell_floor(),
                            })
                        })
                        .and_then(|cell| locomotor.speed_by_land.get(cell.land_type as usize))
                        .copied()
                        .unwrap_or(0);
                    let nominal_prop_speed = (i128::from(base_speed) * i128::from(factor)) >> 32;
                    let mut prop_speed = nominal_prop_speed;
                    if locomotor.acceleration != 0
                        || locomotor.deceleration != 0
                        || locomotor.slowdown_distance != 0
                    {
                        let goal = unit
                            .chase_destination
                            .or_else(|| unit.orders.front().map(|order| order.points[order.index]));
                        let goal = unit.effective_path_goal(goal.unwrap_or(to));
                        let fraction = if prop_speed > 0 && terrain_speed > 0 {
                            kinematics::ground_speed_fraction(
                                locomotor,
                                unit.speed_fraction,
                                self.entities.positions[i],
                                goal,
                            )
                        } else {
                            0
                        };
                        self.movement
                            .units
                            .get_mut(entity.slot)
                            .unwrap()
                            .speed_fraction = fraction;
                        if prop_speed > 0 && fraction > 0 {
                            prop_speed = ((prop_speed * i128::from(fraction)) >> 32).max(1);
                        }
                    }
                    let unit = self.movement.units.get(entity.slot).expect("active unit");
                    let map = self.map.as_ref().expect("moving entity has map");
                    let slope = if locomotor.uphill_speed_factor == 1_i64 << 32
                        && locomotor.downhill_speed_factor == 1_i64 << 32
                    {
                        1_i64 << 32
                    } else if unit.straight() {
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
                        handoff::approach_slope(map, locomotor, unit, placement, step.node)
                    };
                    let mut speed = kinematics::terrain_speed(prop_speed, terrain_speed, slope);
                    if speed == 0
                        && prop_speed > 0
                        && prop_speed != nominal_prop_speed
                        && kinematics::terrain_speed(nominal_prop_speed, terrain_speed, slope) > 0
                    {
                        speed = 1;
                    }
                    if (locomotor.corner_arc == engine_schema::CornerArc::TwoCellArc
                        || unit.arc().is_some_and(motion_wide_arc::is_wide))
                        && let Some(action) =
                            self.plan_wide_arc(entity, placement, locomotor_id, speed)
                    {
                        handoff::restore_stationary_speed(
                            &mut self.movement,
                            entity,
                            previous_fraction,
                            action,
                        );
                        self.movement.deltas.push(MotionDelta { entity, action });
                        continue;
                    }
                    let delta_start = self.movement.deltas.len();
                    if self.plan_active_arc(
                        entity,
                        locomotor_id,
                        speed,
                        prop_speed,
                        &mut contact_exhausted,
                    ) {
                        handoff::restore_first_stationary_speed(
                            &mut self.movement,
                            entity,
                            previous_fraction,
                            delta_start,
                        );
                        continue;
                    }
                    let unit = self.movement.units.get(entity.slot).expect("active unit");
                    let locomotor = &self.rules.locomotors[locomotor_id.0 as usize];
                    let map = self.map.as_ref().expect("moving entity has map");
                    if unit.straight() && placement.surface.0 != 0 && step.node == placement.node()
                    {
                        if !self.ground_node_compatible(entity, placement.node()) {
                            continue;
                        }
                        let target =
                            slot_center(placement, access.slots).expect("valid current slot");
                        let (position, arrived) =
                            straight::step(self.entities.positions[i], target, speed);
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::Recenter { position, arrived },
                        });
                        continue;
                    }
                    let allows = |cell| {
                        crate::search::clearance_ok(map, cell, locomotor.nav_clearance)
                            && map.cell(cell).is_some_and(|terrain| {
                                terrain.allows_surface(locomotor.surfaces.0)
                                    && locomotor.speed_by_land[usize::from(terrain.land_type)] > 0
                            })
                    };
                    let in_cell = unit.reserved().is_none() && placement.node() == step.node;
                    let invalid_transition = !in_cell
                        && handoff::invalid_transition(
                            self,
                            entity,
                            placement,
                            step.node,
                            unit.straight(),
                            locomotor,
                        );
                    let from_allowed = if placement.surface.0 == 0 {
                        allows(from)
                    } else {
                        self.surface_enabled(placement.node())
                            && map
                                .surface_cell(placement.node())
                                .is_some_and(|terrain| terrain_allows(Some(locomotor), terrain))
                            && (locomotor.nav_clearance <= 1
                                || map.clearance(placement.node()) >= locomotor.nav_clearance)
                    };
                    if !from_allowed || invalid_transition {
                        if let Some(reserved) = unit.reserved_cell() {
                            let actual = self.entities.positions[i].cell_floor();
                            if actual != from && actual != reserved {
                                continue;
                            }
                            let released = if actual == from { reserved } else { from };
                            if shared {
                                let lease = if actual == from {
                                    unit.reserved().unwrap()
                                } else {
                                    placement
                                };
                                self.movement.reservations.release_lease(
                                    &self.movement.occupancy,
                                    lease,
                                    entity,
                                );
                            } else {
                                self.movement.reservations.set_node(
                                    &self.movement.occupancy,
                                    engine_map::SurfaceNode {
                                        surface: placement.surface,
                                        cell: released,
                                    },
                                    false,
                                );
                            }
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::ReleaseInvalidReservation { from, actual },
                            });
                            continue;
                        }
                        if !from_allowed {
                            continue;
                        }
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::StraightBlocked,
                        });
                        handoff::restore_stationary_speed(
                            &mut self.movement,
                            entity,
                            previous_fraction,
                            MotionAction::StraightBlocked,
                        );
                        continue;
                    }
                    if unit.straight() {
                        let delta_start = self.movement.deltas.len();
                        self.plan_straight_motion(
                            motion_straight::StraightMotion {
                                entity,
                                locomotor_id,
                                speed,
                                prop_speed,
                                placement,
                                access,
                                from,
                                to,
                                shared,
                                contact_limit,
                            },
                            &mut contact_budget,
                            &mut contact_exhausted,
                        );
                        handoff::restore_first_stationary_speed(
                            &mut self.movement,
                            entity,
                            previous_fraction,
                            delta_start,
                        );
                        continue;
                    }
                    if unit.retreat() {
                        if speed == 0 {
                            continue;
                        }
                        let target =
                            slot_center(placement, access.slots).expect("valid current slot");
                        let (position, arrived) = if subcell_motion::needs_portal(
                            self.entities.positions[i],
                            target,
                            to,
                            from,
                            shared,
                        ) {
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
                                    unit.reserved().unwrap(),
                                    entity,
                                );
                            } else {
                                self.movement.reservations.set_node(
                                    &self.movement.occupancy,
                                    step.node,
                                    false,
                                );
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
                                unit.reserved().expect("yield reservation"),
                                entity,
                            );
                        } else {
                            self.movement.reservations.set_node(
                                &self.movement.occupancy,
                                step.node,
                                false,
                            );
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
                    let arc = handoff::corner_candidate(
                        unit,
                        self.entities.positions[i],
                        placement,
                        to,
                        locomotor,
                        !shared && !nonexclusive,
                    );
                    let current = self.entities.positions[i];
                    let target =
                        arc.map_or_else(|| straight::center(to), |progress| progress.curve.start);
                    let desired_facing = if !shared && current != target {
                        straight::facing(current, target)
                    } else {
                        match (to.x - from.x, to.y - from.y) {
                            (1, 0) => 0,
                            (1, 1) => 8192,
                            (0, 1) => 16384,
                            (-1, 1) => 24576,
                            (-1, 0) => 32768,
                            (-1, -1) => 40960,
                            (0, -1) => 49152,
                            (1, -1) => 57344,
                            (0, 0) => self.movement.anchors[i].as_ref().unwrap().facing,
                            _ => unreachable!("path moves to a neighboring cell"),
                        }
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
                        handoff::restore_stationary_speed(
                            &mut self.movement,
                            entity,
                            previous_fraction,
                            MotionAction::Turn(facing),
                        );
                        self.movement.deltas.push(MotionDelta {
                            entity,
                            action: MotionAction::Turn(facing),
                        });
                        continue;
                    };
                    residual_speed = speed;
                    residual_prop_speed = prop_speed;
                    let reserve = unit.reserved().is_none() && !in_cell;
                    let side_blocked = (self.rules.pathfinding.corner_mode
                        == engine_schema::CornerMode::Strict
                        && to.x != from.x
                        && to.y != from.y)
                        .then_some([
                            CellCoord { x: to.x, y: from.y },
                            CellCoord { x: from.x, y: to.y },
                        ])
                        .into_iter()
                        .flatten()
                        .find(|&side| {
                            self.movement.reservations.occupied_node(
                                &self.movement.occupancy,
                                engine_map::SurfaceNode {
                                    surface: placement.surface,
                                    cell: side,
                                },
                            )
                        });
                    let lease = if in_cell {
                        Some(placement)
                    } else if !reserve {
                        unit.reserved()
                    } else if shared {
                        self.movement.reservations.select_lease_node(
                            &self.movement.occupancy,
                            step.node,
                            access,
                            entity,
                            Some(placement.slot),
                        )
                    } else if !self
                        .movement
                        .reservations
                        .occupied_node(&self.movement.occupancy, step.node)
                    {
                        Some(CellLease {
                            surface: placement.surface,
                            cell: to,
                            slot: SubSlot::Whole,
                        })
                    } else {
                        None
                    };
                    if reserve && side_blocked.is_none() && lease.is_none() {
                        let before = contact_budget;
                        match self.contact_candidates_node(entity, step.node, &mut contact_budget) {
                            Ok(Some(targets)) => MotionAction::Contact {
                                targets,
                                node: step.node,
                                via_link: false,
                            },
                            Err(()) => {
                                contact_exhausted = true;
                                if before == contact_limit {
                                    MotionAction::Blocked(None)
                                } else {
                                    MotionAction::ContactDeferred
                                }
                            }
                            Ok(None) => MotionAction::Blocked(Some(YieldRequest {
                                from: placement.node(),
                                to: step.node,
                                blocked: step.node,
                                lookahead: kinematics::lookahead(
                                    unit,
                                    self.entities.positions[i],
                                    step.node,
                                ),
                            })),
                        }
                    } else if reserve && side_blocked.is_some() {
                        MotionAction::Blocked(Some(YieldRequest {
                            from: placement.node(),
                            to: step.node,
                            blocked: engine_map::SurfaceNode {
                                surface: placement.surface,
                                cell: side_blocked.expect("blocked side"),
                            },
                            lookahead: kinematics::lookahead(
                                unit,
                                self.entities.positions[i],
                                step.node,
                            ),
                        }))
                    } else {
                        let lease = lease.expect("available destination lease");
                        let target = if shared {
                            slot_center(lease, access.slots).expect("valid destination slot")
                        } else {
                            target
                        };
                        let direct = if shared {
                            Some(subcell_motion::loose_step(
                                self,
                                subcell_motion::DirectTravel {
                                    entity,
                                    from,
                                    to,
                                    current: self.entities.positions[i],
                                    target,
                                    speed,
                                    locomotor: locomotor_id,
                                    surface: placement.surface,
                                },
                            ))
                        } else {
                            None
                        };
                        let movement = &mut self.movement;
                        let direct = subcell_motion::charge_direct(movement, direct);
                        let (position, arrived) = if let Some(direct) = &direct {
                            (direct.position, direct.arrived)
                        } else if subcell_motion::needs_portal(
                            self.entities.positions[i],
                            target,
                            from,
                            to,
                            shared,
                        ) {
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
                                let z = self
                                    .map
                                    .as_ref()
                                    .and_then(|map| {
                                        map.surface_cell(engine_map::SurfaceNode {
                                            surface: placement.surface,
                                            cell: position.cell_floor(),
                                        })
                                    })
                                    .map(|cell| {
                                        crate::world::entity_view::terrain_height(cell, position)
                                    })
                                    .expect("ground movement stays on terrain");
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
                            subcell_motion::stage_direct(movement, direct);
                            handoff::stage_leases(
                                movement,
                                entity,
                                access,
                                (placement, lease),
                                (reserve, !in_cell && position.cell_floor() == to),
                                shared,
                            );
                            MotionAction::Travel {
                                to,
                                lease,
                                position,
                                facing,
                                reserve,
                                arrived,
                                begin_arc: arc.filter(|_| arrived),
                            }
                        }
                    }
                } else {
                    MotionAction::Ready
                };
                handoff::restore_stationary_speed(
                    &mut self.movement,
                    entity,
                    previous_fraction,
                    action,
                );
                self.movement.deltas.push(MotionDelta { entity, action });
                let initial_facing = self.movement.anchors[i].as_ref().unwrap().facing;
                let remaining_turn = match action {
                    MotionAction::Travel { facing, .. } | MotionAction::Straight { facing, .. } => {
                        self.effective_ground_locomotor(entity)
                            .ok()
                            .flatten()
                            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                            .map_or(0, |locomotor| {
                                kinematics::remaining_turn(
                                    locomotor.turn_rate,
                                    initial_facing,
                                    facing,
                                )
                            })
                    }
                    _ => 0,
                };
                if placement.surface.0 == 0
                    && matches!(
                        self.movement.units.get(entity.slot).unwrap().path,
                        route::Route::Flat(_)
                    )
                {
                    self.plan_residual(
                        entity,
                        action,
                        self.entities.positions[i],
                        residual_speed,
                        residual_prop_speed,
                        (
                            residual_spent,
                            &mut contact_exhausted,
                            0,
                            1_i64 << 32,
                            remaining_turn,
                        ),
                    );
                }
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
