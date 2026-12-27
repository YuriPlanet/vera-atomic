// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CornerArc {
    #[default]
    None,
    CellArc,
    /// Q32.32 earliest release after an explicit replacement order.
    Cut(i64),
}

/// Rate limits relative to the surface, independent of horizontal drive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Suspension {
    pub clearance: i64,
    pub acceleration: i64,
    pub damping: i64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Recovery {
    pub distance_per_tick: i64,
    pub minimum: u16,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ClearanceSource {
    /// Include collider heights of objects on the sampled support.
    #[default]
    Occupied,
    /// Follow only the terrain or deck. Landing and impact checks remain independent.
    Surface,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Clearance {
    pub steps: u8,
    pub source: ClearanceSource,
}
impl Clearance {
    pub(crate) fn valid(self) -> bool {
        (1..=16).contains(&self.steps)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MotionOptions {
    pub suspension: Option<Suspension>,
    pub straight_factor: Option<i64>,
    pub recovery: Option<Recovery>,
    pub lookahead: Option<Clearance>,
    pub departure_fraction: Option<i64>,
}
impl MotionOptions {
    pub fn valid(self, mode: Option<LocomotorMode>, motion: Option<&VectorMotionDef>) -> bool {
        let one = 1i64 << 32;
        if let Some(s) = self.suspension
            && (mode != Some(LocomotorMode::Ground)
                || !(1..=16 * one).contains(&s.clearance)
                || !(1..=s.clearance).contains(&s.acceleration)
                || !(1..one).contains(&s.damping))
        {
            return false;
        }
        if let Some(x) = self.straight_factor
            && (self.suspension.is_none() || !(1..=16 * one).contains(&x))
        {
            return false;
        }
        if let Some(x) = self.recovery
            && (mode != Some(LocomotorMode::Teleport)
                || !(1..=64 * one).contains(&x.distance_per_tick))
        {
            return false;
        }
        if self.lookahead.is_some() || self.departure_fraction.is_some() {
            return mode == Some(LocomotorMode::Flight)
                && motion.is_some_and(|v| v.preferred_height > 0 && v.lift_rate > 0)
                && self.lookahead.is_none_or(Clearance::valid)
                && self
                    .departure_fraction
                    .is_none_or(|n| (1..=one).contains(&n));
        }
        true
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocomotorDef {
    pub mode: Option<LocomotorMode>,
    pub response: MotionOptions,
    pub corner_arc: CornerArc,
    /// Ground corner arc radius in cells (Q32.32).
    pub corner_arc_radius: i64,
    /// Ground speed gain per frame as a fraction of full speed (Q32.32).
    pub accel_fraction: i64,
    /// Ground speed loss per frame as a fraction of full speed (Q32.32).
    pub brake_fraction: i64,
    pub slowdown_distance: i64,
    pub brake_floor: i64,
    /// Q32.32 cells per tick.
    pub speed_per_tick: Option<i64>,
    pub surfaces: SurfaceMask,
    /// Minimum static clearance in cells, anchored at the movement cell.
    pub nav_clearance: u8,
    /// Per-material speed multipliers in stable LandType order (Q32.32).
    pub speed_by_land: [i64; 9],
    /// Positive ground speed factors for ascending and descending transitions (Q32.32).
    pub uphill_speed_factor: i64,
    pub downhill_speed_factor: i64,
    /// Maximum angular turn speed in Q32.32 turns per tick; 1/2 is immediate.
    pub turn_speed: i64,
    /// Maximum angular error for moving while turning, in 1/65536 turns.
    pub move_while_turning_angle: u16,
    /// Speed factor during an incomplete turn, in Q32.32.
    pub corner_speed_factor: i64,
    pub vector_motion: Option<VectorMotionDef>,
}

impl LocomotorDef {
    /// Angular step in 1/65536 turn units derived from Q32.32 turns per tick.
    pub fn turn_step(&self) -> u16 {
        (self.turn_speed >> 16).clamp(0, 32768) as u16
    }
}

/// Whether a non-default slope factor retains positive fixed-point speed on
/// every usable nonzero terrain multiplier. Unity preserves existing ground behavior.
pub fn slope_speed_resolves(
    speed: i64,
    speed_by_land: &[i64; 9],
    surfaces: SurfaceMask,
    slope_factor: i64,
) -> bool {
    if speed <= 0 || slope_factor <= 0 {
        return false;
    }
    if slope_factor == 1_i64 << 32 {
        return true;
    }
    speed_by_land
        .iter()
        .enumerate()
        .filter(|(land, factor)| {
            let surface = if *land == LandType::Water as usize {
                SurfaceMask::WATER
            } else {
                SurfaceMask::GROUND
            };
            **factor > 0 && surfaces.contains(surface)
        })
        .all(|(_, factor)| {
            let terrain = (i128::from(speed) * i128::from(*factor)) >> 32;
            (terrain.saturating_mul(i128::from(slope_factor)) >> 32) > 0
        })
}

impl Default for LocomotorDef {
    fn default() -> Self {
        Self {
            mode: None,
            response: MotionOptions::default(),
            corner_arc: CornerArc::None,
            corner_arc_radius: 1_i64 << 31,
            accel_fraction: 0,
            brake_fraction: 0,
            slowdown_distance: 0,
            brake_floor: DEFAULT_BRAKE_FLOOR,
            speed_per_tick: None,
            surfaces: SurfaceMask::GROUND,
            nav_clearance: 1,
            speed_by_land: [1_i64 << 32; 9],
            uphill_speed_factor: 1_i64 << 32,
            downhill_speed_factor: 1_i64 << 32,
            turn_speed: MAX_TURN_SPEED,
            move_while_turning_angle: 0,
            corner_speed_factor: 1_i64 << 32,
            vector_motion: None,
        }
    }
}
