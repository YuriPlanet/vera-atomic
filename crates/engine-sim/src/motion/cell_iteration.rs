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

fn random_start_step<E>(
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

/// Enumerate each index at most once. Callers own all domain filters and charges.
pub(crate) fn candidates<E>(
    count: usize,
    limit: usize,
    order: engine_schema::CellPlacementOrder,
    entropy: impl FnOnce() -> u64,
    charge: impl FnMut() -> Result<(), E>,
) -> Result<impl Iterator<Item = usize> + 'static, E> {
    let (at, step) = match order {
        engine_schema::CellPlacementOrder::DeterministicRandom if count > 0 => {
            random_start_step(count, entropy(), charge)?
        }
        _ => (0, 1),
    };
    Ok(walk(count, limit, at, step))
}

fn walk(count: usize, limit: usize, mut at: usize, step: usize) -> impl Iterator<Item = usize> {
    (0..limit.min(count)).map(move |_| {
        let index = at;
        // Equivalent to (at + step) % count without overflow or a wide division.
        at = if at >= count - step {
            at - (count - step)
        } else {
            at + step
        };
        index
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::CellPlacementOrder::*;
    #[test]
    fn bounded_permutation_is_stable_and_charged_before_visiting() {
        for n in 0..=127 {
            for seed in [0, 7, u64::MAX] {
                let walk = |limit| {
                    candidates(n, limit, DeterministicRandom, || seed, || Ok::<_, ()>(()))
                        .unwrap()
                        .collect::<Vec<_>>()
                };
                let mut all = walk(200);
                assert_eq!(walk(5), &all[..n.min(5)]);
                all.sort_unstable();
                assert_eq!(all, (0..n).collect::<Vec<_>>());
            }
        }
        assert!(candidates(3, 2, DeterministicRandom, || 0, || Err(())).is_err());
        assert_eq!(
            candidates(5, 2, RowMajor, || panic!(), || Err(()))
                .unwrap()
                .collect::<Vec<_>>(),
            [0, 1]
        );
    }
}
