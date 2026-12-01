// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic checked fixed-point arithmetic for simulation.

/// One terrain height level in Q32.32 world cells. This is VERA's scale.
pub const TERRAIN_LEVEL_Q32: i64 = 13_i64 << 27;

/// Convert a signed terrain level to absolute Q32.32 world height.
#[must_use]
pub const fn terrain_level_z(level: i16) -> SimFixed {
    SimFixed::from_bits(level as i64 * TERRAIN_LEVEL_Q32)
}

/// Mix an integer seed for deterministic ordering or sampling.
pub fn mix_u64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// Signed Q32.32 fixed-point value.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SimFixed(i64);

impl SimFixed {
    const SCALE: i128 = 1_i128 << 32;

    #[must_use]
    pub const fn from_int(value: i32) -> Self {
        Self((value as i64) << 32)
    }
    #[must_use]
    pub const fn from_bits(bits: i64) -> Self {
        Self(bits)
    }
    #[must_use]
    pub const fn to_bits(self) -> i64 {
        self.0
    }
    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
    #[must_use]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
    /// Multiplies, rounding toward zero and returning `None` on overflow.
    #[must_use]
    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        i64::try_from((i128::from(self.0) * i128::from(rhs.0)) / Self::SCALE)
            .ok()
            .map(Self)
    }
    /// Divides, rounding toward zero and returning `None` on overflow or division by zero.
    #[must_use]
    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.0 == 0 {
            return None;
        }
        i64::try_from((i128::from(self.0) * Self::SCALE) / i128::from(rhs.0))
            .ok()
            .map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::{SimFixed, TERRAIN_LEVEL_Q32, terrain_level_z};

    #[test]
    fn terrain_levels_use_signed_exact_world_scale() {
        assert_eq!(TERRAIN_LEVEL_Q32, 13_i64 << 27);
        for level in [i16::MIN, -3, 0, 4, i16::MAX] {
            assert_eq!(
                terrain_level_z(level).to_bits(),
                i64::from(level) * TERRAIN_LEVEL_Q32
            );
        }
    }
    #[test]
    fn checked_operations_and_rounding() {
        let one = SimFixed::from_int(1);
        assert_eq!(
            SimFixed::from_int(-2).checked_mul(SimFixed::from_bits(1)),
            Some(SimFixed::from_bits(-2))
        );
        assert_eq!(
            SimFixed::from_bits(-1).checked_mul(SimFixed::from_bits(1)),
            Some(SimFixed::from_bits(0))
        );
        assert_eq!(
            SimFixed::from_bits(-1).checked_div(SimFixed::from_int(3)),
            Some(SimFixed::from_bits(0))
        );
        assert_eq!(
            one.checked_div(SimFixed::from_int(2)),
            Some(SimFixed::from_bits(1_i64 << 31))
        );
        assert_eq!(one.checked_div(SimFixed::from_bits(0)), None);
        assert_eq!(
            SimFixed::from_bits(i64::MAX).checked_mul(SimFixed::from_int(2)),
            None
        );
        assert_eq!(
            SimFixed::from_bits(i64::MIN).checked_div(SimFixed::from_int(-1)),
            None
        );
        assert_eq!(
            SimFixed::from_bits(i64::MAX).checked_add(SimFixed::from_bits(1)),
            None
        );
        assert_eq!(
            SimFixed::from_bits(i64::MIN).checked_sub(SimFixed::from_bits(1)),
            None
        );
    }
}
