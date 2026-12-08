// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded fixed-point line traversal for direct ground movement.
use super::{CellCoord, Position, SimFixed, StaticMap};

pub(crate) fn open_cross_configured(
    map: &StaticMap,
    from: CellCoord,
    to: CellCoord,
    surfaces: u8,
    speed_by_land: &[i64; 9],
    navigation: (u8, engine_schema::CornerMode),
    mut occupied: impl FnMut(CellCoord) -> bool,
) -> bool {
    let (nav_clearance, corner_mode) = navigation;
    let terrain_available = |cell| {
        if !crate::search::clearance_ok(map, cell, nav_clearance) {
            return false;
        }
        map.cell(cell).is_some_and(|terrain| {
            terrain.allows_surface(surfaces) && speed_by_land[usize::from(terrain.land_type)] > 0
        })
    };
    let mut available = |cell| {
        crate::search::clearance_ok(map, cell, nav_clearance)
            && map.cell(cell).is_some_and(|terrain| {
                terrain.allows_surface(surfaces)
                    && speed_by_land[usize::from(terrain.land_type)] > 0
                    && !occupied(cell)
            })
    };
    map.can_cross_surfaces_with_corner(
        from,
        to,
        surfaces,
        corner_mode == engine_schema::CornerMode::Loose,
    ) && available(to)
        && (from.x == to.x
            || from.y == to.y
            || match corner_mode {
                engine_schema::CornerMode::Loose => true,
                engine_schema::CornerMode::TerrainOnly => {
                    terrain_available(CellCoord { x: from.x, y: to.y })
                        && terrain_available(CellCoord { x: to.x, y: from.y })
                }
                engine_schema::CornerMode::Strict => {
                    available(CellCoord { x: from.x, y: to.y })
                        && available(CellCoord { x: to.x, y: from.y })
                }
            })
}

