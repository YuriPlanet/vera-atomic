// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Stable affine permutations for bounded cell candidate traversal.

fn gcd<E>(
    mut a: usize,
    mut b: usize,
    charge: &mut impl FnMut() -> Result<(), E>,
) -> Result<usize, E> {
    while b != 0 {
        charge()?;
        (a, b) = (b, a % b);
    }
    Ok(a)
}

pub(super) fn random_start_step<E>(
    count: usize,
    entropy: u64,
    mut charge: impl FnMut() -> Result<(), E>,
) -> Result<(usize, usize), E> {
    debug_assert!(count > 0);
    let start = (entropy % count as u64) as usize;
    let mut step = ((entropy.rotate_left(29) % count as u64) as usize).max(1);
    for _ in 0..64 {
        if gcd(step, count, &mut charge)? == 1 {
            break;
        }
        step = if step + 1 >= count { 1 } else { step + 1 };
    }
    if gcd(step, count, &mut charge)? != 1 {
        step = 1;
    }
    Ok((start, step))
}
