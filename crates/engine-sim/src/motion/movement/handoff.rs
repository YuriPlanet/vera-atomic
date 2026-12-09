// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cell-entry handoff helpers shared by planning and commit.
use super::*;

/// Check a pending path edge before reserving it. An in-cell continuation has
/// no new edge and is handled by the caller.
pub(super) fn invalid_transition(
    sim: &Sim,
    entity: SlotHandle,
    placement: CellLease,
    target: engine_map::SurfaceNode,
    straight_path: bool,
    locomotor: &engine_schema::LocomotorDef,
) -> bool {
    let map = sim.map.as_ref().expect("moving entity has map");
    if !straight_path && !sim.path_cross_playable(entity, placement.node(), target) {
        return true;
    }
    if placement.surface.0 != 0 {
        let profile = crate::search::SearchProfile {
            surfaces: locomotor.surfaces.0,
            corner_mode: sim.rules.pathfinding.corner_mode,
            speed_by_land: &locomotor.speed_by_land,
            nav_clearance: locomotor.nav_clearance,
        };
        !crate::search::can_cross_surface(map, placement.node(), target, &profile, &|node| {
            sim.surface_enabled(node)
        })
    } else {
        !straight_path
            && !straight::open_cross_configured(
                map,
                placement.cell,
                target.cell,
                locomotor.surfaces.0,
                &locomotor.speed_by_land,
                (locomotor.nav_clearance, sim.rules.pathfinding.corner_mode),
                |_| false,
            )
    }
}

/// Update the planning snapshot in slot order so following units can use a
/// source cell as soon as the leader actually crosses into its reservation.
pub(super) fn stage_leases(
    movement: &mut Movement,
    entity: SlotHandle,
    access: GroundAccess,
    (source, destination): (CellLease, CellLease),
    (reserve, crossed): (bool, bool),
    shared: bool,
) {
    if reserve {
        if shared {
            movement
                .reservations
                .reserve_lease(&movement.occupancy, destination, access, entity);
        } else {
            movement
                .reservations
                .set_node(&movement.occupancy, destination.node(), true);
        }
    }
    if crossed {
        if shared {
            movement
                .reservations
                .release_lease(&movement.occupancy, source, entity);
        } else {
            movement
                .reservations
                .set_node(&movement.occupancy, source.node(), false);
        }
    }
}

impl Sim {
    pub(super) fn decay_stopped_speed(&mut self, entity: SlotHandle) {
        let deceleration = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .map_or(0, |id| self.rules.locomotors[id.0 as usize].deceleration);
        if let Some(unit) = self.movement.units.get_mut(entity.slot) {
            unit.speed_fraction = unit.speed_fraction.saturating_sub(deceleration).max(0);
        }
    }
}

/// Planning computes an accelerated speed before it knows whether movement is
/// possible. A stationary action must decay the frame's incoming speed instead.
pub(super) fn restore_stationary_speed(
    movement: &mut Movement,
    entity: SlotHandle,
    previous: i64,
    action: MotionAction,
) {
    if matches!(
        action,
        MotionAction::Turn(_)
            | MotionAction::Blocked(_)
            | MotionAction::StraightBlocked
            | MotionAction::Contact { .. }
            | MotionAction::ContactDeferred
    ) && let Some(unit) = movement.units.get_mut(entity.slot)
    {
        unit.speed_fraction = previous;
    }
}

pub(super) fn restore_first_stationary_speed(
    movement: &mut Movement,
    entity: SlotHandle,
    previous: i64,
    start: usize,
) {
    if let Some(action) = movement.deltas.get(start).map(|delta| delta.action) {
        restore_stationary_speed(movement, entity, previous, action);
    }
}

/// Reconstruct the incoming cell after ownership has moved across the border.
/// The existing entry heading keeps the pending corner's control point stable.
pub(super) fn incoming_cell(unit: &Unit, from: CellCoord, to: CellCoord) -> Option<CellCoord> {
    if from != to {
        return Some(from);
    }
    let &(dx, dy) = crate::search::NEIGHBORS.get(usize::from(unit.entry_heading?))?;
    Some(CellCoord {
        x: from.x.checked_sub(dx)?,
        y: from.y.checked_sub(dy)?,
    })
}

pub(super) fn approach_slope(
    map: &StaticMap,
    locomotor: &engine_schema::LocomotorDef,
    unit: &Unit,
    placement: CellLease,
    target: engine_map::SurfaceNode,
) -> i64 {
    let from = incoming_cell(unit, placement.cell, target.cell).unwrap_or(placement.cell);
    kinematics::slope_factor_node(
        map,
        locomotor,
        engine_map::SurfaceNode {
            cell: from,
            surface: placement.surface,
        },
        target,
    )
}

pub(super) fn corner_candidate(
    unit: &Unit,
    position: Position,
    placement: CellLease,
    to: CellCoord,
    locomotor: &engine_schema::LocomotorDef,
    exclusive: bool,
) -> Option<corner_arc::ArcProgress> {
    if !exclusive
        || placement.surface.0 != 0
        || locomotor.corner_arc == engine_schema::CornerArc::None
    {
        return None;
    }
    let from = incoming_cell(unit, placement.cell, to)?;
    let next = unit
        .path
        .steps()
        .nth(1)
        .filter(|next| !next.via_link && next.node.surface == placement.surface)?;
    corner_arc::candidate(
        from,
        to,
        next.node.cell,
        position,
        locomotor.corner_arc_radius,
    )
}