pub(crate) fn center(cell: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

pub(super) fn step(from: Position, to: Position, speed: i64) -> (Position, bool) {
    let (mut next, arrived) = crate::projectile_math::linear(from, to, speed.clamp(0, 1_i64 << 32));
    let dx = i128::from(next.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(next.y.to_bits()) - i128::from(from.y.to_bits());
    let origin = from.cell_floor();
    let end = next.cell_floor();
    if dx.signum() * dy.signum() < 0
        && next.x.to_bits() & 0xffff_ffff == 0
        && next.y.to_bits() & 0xffff_ffff == 0
    {
        if end.x != origin.x && end.y == origin.y {
            next.x = SimFixed::from_bits(next.x.to_bits() - dx.signum() as i64);
        } else if end.y != origin.y && end.x == origin.x {
            next.y = SimFixed::from_bits(next.y.to_bits() - dy.signum() as i64);
        }
    }
    (next, arrived && next == to)
}

/// Integer CORDIC vectoring gives an unsigned turn with 16-bit precision.
pub(crate) fn facing(from: Position, to: Position) -> u16 {
    facing_components(
        i128::from(to.x.to_bits()) - i128::from(from.x.to_bits()),
        i128::from(to.y.to_bits()) - i128::from(from.y.to_bits()),
    )
}

pub(super) fn facing_components(mut x: i128, mut y: i128) -> u16 {
    if x == 0 && y == 0 {
        return 0;
    }
    // CORDIC loses precision when a seam is only a few fixed-point units
    // long. Exact grid headings must be independent of vector magnitude.
    match (x.signum(), y.signum()) {
        (1, 0) => return 0,
        (1, 1) if x == y => return 8192,
        (0, 1) => return 16384,
        (-1, 1) if -x == y => return 24576,
        (-1, 0) => return 32768,
        (-1, -1) if x == y => return 40960,
        (0, -1) => return 49152,
        (1, -1) if x == -y => return 57344,
        _ => {}
    }
    let mut angle = 0_i32;
    if x < 0 {
        x = -x;
        y = -y;
        angle = 32768;
    }
    for (shift, value) in [
        8192, 4836, 2555, 1297, 651, 326, 163, 81, 41, 20, 10, 5, 3, 1, 1,
    ]
    .into_iter()
    .enumerate()
    {
        if y == 0 {
            break;
        }
        let sign = y.signum();
        let next_x = x + sign * (y >> shift);
        y -= sign * (x >> shift);
        x = next_x;
        angle += sign as i32 * value;
    }
    angle as u16
}

/// Trace each crossed face in order. Exact corner crossings are reported as a
/// diagonal so the caller can enforce both side cells. Every transition costs
/// one work unit and overflow conservatively fails closed.
pub(crate) fn trace(
    from: Position,
    to: Position,
    remaining: &mut usize,
    mut cross: impl FnMut(CellCoord, CellCoord) -> bool,
) -> bool {
    let mut cell = from.cell_floor();
    let end = to.cell_floor();
    let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
    let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
    let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
    while cell != end {
        if *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        let x_pending = cell.x != end.x;
        let y_pending = cell.y != end.y;
        let x_distance = if dx > 0 {
            ((i128::from(cell.x) + 1) << 32) - i128::from(from.x.to_bits())
        } else {
            i128::from(from.x.to_bits()) - (i128::from(cell.x) << 32)
        };
        let y_distance = if dy > 0 {
            ((i128::from(cell.y) + 1) << 32) - i128::from(from.y.to_bits())
        } else {
            i128::from(from.y.to_bits()) - (i128::from(cell.y) << 32)
        };
        let ordering = match (x_pending, y_pending) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => {
                let Some(x) = (x_distance as u128).checked_mul(ay) else {
                    return false;
                };
                let Some(y) = (y_distance as u128).checked_mul(ax) else {
                    return false;
                };
                if x.abs_diff(y) <= ax.max(ay) {
                    std::cmp::Ordering::Equal
                } else {
                    x.cmp(&y)
                }
            }
            (false, false) => break,
        };
        let mut next = cell;
        if ordering != std::cmp::Ordering::Greater {
            let Some(x) = next.x.checked_add(dx.signum() as i32) else {
                return false;
            };
            next.x = x;
        }
        if ordering != std::cmp::Ordering::Less {
            let Some(y) = next.y.checked_add(dy.signum() as i32) else {
                return false;
            };
            next.y = y;
        }
        if !cross(cell, next) {
            return false;
        }
        cell = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_compass_vectors_keep_exact_facing() {
        let origin = center(CellCoord { x: 2, y: 2 });
        for (dx, dy, expected) in [
            (1, 0, 0),
            (1, 1, 8192),
            (0, 1, 16384),
            (-1, 1, 24576),
            (-1, 0, 32768),
            (-1, -1, 40960),
            (0, -1, 49152),
            (1, -1, 57344),
        ] {
            let target = Position {
                x: SimFixed::from_bits(origin.x.to_bits() + dx * 16),
                y: SimFixed::from_bits(origin.y.to_bits() + dy * 16),
            };
            assert_eq!(facing(origin, target), expected);
        }
    }

    #[test]
    fn traversal_visits_faces_and_corners_in_order_and_obeys_budget() {
        let mut path = Vec::new();
        assert!(trace(
            center(CellCoord { x: 0, y: 0 }),
            center(CellCoord { x: 3, y: 1 }),
            &mut 8,
            |a, b| {
                path.push((a, b));
                true
            }
        ));
        assert_eq!(
            path,
            [
                (CellCoord { x: 0, y: 0 }, CellCoord { x: 1, y: 0 }),
                (CellCoord { x: 1, y: 0 }, CellCoord { x: 2, y: 1 }),
                (CellCoord { x: 2, y: 1 }, CellCoord { x: 3, y: 1 }),
            ]
        );
        assert!(!trace(
            center(CellCoord { x: 0, y: 0 }),
            center(CellCoord { x: 3, y: 1 }),
            &mut 2,
            |_, _| true
        ));
    }
}
