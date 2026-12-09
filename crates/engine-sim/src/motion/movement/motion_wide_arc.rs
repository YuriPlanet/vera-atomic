// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Two-cell curve admission and cell crossings. A curve owns only the cell
//! under its pose. The frame reservation plane arbitrates its next crossing.

use super::*;
use crate::search::SearchProfile;
use engine_map::SurfaceNode;

const END: u64 = 1_u64 << 32;
const ONE_OCTANT: u16 = 8192;

#[derive(Clone, Copy)]
pub(super) struct Traversal {
    progress: corner_arc::ArcProgress,
    position: Position,
    height: SimFixed,
    facing: u16,
    crossed: [Option<CellCoord>; 4],
    consumed: u8,
}

pub(super) fn is_wide(progress: corner_arc::ArcProgress) -> bool {
    progress.curve.start.cell_floor() != progress.cell
}

struct Admission<'a> {
    sim: &'a Sim,
    entity: SlotHandle,
    occupied: SurfaceNode,
    reserved: Option<CellLease>,
    map: &'a StaticMap,
    profile: SearchProfile<'a>,
    terrain: engine_map::TerrainCell,
    planned: Option<[CellCoord; 3]>,
}

impl Admission<'_> {
    fn node(&self, cell: CellCoord) -> SurfaceNode {
        SurfaceNode {
            cell,
            ..self.occupied
        }
    }

    fn open(&self, cell: CellCoord) -> bool {
        let node = self.node(cell);
        self.sim.surface_enabled(node)
            && self.map.surface_cell(node).is_some_and(|terrain| {
                terrain.height == self.terrain.height
                    && terrain.land_type == self.terrain.land_type
                    && terrain.allows_surface(self.profile.surfaces)
                    && (self.profile.nav_clearance <= 1
                        || self.map.clearance(node) >= self.profile.nav_clearance)
            })
            && (node == self.occupied
                || self.reserved.is_some_and(|lease| lease.node() == node)
                || !self
                    .sim
                    .movement
                    .reservations
                    .occupied_node(&self.sim.movement.occupancy, node))
    }

    fn cross(&self, from: CellCoord, to: CellCoord, budget: &mut usize) -> bool {
        let (from, to) = (self.node(from), self.node(to));
        self.sim.path_cross_playable(self.entity, from, to)
            && crate::search::can_cross_surface(self.map, from, to, &self.profile, &|node| {
                self.sim.surface_enabled(node)
            })
            && (self.sim.rules.pathfinding.passage_rules.is_empty()
                || !self
                    .sim
                    .passage_cross_blocked(self.entity, from, to, budget)
                    .unwrap_or(true))
            && (self.profile.corner_mode != engine_schema::CornerMode::Strict
                || from.cell.x == to.cell.x
                || from.cell.y == to.cell.y
                || (self.open(CellCoord {
                    x: from.cell.x,
                    y: to.cell.y,
                }) && self.open(CellCoord {
                    x: to.cell.x,
                    y: from.cell.y,
                })))
    }

    /// Every possible crossed face on a sub-curve must be safe. This accounts
    /// for the curved area between chord endpoints as well as their cells.
    fn envelope(&self, curve: corner_arc::CornerArc, lo: u64, hi: u64, budget: &mut usize) -> bool {
        let (min, max) = curve.bounds(lo, hi);
        let (min, max) = (min.cell_floor(), max.cell_floor());
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let here = CellCoord { x, y };
                if !self.open(here) || self.planned.is_some_and(|cells| !cells.contains(&here)) {
                    return false;
                }
                let dx = curve.start.x.to_bits().cmp(&curve.end.x.to_bits());
                let dy = curve.start.y.to_bits().cmp(&curve.end.y.to_bits());
                if x < max.x {
                    let next = CellCoord { x: x + 1, y };
                    let (from, to) = if dx.is_gt() {
                        (next, here)
                    } else {
                        (here, next)
                    };
                    if !self.cross(from, to, budget) {
                        return false;
                    }
                }
                if y < max.y {
                    let next = CellCoord { x, y: y + 1 };
                    let (from, to) = if dy.is_gt() {
                        (next, here)
                    } else {
                        (here, next)
                    };
                    if !self.cross(from, to, budget) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn trace(
        &self,
        from: Position,
        to: Position,
        budget: &mut usize,
        crossed: &mut [Option<CellCoord>],
    ) -> bool {
        let mut capacity = crossed.len();
        let mut open = crossed.iter_mut().filter(|cell| cell.is_none());
        straight::trace(from, to, &mut capacity, |a, b| {
            let Some(entry) = open.next() else {
                return false;
            };
            if !self.open(b) || !self.cross(a, b, budget) {
                return false;
            }
            *entry = Some(b);
            true
        })
    }
}

/// Where adjacent bends share a leg, the half-cell control curves meet on
/// that leg with a common tangent. Isolated turns can use both full legs.
fn candidate(unit: &Unit, from: SurfaceNode, current: Position) -> Option<corner_arc::ArcProgress> {
    if current.cell_floor() != from.cell || unit.straight() || unit.retreat() {
        return None;
    }
    let mut steps = unit.path.steps();
    let turn = steps.next()?;
    let exit = steps.next()?;
    if [turn, exit]
        .iter()
        .any(|step| step.via_link || step.node.surface != from.surface)
    {
        return None;
    }
    if steps.next().is_some_and(|after| {
        after.via_link
            || after.node.surface != from.surface
            || exit
                .node
                .cell
                .x
                .abs_diff(after.node.cell.x)
                .max(exit.node.cell.y.abs_diff(after.node.cell.y))
                != 1
            || crate::search::heading_index(turn.node.cell, exit.node.cell)
                != crate::search::heading_index(exit.node.cell, after.node.cell)
    }) {
        return None;
    }
    corner_arc::candidate(
        from.cell,
        turn.node.cell,
        exit.node.cell,
        current,
        1_i64 << 31,
    )?;
    Some(corner_arc::ArcProgress {
        curve: corner_arc::CornerArc {
            start: current,
            control: straight::center(turn.node.cell),
            end: straight::center(exit.node.cell),
        },
        t: 0,
        credit: 0,
        cell: turn.node.cell,
    })
}

impl Sim {
    pub(super) fn plan_wide_arc(
        &mut self,
        entity: SlotHandle,
        placement: CellLease,
        locomotor_id: engine_schema::LocomotorId,
        speed: i64,
    ) -> Option<MotionAction> {
        let i = entity.slot as usize;
        let locomotor = &self.rules.locomotors[locomotor_id.0 as usize];
        let unit = self.movement.units.get(entity.slot)?;
        let active = unit.arc().filter(|&progress| is_wide(progress));
        let cancel = active.map(|_| MotionAction::StraightBlocked);
        if speed == 0 {
            return None;
        }
        if locomotor.corner_arc != engine_schema::CornerArc::TwoCellArc
            || locomotor.turn_rate == 0
            || self.movement.anchors[i]
                .as_ref()
                .is_none_or(|anchor| anchor.nonexclusive)
            || placement.slot != SubSlot::Whole
        {
            return cancel;
        }
        let current = self.entities.positions[i];
        let mut progress = match unit.arc() {
            Some(arc) if is_wide(arc) => arc,
            Some(_) => return None,
            None => candidate(unit, placement.node(), current)?,
        };
        let reserved = unit.reserved();
        if active.is_some()
            && (progress.curve.position(progress.t) != current
                || unit.path.front() != Some(&progress.cell))
        {
            return cancel;
        }
        let map = self.map.as_ref()?;
        let admission = Admission {
            sim: self,
            entity,
            map,
            occupied: placement.node(),
            reserved,
            profile: SearchProfile {
                surfaces: locomotor.surfaces.0,
                corner_mode: self.rules.pathfinding.corner_mode,
                speed_by_land: &locomotor.speed_by_land,
                nav_clearance: locomotor.nav_clearance,
            },
            terrain: map.surface_cell(placement.node())?,
            planned: (self.movement_threat_avoidance(entity) != 0
                || self.rules.pathfinding.following_trail_multiplier > 1)
                .then_some([
                    progress.curve.start.cell_floor(),
                    progress.cell,
                    progress.curve.end.cell_floor(),
                ]),
        };
        let mut budget = self.movement.passage_budget;
        if active.is_none() {
            let turn = progress.curve.control.cell_floor();
            let exit = progress.curve.end.cell_floor();
            let inside = CellCoord {
                x: placement.cell.x.saturating_add(exit.x - turn.x),
                y: placement.cell.y.saturating_add(exit.y - turn.y),
            };
            if !admission.open(turn)
                || !admission.open(exit)
                || (admission.profile.corner_mode == engine_schema::CornerMode::Strict
                    && !admission.open(inside))
                || !admission.cross(placement.cell, turn, &mut budget)
                || !admission.cross(turn, exit, &mut budget)
                || !(0..16_u64).all(|interval| {
                    admission.envelope(
                        progress.curve,
                        interval * END / 16,
                        (interval + 1) * END / 16,
                        &mut budget,
                    )
                })
            {
                self.movement.passage_budget = budget;
                return None;
            }
            let desired = progress.curve.facing(0);
            let facing = self.movement.anchors[i].as_ref().expect("anchor").facing;
            let (facing, moving, _) = kinematics::turn_and_speed(
                facing,
                desired,
                locomotor.turn_rate,
                locomotor.move_while_turning_angle,
                speed,
                locomotor.corner_speed_factor,
            );
            if moving.is_none() || facing != desired {
                self.movement.passage_budget = budget;
                return Some(MotionAction::Turn(facing));
            }
        }

        let previous_facing = self.movement.anchors[i].as_ref().expect("anchor").facing;
        let angle = locomotor.turn_rate.min(ONE_OCTANT - 1);
        let straight_speed = speed;
        let curve_speed =
            (((i128::from(speed) * i128::from(locomotor.corner_speed_factor)) >> 32) as i64).max(1);
        let available_distance = curve_speed
            .saturating_add(progress.credit)
            .min(kinematics::FULL_SPEED);
        let mut speed = available_distance;
        let advance = loop {
            // Check angle before spending passage work on the final sweep.
            let probe = progress
                .curve
                .advance(progress.t, speed, |_, _, _, _| true)?;
            if (probe.facing.wrapping_sub(previous_facing) as i16).unsigned_abs() <= angle {
                break probe;
            }
            if speed == 1 {
                let difference =
                    previous_facing.wrapping_sub(progress.curve.facing(progress.t)) as i16;
                let turn = difference.clamp(-(angle as i16), angle as i16);
                return Some(MotionAction::Turn(
                    previous_facing.wrapping_sub(turn as u16),
                ));
            }
            speed = (speed / 2).max(1);
        };
        let mut crossed = [None; 4];
        let swept = progress
            .curve
            .advance(progress.t, speed, |lo, hi, from, to| {
                admission.envelope(progress.curve, lo, hi, &mut budget)
                    && admission.trace(from, to, &mut budget, &mut crossed)
            });
        if swept.is_none() {
            self.movement.work.passage_checks += self.movement.passage_budget - budget;
            self.movement.passage_budget = budget;
            return cancel;
        }
        let mut position = advance.position;
        let mut consumed = u8::from(advance.t == END) * 2;
        // The next leg of an admitted wide curve is collinear with its exit
        // tangent. Spend the unused fraction of this frame on that leg.
        if consumed != 0
            && locomotor.carry_over_residual
            && advance.remaining > 0
            && speed == available_distance
            && let Some(after) = unit.path.steps().nth(2)
            && !after.via_link
            && after.node.surface == placement.surface
            && admission.open(after.node.cell)
        {
            let available = advance.remaining.min(curve_speed);
            let distance = (i128::from(straight_speed) * i128::from(available)
                / i128::from(curve_speed)) as i64;
            let spent = speed - advance.remaining;
            let distance = distance.min(kinematics::FULL_SPEED - spent);
            let (next, reached) =
                straight::step(position, straight::center(after.node.cell), distance);
            let mut crossings = crossed;
            if admission.trace(position, next, &mut budget, &mut crossings) {
                crossed = crossings;
                position = next;
                consumed += u8::from(reached);
            }
        }
        self.movement.work.passage_checks += self.movement.passage_budget - budget;
        self.movement.passage_budget = budget;
        let mut pose = self.spatial_pose_slot(entity)?;
        pose.position = position;
        let terrain = map.surface_cell(SurfaceNode {
            surface: placement.surface,
            cell: position.cell_floor(),
        })?;
        pose.z = crate::world::entity_view::terrain_height(terrain, position);
        if self.entities.attachment_children.get(entity.slot).is_some()
            && !topology::attachment_positions_representable(
                &self.rules,
                &self.entities,
                entity,
                pose,
                advance.facing,
            )
        {
            return cancel;
        }

        let next = CellLease {
            cell: position.cell_floor(),
            ..placement
        };
        let movement = &mut self.movement;
        if next != placement {
            movement
                .reservations
                .set_node(&movement.occupancy, placement.node(), false);
        }
        if let Some(lease) = reserved.filter(|&lease| lease != next) {
            movement
                .reservations
                .set_node(&movement.occupancy, lease.node(), false);
        }
        for cell in crossed.into_iter().flatten() {
            movement.reservations.set_node(
                &movement.occupancy,
                CellLease { cell, ..placement }.node(),
                true,
            );
        }
        movement
            .reservations
            .set_node(&movement.occupancy, next.node(), true);
        progress.credit = if progress.t == advance.t {
            advance.remaining
        } else {
            0
        };
        progress.t = advance.t;
        Some(MotionAction::WideArc(Traversal {
            progress,
            position,
            height: pose.z,
            facing: advance.facing,
            crossed,
            consumed,
        }))
    }

    pub(super) fn commit_wide_arc(&mut self, entity: SlotHandle, step: Traversal) {
        let i = entity.slot as usize;
        let access = self.ground_access(entity);
        let anchor = self.movement.anchors[i].as_mut().expect("arc anchor");
        let previous = anchor.placement.expect("arc lease");
        let current = CellLease {
            cell: step.position.cell_floor(),
            ..previous
        };
        let unit = self.movement.units.get_mut(entity.slot).expect("arc unit");
        let reserved = unit.take_reserved();
        if current != previous {
            if reserved != Some(current) {
                assert!(
                    self.movement
                        .occupancy
                        .occupy_lease(entity, access, current)
                );
            }
            assert!(self.movement.occupancy.release_lease(entity, previous));
            anchor.placement = Some(current);
        }
        if let Some(lease) = reserved.filter(|&lease| lease != current) {
            assert!(self.movement.occupancy.release_lease(entity, lease));
        }
        anchor.facing = step.facing;
        let arrived = step.progress.t == END;
        unit.set_arc((!arrived).then_some(step.progress));
        let mut last = previous.cell;
        for cell in step.crossed.into_iter().flatten() {
            unit.entry_heading = crate::search::heading_index(last, cell).or(unit.entry_heading);
            last = cell;
        }
        if arrived {
            for _ in 0..step.consumed {
                unit.path.pop_front();
            }
            unit.set_straight(unit.path.front().is_some_and(|&cell| {
                cell == current.cell
                    || (matches!(unit.path, route::Route::Flat(_))
                        && kinematics::is_straight(current.cell, cell))
            }));
            unit.replans = 0;
            unit.retries = 0;
        }
        self.movement.moved_this_frame.set(i, true);
        self.movement.forget_contact(entity);
        let mut pose = self.spatial_pose_slot(entity).expect("arc pose");
        pose.position = step.position;
        pose.z = step.height;
        self.commit_spatial_pose(entity, pose);
        for cell in step.crossed.into_iter().flatten() {
            self.note_cell_entry(entity, cell);
        }
        if arrived
            && self
                .movement
                .units
                .get(entity.slot)
                .is_some_and(|unit| unit.path.is_empty())
        {
            self.commit_motion(MotionDelta {
                entity,
                action: MotionAction::Ready,
            });
        }
    }
}
