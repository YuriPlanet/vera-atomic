// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded continuation of a successfully reached path point within one frame.
use super::*;

impl Sim {
    pub(super) fn plan_residual(
        &mut self,
        entity: SlotHandle,
        first: MotionAction,
        initial: Position,
        speed: i64,
        prop_speed: i128,
        (spent_override, contact_exhausted, path_skip, time_budget, turn_left): (
            Option<u128>,
            &mut bool,
            usize,
            i64,
            u16,
        ),
    ) {
        if let MotionAction::Travel {
            position,
            facing,
            arrived: true,
            begin_arc: Some(progress),
            ..
        } = first
        {
            if facing != progress.curve.facing(progress.t) {
                return;
            }
            let locomotor = self
                .effective_ground_locomotor(entity)
                .ok()
                .flatten()
                .and_then(|id| self.rules.locomotors.get(id.0 as usize));
            if let Some(locomotor) = locomotor.filter(|l| l.carry_over_residual)
                && speed > 0
            {
                let dx = i128::from(position.x.to_bits()) - i128::from(initial.x.to_bits());
                let dy = i128::from(position.y.to_bits()) - i128::from(initial.y.to_bits());
                let squared = (dx * dx + dy * dy) as u128;
                let root = squared.isqrt();
                let spent = spent_override.unwrap_or(root + u128::from(root * root != squared));
                let used = (spent * time_budget.max(0) as u128).div_ceil(speed as u128);
                let time_left = time_budget.saturating_sub(used.min(i64::MAX as u128) as i64);
                let terrain = self
                    .map
                    .as_ref()
                    .and_then(|map| map.cell(progress.cell))
                    .map_or(0, |cell| {
                        locomotor.speed_by_land[usize::from(cell.land_type)]
                    });
                let base = kinematics::terrain_speed(prop_speed, terrain, 1_i64 << 32);
                let base = ((i128::from(base) * i128::from(locomotor.corner_speed_factor)) >> 32)
                    .max(i128::from(base > 0)) as i64;
                let left = ((i128::from(base) * i128::from(time_left)) >> 32) as i64;
                if left > 0
                    && let Some((action, remaining)) =
                        self.plan_arc_step(entity, progress, left, turn_left)
                {
                    self.movement.deltas.push(MotionDelta { entity, action });
                    let remaining_turn = match action {
                        MotionAction::ArcAdvance { facing: next, .. } => {
                            kinematics::remaining_turn(turn_left, facing, next)
                        }
                        _ => 0,
                    };
                    self.plan_residual(
                        entity,
                        action,
                        position,
                        left,
                        prop_speed,
                        (
                            Some((left - remaining).max(0) as u128),
                            contact_exhausted,
                            path_skip,
                            time_left,
                            remaining_turn,
                        ),
                    );
                }
            }
            return;
        }
        let (from, at, facing, arrived, first_lease) = match first {
            MotionAction::Travel {
                to,
                lease,
                position,
                facing,
                arrived,
                begin_arc: None,
                ..
            } => (to, position, facing, arrived, lease),
            MotionAction::ArcAdvance {
                position,
                facing,
                progress,
                arrived,
            } => (
                progress.cell,
                position,
                facing,
                arrived,
                CellLease {
                    surface: engine_map::SurfaceId(0),
                    cell: progress.cell,
                    slot: SubSlot::Whole,
                },
            ),
            MotionAction::Straight {
                to,
                position,
                facing,
                arrived,
                ..
            } => (
                to,
                position,
                facing,
                arrived,
                CellLease {
                    surface: engine_map::SurfaceId(0),
                    cell: to,
                    slot: self.movement.anchors[entity.slot as usize]
                        .as_ref()
                        .and_then(|anchor| anchor.placement)
                        .map_or(SubSlot::Whole, |lease| lease.slot),
                },
            ),
            _ => return,
        };
        if !arrived || speed <= 0 {
            return;
        }
        let Some(unit) = self.movement.units.get(entity.slot) else {
            return;
        };
        if unit.combat_paused()
            || unit.retreat()
            || unit.request.is_some()
            || unit.orders.front().is_some_and(|order| {
                matches!(
                    order.kind,
                    OrderKind::YieldPending | OrderKind::Yielding | OrderKind::Stopping
                )
            })
        {
            return;
        }
        let Some(to) = arc_chain::next_step(unit, path_skip, first_lease) else {
            return;
        };
        let ground = engine_map::SurfaceId(0);
        if !self.path_cross_playable(
            entity,
            engine_map::SurfaceNode {
                surface: ground,
                cell: from,
            },
            engine_map::SurfaceNode {
                surface: ground,
                cell: to,
            },
        ) {
            return;
        }
        let Some(id) = self.effective_ground_locomotor(entity).ok().flatten() else {
            return;
        };
        let locomotor = &self.rules.locomotors[id.0 as usize];
        if !locomotor.carry_over_residual
            || locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
        {
            return;
        }
        let dx = i128::from(at.x.to_bits()) - i128::from(initial.x.to_bits());
        let dy = i128::from(at.y.to_bits()) - i128::from(initial.y.to_bits());
        let squared = (dx * dx + dy * dy) as u128;
        let root = squared.isqrt();
        let spent = spent_override.unwrap_or(root + u128::from(root * root != squared));
        // Convert the first segment to used frame time before applying a new corner factor.
        let used_time =
            ((spent as i128 * i128::from(time_budget)) + i128::from(speed) - 1) / i128::from(speed);
        let time_left = (i128::from(time_budget) - used_time).max(0);
        let terrain_speed = self
            .map
            .as_ref()
            .and_then(|map| map.cell(at.cell_floor()))
            .and_then(|cell| locomotor.speed_by_land.get(cell.land_type as usize))
            .copied()
            .unwrap_or(0);
        let map = self.map.as_ref().expect("moving entity has map");
        let slope_factor = kinematics::slope_factor(map, locomotor, from, to);
        let next_base = i128::from(kinematics::terrain_speed(
            prop_speed,
            terrain_speed,
            slope_factor,
        ));
        let left = ((next_base * time_left) >> 32) as i64;
        if left <= 0 {
            return;
        }
        let shared = matches!(first_lease.slot, SubSlot::Shared(_));
        let straight_segment = !shared && kinematics::is_straight(from, to);
        let next = engine_map::SurfaceNode {
            surface: first_lease.surface,
            cell: to,
        };
        let budget = turn_left;
        let access = self.ground_access(entity);
        let next_lease = if shared {
            let Some(lease) = self.movement.reservations.select_lease(
                &self.movement.occupancy,
                to,
                access,
                entity,
                Some(first_lease.slot),
            ) else {
                return;
            };
            lease
        } else {
            CellLease {
                surface: engine_map::SurfaceId(0),
                cell: to,
                slot: SubSlot::Whole,
            }
        };
        let arc = if !shared
            && !straight_segment
            && locomotor.corner_arc != engine_schema::CornerArc::None
            && !self.movement.anchors[entity.slot as usize]
                .as_ref()
                .is_some_and(|anchor| anchor.nonexclusive)
        {
            unit.path
                .steps()
                .nth(path_skip + 2)
                .filter(|step| !step.via_link && step.node.surface == first_lease.surface)
                .and_then(|step| {
                    corner_arc::candidate(from, to, step.node.cell, at, locomotor.corner_arc_radius)
                })
        } else {
            None
        };
        let slot_target = slot_center(
            next_lease,
            if shared {
                access.slots
            } else {
                engine_schema::SubCellSlots::One
            },
        )
        .expect("valid slot");
        let target = arc.map_or(slot_target, |progress| progress.curve.start);
        let desired = straight::facing(at, target);
        let (next_facing, next_speed, _) = kinematics::turn_and_speed(
            facing,
            desired,
            budget,
            locomotor.move_while_turning_angle,
            left,
            locomotor.corner_speed_factor,
        );
        let Some(next_speed) = next_speed.filter(|speed| *speed > 0) else {
            if next_facing != facing {
                self.movement.deltas.push(MotionDelta {
                    entity,
                    action: MotionAction::Turn(next_facing),
                });
            }
            return;
        };
        let map = self.map.as_ref().expect("moving entity has map");
        let allows = |cell| {
            crate::search::clearance_ok(map, cell, locomotor.nav_clearance)
                && map.cell(cell).is_some_and(|terrain| {
                    terrain.allows_surface(locomotor.surfaces.0)
                        && locomotor.speed_by_land[usize::from(terrain.land_type)] > 0
                })
        };
        if !allows(from) {
            return;
        }
        let direct = if shared {
            Some(subcell_motion::loose_step(
                self,
                subcell_motion::DirectTravel {
                    entity,
                    from,
                    to,
                    current: at,
                    target,
                    speed: next_speed,
                    locomotor: id,
                    surface: first_lease.surface,
                },
            ))
        } else {
            None
        };
        let direct = subcell_motion::charge_direct(&mut self.movement, direct);
        let (position, reached) = if let Some(direct) = &direct {
            (direct.position, direct.arrived)
        } else if subcell_motion::needs_portal(at, target, from, to, shared) {
            let (position, reached, _) = subcell_motion::step(at, from, to, target, next_speed);
            (position, reached)
        } else {
            straight::step(at, target, next_speed)
        };
        let destination = position.cell_floor();
        if self.entities.attachment_children.get(entity.slot).is_some() {
            let Some(terrain) = map.cell(destination) else {
                return;
            };
            if !topology::attachment_positions_representable(
                &self.rules,
                &self.entities,
                entity,
                SpatialPose {
                    position,
                    z: crate::world::entity_view::terrain_height(terrain, position),
                    layer: self.entities.layers[entity.slot as usize],
                    surface_id: self.entities.surfaces[entity.slot as usize],
                },
                next_facing,
            ) {
                return;
            }
        }
        if !straight_segment && direct.is_none() && !self.rules.pathfinding.passage_rules.is_empty()
        {
            let from_node = engine_map::SurfaceNode {
                surface: first_lease.surface,
                cell: from,
            };
            let before = self.movement.passage_budget;
            let mut remaining = before;
            let blocked = self.passage_cross_blocked(entity, from_node, next, &mut remaining);
            self.movement.passage_budget = remaining;
            self.movement.work.passage_checks += before - remaining;
            match blocked {
                Ok(false) => {}
                Ok(true) if destination == from => {
                    // Spend time inside the retained cell without reserving the blocked one.
                    self.movement.deltas.push(MotionDelta {
                        entity,
                        action: MotionAction::Straight {
                            from,
                            to: from,
                            position,
                            facing: next_facing,
                            arrived: false,
                            crossed: [None; 2],
                        },
                    });
                    return;
                }
                Ok(true) => return,
                Err(()) => {
                    *contact_exhausted = true;
                    return;
                }
            }
        }
        let action = if straight_segment {
            let mut crossed = [None; 2];
            let mut count = 0;
            let mut passage_budget = self.movement.passage_budget;
            let passage_before = passage_budget;
            let mut passage_exhausted = false;
            let clear = straight::trace(at, position, &mut 2, |a, b| {
                if !self.rules.pathfinding.passage_rules.is_empty() {
                    let node = engine_map::SurfaceNode {
                        surface: ground,
                        cell: b,
                    };
                    let from_node = engine_map::SurfaceNode {
                        surface: ground,
                        cell: a,
                    };
                    match self.passage_cross_blocked(entity, from_node, node, &mut passage_budget) {
                        Ok(false) => {}
                        Ok(true) => return false,
                        Err(()) => {
                            passage_exhausted = true;
                            return false;
                        }
                    }
                }
                if !self.path_cross_playable(
                    entity,
                    engine_map::SurfaceNode {
                        surface: ground,
                        cell: a,
                    },
                    engine_map::SurfaceNode {
                        surface: ground,
                        cell: b,
                    },
                ) || count == crossed.len()
                    || !straight::open_cross_configured(
                        map,
                        a,
                        b,
                        locomotor.surfaces.0,
                        &locomotor.speed_by_land,
                        (locomotor.nav_clearance, self.rules.pathfinding.corner_mode),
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
            self.movement.passage_budget = passage_budget;
            self.movement.work.passage_checks += passage_before - passage_budget;
            *contact_exhausted |= passage_exhausted;
            if !clear {
                return;
            }
            if count > 0 {
                self.movement
                    .reservations
                    .set(&self.movement.occupancy, from, false);
                for cell in crossed.into_iter().flatten() {
                    self.movement
                        .reservations
                        .set(&self.movement.occupancy, cell, true);
                }
            }
            MotionAction::Straight {
                from,
                to: destination,
                position,
                facing: next_facing,
                arrived: reached,
                crossed,
            }
        } else {
            if !straight::open_cross_configured(
                map,
                from,
                to,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
                (locomotor.nav_clearance, self.rules.pathfinding.corner_mode),
                |_| false,
            ) {
                return;
            }
            if self.rules.pathfinding.corner_mode == engine_schema::CornerMode::Strict
                && to.x != from.x
                && to.y != from.y
            {
                for side in [
                    CellCoord { x: from.x, y: to.y },
                    CellCoord { x: to.x, y: from.y },
                ] {
                    if !allows(side)
                        || self
                            .movement
                            .reservations
                            .occupied(&self.movement.occupancy, side)
                    {
                        return;
                    }
                }
            }
            if !shared
                && self
                    .movement
                    .reservations
                    .occupied(&self.movement.occupancy, to)
            {
                return;
            }
            if destination != from && destination != to {
                return;
            }
            subcell_motion::stage_direct(&mut self.movement, direct);
            handoff::stage_leases(
                &mut self.movement,
                entity,
                access,
                (first_lease, next_lease),
                (true, destination == to),
                shared,
            );
            MotionAction::Travel {
                to,
                lease: next_lease,
                position,
                facing: next_facing,
                reserve: true,
                arrived: reached,
                begin_arc: arc.filter(|_| reached),
            }
        };
        self.movement.deltas.push(MotionDelta { entity, action });
        if matches!(
            action,
            MotionAction::Travel {
                begin_arc: Some(_),
                ..
            }
        ) {
            self.plan_residual(
                entity,
                action,
                at,
                next_speed,
                prop_speed,
                (
                    None,
                    contact_exhausted,
                    path_skip + 1,
                    time_left as i64,
                    kinematics::remaining_turn(turn_left, facing, next_facing),
                ),
            );
        }
    }
}
