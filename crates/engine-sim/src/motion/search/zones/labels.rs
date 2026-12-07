// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared 8x8 same-surface component labelling.
pub(super) const SIDE: usize = 8;
pub(super) const CELLS: usize = SIDE * SIDE;
pub(super) const BUILD_CARDINAL_WORK: usize = CELLS * 6;
pub(super) const BUILD_DIAGONAL_WORK: usize = CELLS * 10;

pub(super) fn build(
    diagonal: bool,
    mut available: impl FnMut(usize) -> bool,
    mut crosses: impl FnMut(usize, usize) -> bool,
) -> [u8; CELLS] {
    let mut labels = [0_u8; CELLS];
    let mut queue = [0_u8; CELLS];
    let mut next_label = 0_u8;
    for first in 0..CELLS {
        if labels[first] != 0 || !available(first) {
            continue;
        }
        next_label += 1;
        labels[first] = next_label;
        queue[0] = first as u8;
        let (mut head, mut end) = (0, 1);
        while head < end {
            let offset = queue[head] as usize;
            head += 1;
            let (x, y) = (offset % SIDE, offset / SIDE);
            let neighbors = if diagonal {
                &super::NEIGHBORS[..]
            } else {
                &super::NEIGHBORS[..4]
            };
            for &(dx, dy) in neighbors {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if !(0..SIDE as i32).contains(&nx) || !(0..SIDE as i32).contains(&ny) {
                    continue;
                }
                let to = ny as usize * SIDE + nx as usize;
                if labels[to] != 0 || !available(to) || !crosses(offset, to) {
                    continue;
                }
                labels[to] = next_label;
                queue[end] = to as u8;
                end += 1;
            }
        }
    }
    labels
}
