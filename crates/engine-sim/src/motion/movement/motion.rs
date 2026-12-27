// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod planning;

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
                if self.recovering(entity) || horizon::look_ahead(self, entity) {
                    continue;
                }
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
                if !self.plan_passage_admission(entity, placement, shared, &mut contact_exhausted) {
                    continue;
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
                    // A neighboring plane change uses the same speed, turn and
                    // two-lease handoff as an ordinary ground step.
                    if step.via_link
                        && placement.node() != step.node
                        && !self.walks_link(placement.node(), step.node)
                    {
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
                    if !step.via_link
                        && locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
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
                    let base_speed = locomotor.speed_per_tick.unwrap_or(0);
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
                    if locomotor.accel_fraction != 0
                        || locomotor.brake_fraction != 0
                        || locomotor.slowdown_distance != 0
                        || locomotor.response.suspension.is_some()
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
                            .min(self.speed_ceiling(entity, locomotor))
                        } else {
                            0
                        };
                        self.movement
                            .units
                            .get_mut(entity.slot)
                            .unwrap()
                            .speed_fraction = fraction;
                        if fraction == 0 {
                            prop_speed = 0;
                        } else if prop_speed > 0 {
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
                    if unit.straight() && step.node == placement.node() {
                        let entry = self.cast_entry_cell(entity);
                        if entry.is_some()
                            || placement.surface.0 != 0
                            || self.entities.positions[i].cell_floor() != placement.cell
                        {
                            if self.ground_node_compatible(entity, placement.node()) {
                                let home = slot_center(placement, access.slots)
                                    .expect("valid current slot");
                                let dest = entry.map_or(home, straight::center);
                                let facing = self.movement.anchors[i].as_ref().unwrap().facing;
                                let current = self.entities.positions[i];
                                let action = kinematics::anchored_step(
                                    locomotor, facing, current, dest, speed,
                                );
                                self.movement.deltas.push(MotionDelta { entity, action });
                            }
                            continue;
                        }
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
                        && if step.via_link {
                            !self.surface_link_valid(
                                entity,
                                placement,
                                CellLease {
                                    surface: step.node.surface,
                                    cell: to,
                                    slot: placement.slot,
                                },
                            )
                        } else {
                            handoff::invalid_transition(
                                self,
                                entity,
                                placement,
                                step.node,
                                unit.straight(),
                                locomotor,
                            )
                        };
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
                        !shared && !nonexclusive && !step.via_link,
                    );
                    let current = self.entities.positions[i];
                    let target =
                        arc.map_or_else(|| straight::center(to), |progress| progress.curve.start);
                    let reserve = unit.reserved().is_none() && !in_cell;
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
                            surface: step.node.surface,
                            cell: to,
                            slot: SubSlot::Whole,
                        })
                    } else {
                        None
                    };
                    let diagonal = from.x != to.x && from.y != to.y;
                    let mut early_probe = if shared && diagonal {
                        lease
                            .and_then(|lease| slot_center(lease, access.slots))
                            .map(|target| {
                                subcell_motion::loose_step(
                                    self,
                                    subcell_motion::DirectTravel {
                                        entity,
                                        from,
                                        to,
                                        current,
                                        target,
                                        speed,
                                        locomotor: locomotor_id,
                                        surface: placement.surface,
                                    },
                                )
                            })
                    } else {
                        None
                    };
                    let facing_target = if shared
                        && self.rules.pathfinding.corner_mode == engine_schema::CornerMode::Loose
                        && (!diagonal
                            || early_probe
                                .as_ref()
                                .is_some_and(|probe| probe.step.is_some()))
                    {
                        lease.and_then(|lease| slot_center(lease, access.slots))
                    } else if !shared {
                        Some(target)
                    } else {
                        None
                    };
                    let desired_facing =
                        if let Some(target) = facing_target.filter(|p| *p != current) {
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
                    let unturned_speed = speed;
                    let (facing, moving, _) = kinematics::turn_and_speed(
                        facing,
                        desired_facing,
                        locomotor.turn_step(),
                        locomotor.move_while_turning_angle,
                        speed,
                        locomotor.corner_speed_factor,
                    );
                    let Some(speed) = moving.filter(|speed| *speed > 0) else {
                        subcell_motion::charge_direct(&mut self.movement, early_probe.take());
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
                    residual_speed = if step.via_link { 0 } else { speed };
                    residual_prop_speed = prop_speed;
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
                    if reserve && side_blocked.is_none() && lease.is_none() {
                        let before = contact_budget;
                        match self.contact_candidates_node(entity, step.node, &mut contact_budget) {
                            Ok(Some(targets)) => MotionAction::Contact {
                                targets,
                                node: step.node,
                                via_link: step.via_link,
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
                        let travel = subcell_motion::DirectTravel {
                            entity,
                            from,
                            to,
                            current: self.entities.positions[i],
                            target,
                            speed,
                            locomotor: locomotor_id,
                            surface: placement.surface,
                        };
                        let geometry = if let Some(mut probe) = early_probe {
                            if speed != unturned_speed {
                                subcell_motion::resize_probe(self, travel, &mut probe);
                            }
                            step_core::prepare_geometry_with_probe(travel, shared, Some(probe))
                        } else {
                            step_core::prepare_geometry(self, travel, shared)
                        };
                        let geometry = step_core::finish_geometry(&mut self.movement, geometry);
                        let position = geometry.position;
                        let arrived = geometry.arrived;
                        residual_spent = geometry.spent;
                        if position.cell_floor() != from
                            && position.cell_floor() != to
                            && geometry
                                .direct
                                .as_ref()
                                .and_then(|step| step.side_lease)
                                .is_none()
                        {
                            continue;
                        }
                        if !reserve
                            && side_blocked.is_some()
                            && self.entities.positions[i].cell_floor() == from
                            && position.cell_floor() != from
                        {
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::BeginRetreat,
                            });
                            continue;
                        }
                        let attachments_fit = self.attachment_fits_motion(
                            entity,
                            if position.cell_floor() == to {
                                lease.surface
                            } else {
                                placement.surface
                            },
                            position,
                            facing,
                        );
                        if !attachments_fit {
                            MotionAction::Blocked(None)
                        } else {
                            step_core::stage_travel(
                                &mut self.movement,
                                geometry.direct,
                                step_core::TravelCommit {
                                    entity,
                                    access,
                                    source: placement,
                                    destination: lease,
                                    target: to,
                                    reserve,
                                    crossed: !in_cell && position.cell_floor() == to,
                                    shared,
                                    position,
                                    facing,
                                    arrived,
                                    arc,
                                },
                            )
                        }
                    }
                } else {
                    MotionAction::Ready
                };
                self.finish_motion_plan(
                    entity,
                    previous_fraction,
                    action,
                    (residual_speed, residual_prop_speed, residual_spent),
                    &mut contact_exhausted,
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
