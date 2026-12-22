// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) struct StraightMotion {
    pub entity: SlotHandle,
    pub locomotor_id: engine_schema::LocomotorId,
    pub speed: i64,
    pub prop_speed: i128,
    pub placement: CellLease,
    pub access: GroundAccess,
    pub from: CellCoord,
    pub to: CellCoord,
    pub shared: bool,
    pub contact_limit: usize,
}

impl Sim {
    pub(super) fn plan_straight_motion(
        &mut self,
        input: StraightMotion,
        contact_budget: &mut usize,
        contact_exhausted: &mut bool,
    ) {
        let StraightMotion {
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
        } = input;
        let i = entity.slot as usize;
        let unit = self.movement.units.get(entity.slot).expect("active unit");
        let locomotor = &self.rules.locomotors[locomotor_id.0 as usize];
        if speed == 0 {
            return;
        }
        let current = self.entities.positions[i];
        let target = if shared {
            slot_center(
                CellLease {
                    surface: engine_map::SurfaceId(0),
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
            locomotor.turn_step(),
            locomotor.move_while_turning_angle,
            speed,
            locomotor.corner_speed_factor,
        );
        let Some(speed) = moving.filter(|speed| *speed > 0) else {
            self.movement.deltas.push(MotionDelta {
                entity,
                action: MotionAction::Turn(facing),
            });
            return;
        };
        let (position, arrived) = straight::step(current, target, speed);
        let mut crossed = [None; 2];
        let mut count = 0;
        let mut contact_target = None;
        let mut contact_deferred = false;
        let mut contact_unserviceable = false;
        let mut yield_request = None;
        let mut passage_budget = self.movement.passage_budget;
        let passage_before = passage_budget;
        let mut passage_exhausted = false;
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
            let from_node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: a,
            };
            let to_node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: b,
            };
            if !self.rules.pathfinding.passage_rules.is_empty() {
                match self.passage_cross_blocked(entity, from_node, to_node, &mut passage_budget) {
                    Ok(false) => {}
                    Ok(true) => return false,
                    Err(()) => {
                        passage_exhausted = true;
                        return false;
                    }
                }
            }
            if !self.path_cross_playable(entity, from_node, to_node) {
                return false;
            }
            if count == crossed.len()
                || !straight::open_cross_configured(
                    map,
                    a,
                    b,
                    locomotor.surfaces.0,
                    &locomotor.speed_by_land,
                    (locomotor.nav_clearance, self.rules.pathfinding.corner_mode),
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
                    && straight::open_cross_configured(
                        map,
                        a,
                        b,
                        locomotor.surfaces.0,
                        &locomotor.speed_by_land,
                        (locomotor.nav_clearance, self.rules.pathfinding.corner_mode),
                        |_| false,
                    )
                {
                    let side = (self.rules.pathfinding.corner_mode
                        == engine_schema::CornerMode::Strict
                        && a.x != b.x
                        && a.y != b.y)
                        .then_some([CellCoord { x: a.x, y: b.y }, CellCoord { x: b.x, y: a.y }])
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
                            let before = *contact_budget;
                            match self.contact_candidates(entity, b, contact_budget) {
                                Ok(Some(target)) => contact_target = Some((target, b)),
                                Err(()) => {
                                    *contact_exhausted = true;
                                    contact_unserviceable = before == contact_limit;
                                    contact_deferred = !contact_unserviceable;
                                }
                                Ok(None) => {}
                            }
                        }
                        if contact_target.is_none() && !contact_deferred && !contact_unserviceable {
                            yield_request = Some(YieldRequest {
                                from: engine_map::SurfaceNode {
                                    surface: engine_map::SurfaceId(0),
                                    cell: a,
                                },
                                to: engine_map::SurfaceNode {
                                    surface: engine_map::SurfaceId(0),
                                    cell: b,
                                },
                                blocked: engine_map::SurfaceNode {
                                    surface: engine_map::SurfaceId(0),
                                    cell: blocked,
                                },
                                lookahead: kinematics::lookahead(
                                    unit,
                                    current,
                                    engine_map::SurfaceNode {
                                        surface: engine_map::SurfaceId(0),
                                        cell: b,
                                    },
                                ),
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
        self.movement.passage_budget = passage_budget;
        self.movement.work.passage_checks += passage_before - passage_budget;
        *contact_exhausted |= passage_exhausted;
        let destination = position.cell_floor();
        let attachments_fit = if !clear {
            false
        } else if self.entities.attachment_children.get(entity.slot).is_none() {
            true
        } else {
            let z = map
                .cell(destination)
                .map(|cell| crate::world::entity_view::terrain_height(cell, position))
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
            MotionAction::Contact {
                targets,
                node: engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell,
                },
                via_link: false,
            }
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
                            surface: engine_map::SurfaceId(0),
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
                    self.movement
                        .reservations
                        .set(&self.movement.occupancy, from, false);
                    for cell in crossed.into_iter().flatten() {
                        self.movement
                            .reservations
                            .set(&self.movement.occupancy, cell, true);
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
        let turn_left = match action {
            MotionAction::Straight { facing, .. } => {
                kinematics::remaining_turn(locomotor.turn_step(), current_facing, facing)
            }
            _ => 0,
        };
        self.plan_residual(
            entity,
            action,
            current,
            speed,
            prop_speed,
            (None, contact_exhausted, 0, 1_i64 << 32, turn_left),
        );
    }
}
