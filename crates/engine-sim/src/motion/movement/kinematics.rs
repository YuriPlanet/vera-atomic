// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) const FULL_SPEED: i64 = 1_i64 << 32;

/// Integrate acceleration outside the braking zone and decelerate to a floor
/// inside it, once per frame.
pub(super) fn ground_speed_fraction(
    locomotor: &engine_schema::LocomotorDef,
    previous: i64,
    current: Position,
    goal: CellCoord,
) -> i64 {
    if locomotor.slowdown_distance > 0 {
        let goal = straight::center(goal);
        let dx = u128::from(current.x.to_bits().abs_diff(goal.x.to_bits()));
        let dy = u128::from(current.y.to_bits().abs_diff(goal.y.to_bits()));
        let distance = (dx * dx).saturating_add(dy * dy).isqrt();
        let slowdown = locomotor.slowdown_distance as u128;
        if distance < slowdown {
            return if locomotor.deceleration == 0 {
                locomotor.brake_floor
            } else if previous < locomotor.brake_floor {
                if locomotor.acceleration == 0 {
                    locomotor.brake_floor
                } else {
                    previous
                        .saturating_add(locomotor.acceleration)
                        .min(locomotor.brake_floor)
                }
            } else {
                previous
                    .saturating_sub(locomotor.deceleration)
                    .max(locomotor.brake_floor)
            };
        }
    }
    if locomotor.acceleration > 0 {
        FULL_SPEED.min(previous.saturating_add(locomotor.acceleration))
    } else {
        FULL_SPEED
    }
}

/// Apply terrain and the current grid transition before enforcing the frame cap.
pub(super) fn terrain_speed(prop_speed: i128, terrain_factor: i64, slope_factor: i64) -> i64 {
    let terrain = (prop_speed * i128::from(terrain_factor)) >> 32;
    let speed = if slope_factor == 1_i64 << 32 {
        terrain
    } else {
        terrain.saturating_mul(i128::from(slope_factor)) >> 32
    };
    speed.clamp(0, 1_i128 << 32) as i64
}

/// Select a transition's multiplier from the heights of its adjacent cells.
pub(super) fn slope_factor(
    map: &StaticMap,
    locomotor: &engine_schema::LocomotorDef,
    from: CellCoord,
    to: CellCoord,
) -> i64 {
    let base = |cell| engine_map::SurfaceNode {
        cell,
        surface: engine_map::SurfaceId(0),
    };
    slope_factor_node(map, locomotor, base(from), base(to))
}

pub(super) fn slope_factor_node(
    map: &StaticMap,
    locomotor: &engine_schema::LocomotorDef,
    from: engine_map::SurfaceNode,
    to: engine_map::SurfaceNode,
) -> i64 {
    let (Some(from), Some(to)) = (map.surface_cell(from), map.surface_cell(to)) else {
        return 1_i64 << 32;
    };
    match to.height.cmp(&from.height) {
        std::cmp::Ordering::Greater => locomotor.uphill_speed_factor,
        std::cmp::Ordering::Less => locomotor.downhill_speed_factor,
        std::cmp::Ordering::Equal => 1_i64 << 32,
    }
}

/// One turn budget per frame. Returning None means the unit turns in place.
pub(super) fn turn_and_speed(
    current: u16,
    desired: u16,
    turn_budget: u16,
    threshold: u16,
    speed: i64,
    corner_factor: i64,
) -> (u16, Option<i64>, u16) {
    let difference = desired.wrapping_sub(current) as i16 as i32;
    let turn = difference.clamp(-i32::from(turn_budget), i32::from(turn_budget));
    let facing = current.wrapping_add(turn as u16);
    let remaining = turn_budget - turn.unsigned_abs() as u16;
    if facing == desired {
        (facing, Some(speed), remaining)
    } else if difference.unsigned_abs() <= u32::from(threshold) {
        let speed = ((i128::from(speed) * i128::from(corner_factor)) >> 32) as i64;
        (facing, Some(speed), remaining)
    } else {
        (facing, None, remaining)
    }
}

pub(super) fn remaining_turn(budget: u16, before: u16, after: u16) -> u16 {
    let used = (after.wrapping_sub(before) as i16 as i32).unsigned_abs();
    budget.saturating_sub(used.min(u32::from(u16::MAX)) as u16)
}

