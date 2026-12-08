// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Preserve one slot on a long ray; occupied intermediate cells use the
/// ordinary adjacent-step path instead.
pub(super) fn straight_open(
    reservations: &MotionReservations,
    occupancy: &Occupancy,
    cell: CellCoord,
    target: CellCoord,
    entity: SlotHandle,
    access: GroundAccess,
    slot: SubSlot,
) -> bool {
    (cell == target || !reservations.has_other(occupancy, cell, entity))
        && reservations
            .select_lease(occupancy, cell, access, entity, Some(slot))
            .is_some_and(|lease| lease.slot == slot)
}

fn distance(a: Position, b: Position) -> u128 {
    let dx = i128::from(a.x.to_bits()) - i128::from(b.x.to_bits());
    let dy = i128::from(a.y.to_bits()) - i128::from(b.y.to_bits());
    let squared = (dx * dx + dy * dy) as u128;
    let root = squared.isqrt();
    root + u128::from(root * root != squared)
}

/// An off-centre departure can otherwise cross an unleased side cell.
pub(super) fn needs_portal(
    current: Position,
    target: Position,
    from: CellCoord,
    to: CellCoord,
    shared: bool,
) -> bool {
    from.x != to.x
        && from.y != to.y
        && (shared
            || !straight::trace(current, target, &mut 2, |_, next| {
                next == from || next == to
            }))
}

/// A diagonal lease covers exactly the two diagonal cells. Route through their
/// common corner, so different slot offsets cannot enter an unreserved side.
pub(super) fn step(
    current: Position,
    from: CellCoord,
    to: CellCoord,
    target: Position,
    speed: i64,
) -> (Position, bool, u128) {
    if from.x == to.x || from.y == to.y || current.cell_floor() == to {
        let (position, arrived) = straight::step(current, target, speed);
        return (position, arrived, distance(current, position));
    }
    let boundary = |a: i32, b: i32| (i64::from(a.max(b)) << 32) - i64::from(b < a);
    let corner = Position {
        x: SimFixed::from_bits(boundary(from.x, to.x)),
        y: SimFixed::from_bits(boundary(from.y, to.y)),
    };
    let (mut position, reached) = straight::step(current, corner, speed);
    if !reached {
        // Fixed-point rounding may move one axis across an exact corner one
        // unit before the other. Stay inside the source until both cross.
        let cell = position.cell_floor();
        if cell.x != from.x && cell.y == from.y {
            position.x =
                SimFixed::from_bits(boundary(from.x, to.x) - if to.x > from.x { 1 } else { -1 });
        } else if cell.y != from.y && cell.x == from.x {
            position.y =
                SimFixed::from_bits(boundary(from.y, to.y) - if to.y > from.y { 1 } else { -1 });
        }
        return (position, false, distance(current, position));
    }
    let used = distance(current, corner);
    let left = u128::from(speed.max(0) as u64)
        .saturating_sub(used)
        .min(i64::MAX as u128) as i64;
    let (position, arrived) = straight::step(corner, target, left);
    (position, arrived, used + distance(corner, position))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_slots_cross_only_the_two_leased_cells() {
        for (dx, dy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            for (layout, count) in [
                (engine_schema::SubCellSlots::Three, 3),
                (engine_schema::SubCellSlots::Five, 5),
            ] {
                for speed in [1_i64 << 29, 1_i64 << 32] {
                    for source in 0..count {
                        for destination in 0..count {
                            let from = CellCoord { x: 4, y: 4 };
                            let to = CellCoord {
                                x: from.x + dx,
                                y: from.y + dy,
                            };
                            let start = slot_center(
                                CellLease {
                                    surface: engine_map::SurfaceId(0),
                                    cell: from,
                                    slot: SubSlot::Shared(source),
                                },
                                layout,
                            )
                            .unwrap();
                            let target = slot_center(
                                CellLease {
                                    surface: engine_map::SurfaceId(0),
                                    cell: to,
                                    slot: SubSlot::Shared(destination),
                                },
                                layout,
                            )
                            .unwrap();
                            let mut current = start;
                            let mut arrived = false;
                            for _ in 0..40 {
                                let (next, done, spent) = step(current, from, to, target, speed);
                                assert!(next.cell_floor() == from || next.cell_floor() == to);
                                assert!(spent <= speed as u128 + 2);
                                current = next;
                                if done {
                                    arrived = true;
                                    break;
                                }
                            }
                            assert!(
                                arrived,
                                "from {from:?} to {to:?}, slots {source}->{destination}"
                            );
                            assert_eq!(current, target);
                            // Retreat uses the same geometry in the opposite direction.
                            for _ in 0..40 {
                                let (next, done, _) = step(current, to, from, start, speed);
                                assert!(next.cell_floor() == from || next.cell_floor() == to);
                                current = next;
                                if done {
                                    break;
                                }
                            }
                            assert_eq!(current, start);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn off_center_exclusive_diagonal_uses_the_portal() {
        let from = CellCoord { x: 4, y: 4 };
        let mut portal_cases = 0;
        for (dx, dy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            let to = CellCoord {
                x: from.x + dx,
                y: from.y + dy,
            };
            let mut current = straight::center(from);
            current.x = SimFixed::from_bits(current.x.to_bits() + (1_i64 << 30));
            let target = straight::center(to);
            if needs_portal(current, target, from, to, false) {
                portal_cases += 1;
                for _ in 0..32 {
                    let (next, arrived, _) = step(current, from, to, target, 1_i64 << 29);
                    assert!(next.cell_floor() == from || next.cell_floor() == to);
                    current = next;
                    if arrived {
                        break;
                    }
                }
                assert_eq!(current, target);
            }
        }
        assert!(portal_cases > 0);
    }
}
