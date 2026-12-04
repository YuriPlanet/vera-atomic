// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Apply the current cell terrain to the cached authored speed and modifier.
pub(super) fn terrain_speed(prop_speed: i128, terrain_factor: i64) -> i64 {
    ((prop_speed * i128::from(terrain_factor)) >> 32).clamp(0, 1_i128 << 32) as i64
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
    if difference == 0 || (threshold == 0 && facing == desired) {
        (facing, Some(speed), remaining)
    } else if threshold > 0 && difference.unsigned_abs() <= u32::from(threshold) {
        let speed = ((i128::from(speed) * i128::from(corner_factor)) >> 32) as i64;
        (facing, Some(speed), remaining)
    } else {
        (facing, None, remaining)
    }
}

/// Actual next grid transitions on the already installed path, excluding `to`.
pub(super) fn lookahead(unit: &Unit, position: Position, to: CellCoord) -> [Option<CellCoord>; 9] {
    let mut result = [None; 9];
    let mut count = 0;
    let mut transitions = 0;
    let mut seen = false;
    let mut from = position;
    let mut work = 4;
    for &waypoint in &unit.path {
        let end = straight::center(waypoint);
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
            } else if b == to {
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