/// Actual next grid transitions on the already installed path, excluding `to`.
pub(super) fn lookahead(
    unit: &Unit,
    position: Position,
    to: engine_map::SurfaceNode,
) -> [Option<CellCoord>; 9] {
    let mut result = [None; 9];
    let mut count = 0;
    let mut transitions = 0;
    let mut seen = false;
    let mut from = position;
    let mut work = 4;
    for step in unit.path.steps() {
        if step.via_link || step.node.surface != to.surface {
            break;
        }
        let end = straight::center(step.node.cell);
        let complete = straight::trace(from, end, &mut work, |a, b| {
            if seen {
                transitions += 1;
                let candidates = [
                    Some(b),
                    (a.x != b.x && a.y != b.y).then_some(CellCoord { x: a.x, y: b.y }),
                    (a.x != b.x && a.y != b.y).then_some(CellCoord { x: b.x, y: a.y }),
                ];
                for cell in candidates.into_iter().flatten() {
                    if !result[..count].contains(&Some(cell)) {
                        result[count] = Some(cell);
                        count += 1;
                    }
                }
            } else if b == to.cell {
                seen = true;
            }
            transitions < 3
        });
        if !complete || transitions == 3 {
            break;
        }
        from = end;
    }
    result.sort_unstable();
    result
}

/// Long segments keep straight-line traversal until their waypoint is reached.
pub(super) fn is_straight(from: CellCoord, to: CellCoord) -> bool {
    let dx = i64::from(to.x) - i64::from(from.x);
    let dy = i64::from(to.y) - i64::from(from.y);
    (dx == 0 && dy == 0) || dx.abs() > 1 || dy.abs() > 1
}

impl Sim {
    /// Extrapolate only committed ground travel. No path search or future orders.
    pub(crate) fn ground_travel_estimate(&self, entity: SlotHandle) -> Option<(u16, i64)> {
        let unit = self.movement.units.get(entity.slot)?;
        if unit.reserved().is_none() && !unit.straight() {
            return None;
        }
        let id = self.effective_ground_locomotor(entity).ok().flatten()?;
        let loco = &self.rules.locomotors[id.0 as usize];
        if loco.mode == Some(engine_schema::LocomotorMode::Teleport) {
            return None;
        }
        let factor = self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed);
        let nominal = (i128::from(loco.speed?) * i128::from(factor)) >> 32;
        let fraction =
            if loco.acceleration != 0 || loco.deceleration != 0 || loco.slowdown_distance != 0 {
                unit.speed_fraction
            } else {
                FULL_SPEED
            };
        let speed = terrain_speed(nominal, fraction, FULL_SPEED);
        (speed > 0).then_some((self.facing_slot(entity)?, speed))
    }
}

impl super::Sim {
    // Keep the access lease while reversing into the service animation.
    // The building footprint remains occupied by the provider.
    pub(crate) fn align_for_service(
        &mut self,
        entity: super::SlotHandle,
        (x, y): (i32, i32),
    ) -> bool {
        if self.movement.active.contains(entity.slot as usize) {
            return false;
        }
        let Some(id) = self.effective_ground_locomotor(entity).ok().flatten() else {
            return false;
        };
        let desired = super::straight::facing_components(-i128::from(x), -i128::from(y));
        let Some(current) = self.facing_slot(entity) else {
            return false;
        };
        if current == desired {
            return true;
        }
        let rate = self.rules.locomotors[id.0 as usize].turn_rate;
        let (next, _, _) = turn_and_speed(current, desired, rate, 0, 0, 0);
        let Some(pose) = self.spatial_pose_slot(entity) else {
            return false;
        };
        if !super::topology::attachment_positions_representable(
            &self.rules,
            &self.entities,
            entity,
            pose,
            next,
        ) {
            return false;
        }
        self.movement.set_facing(entity, next);
        next == desired
    }
}

#[cfg(test)]
mod tests {
    use super::terrain_speed;

    #[test]
    fn slope_is_applied_before_the_frame_cap_and_saturates_large_products() {
        let one = 1_i64 << 32;
        assert_eq!(terrain_speed(i128::from(2 * one), one, one / 2), one);
        assert_eq!(terrain_speed(i128::from(i64::MAX), i64::MAX, i64::MAX), one);
        assert_eq!(terrain_speed(i128::from(one / 2), one, one), one / 2);
    }
}
