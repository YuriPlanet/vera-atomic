// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compiled policies. Execution does not infer placement from the trigger or guidance from speed.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductPlacement {
    Target,
    Exit { delay: u16, transfer: bool },
}

impl AbilityDef {
    pub fn uses_exits(&self) -> bool {
        matches!(self.product_placement, ProductPlacement::Exit { .. })
    }
    pub fn transfers_release(&self) -> bool {
        matches!(
            self.product_placement,
            ProductPlacement::Exit { transfer: true, .. }
        )
    }

    pub(crate) fn controlled_service(&self, queues: &[QueueManagerDef]) -> bool {
        self.produce_entity.is_some()
            && self
                .queue_manager
                .and_then(|id| queues.get(id.0 as usize))
                .and_then(|queue| queue.service)
                .is_some_and(|service| service.controlled())
    }

    pub fn valid_placement(&self, queues: &[QueueManagerDef]) -> bool {
        let vacancy = self
            .queue_manager
            .and_then(|id| queues.get(id.0 as usize))
            .and_then(|queue| queue.service)
            .filter(|s| self.produce_entity.is_some() && s.vacancy_delay.is_some());
        if self.activation.triggers == Some(TriggerMode::VACANCY) || vacancy.is_some() {
            return vacancy.is_some_and(|s| s.queue_vacancies || self.charge_time.is_none())
                && self.activation.triggers == Some(TriggerMode::VACANCY)
                && self.produce_entity.is_some()
                && self.product_placement
                    == (ProductPlacement::Exit {
                        delay: 0,
                        transfer: false,
                    })
                && self.search_area.is_none()
                && self.select_conditions.is_empty()
                && self.target_filter.is_none()
                && self.cooldown == Cooldown::None
                && self.burst == 1
                && self.effects.is_empty()
                && self.cast_steps.is_empty();
        }
        // A handoff has one finished product and no unresolved target or debit.
        if let ProductPlacement::Exit {
            delay,
            transfer: true,
        } = self.product_placement
            && (delay == 0
                || self.burst != 1
                || !self.cast_steps.is_empty()
                || self.search_area.is_some()
                || self.cost_mode() == Some(CostMode::PayOnCast))
        {
            return false;
        }
        !self.uses_exits()
            || (self.produce_entity.is_some()
                && self
                    .queue_manager
                    .and_then(|id| queues.get(id.0 as usize))
                    .is_some_and(|q| !q.exit_offsets.is_empty()))
    }
}

pub const DEFAULT_BRAKE_FLOOR: i64 = (1_i64 << 32) * 3 / 10;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlightGuidance {
    Direct,
    Course,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlightPolicy {
    pub guidance: FlightGuidance,
    pub approach_tolerance: i64,
    pub approach_alignment: i64,
    pub reentry_distance: i64,
    pub reentry_alignment: i64,
}
const ONE: i64 = 1_i64 << 32;
impl Default for FlightPolicy {
    fn default() -> Self {
        Self {
            guidance: FlightGuidance::Direct,
            approach_tolerance: ONE / 4,
            approach_alignment: ONE * 98 / 100,
            reentry_distance: 3 * ONE,
            reentry_alignment: ONE * 9 / 10,
        }
    }
}
impl FlightPolicy {
    pub fn valid(self, mode: Option<LocomotorMode>) -> bool {
        if mode != Some(LocomotorMode::Flight) || self.guidance == FlightGuidance::Direct {
            return self == Self::default();
        }
        (0..=64 * ONE).contains(&self.approach_tolerance)
            && (0..=ONE).contains(&self.approach_alignment)
            && (1..=64 * ONE).contains(&self.reentry_distance)
            && (0..=ONE).contains(&self.reentry_alignment)
    }
}

impl LocomotorDef {
    /// Static policy shared by the binary loader and the simulation's typed rule boundary.
    /// Non-ground profiles must leave the unused drive parameters at their neutral values.
    pub fn valid_ground_policy(&self) -> bool {
        if !self.response.valid(self.mode, self.vector_motion.as_ref()) {
            return false;
        }
        let ground = self.mode == Some(LocomotorMode::Ground);
        let one = 1_i64 << 32;
        let drive_only = self.corner_arc != CornerArc::None
            || self.accel_fraction != 0
            || self.brake_fraction != 0
            || self.slowdown_distance != 0
            || self.brake_floor != DEFAULT_BRAKE_FLOOR
            || self.uphill_speed_factor != one
            || self.downhill_speed_factor != one
            || self.move_while_turning_angle != 0
            || self.corner_speed_factor != one
            || self.speed_by_land != [one; 9];
        (ground || !drive_only)
            && self.nav_clearance > 0
            && (self.corner_arc != CornerArc::None || self.corner_arc_radius == ONE / 2)
            && (1..=ONE / 2).contains(&self.corner_arc_radius)
            && !matches!(self.corner_arc, CornerArc::Cut(t) if !(1..ONE).contains(&t))
            && (0..=ONE).contains(&self.accel_fraction)
            && (0..=ONE).contains(&self.brake_fraction)
            && self.slowdown_distance >= 0
            && (1..=ONE).contains(&self.brake_floor)
            && (0..=MAX_TURN_SPEED).contains(&self.turn_speed)
            && self.move_while_turning_angle <= 32768
            && (1..=ONE).contains(&self.corner_speed_factor)
            && self.uphill_speed_factor > 0
            && self.downhill_speed_factor > 0
            && self
                .speed_by_land
                .iter()
                .all(|v| (0..=16 * ONE).contains(v))
    }
}

/// Point-only guidance, continuous tracking, or a bounded intercept policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tracking {
    Fixed,
    Follow,
    Intercept {
        radius: i64,
        pass_radius: i64,
        delay: u16,
        expire_on_loss: bool,
    },
}
impl Tracking {
    pub fn enabled(self) -> bool {
        self != Self::Fixed
    }
    pub fn valid(self, mode: Option<LocomotorMode>) -> bool {
        match self {
            Self::Intercept {
                radius,
                pass_radius,
                delay,
                expire_on_loss,
            } => {
                mode == Some(LocomotorMode::Ballistic)
                    && (0..=64 * ONE).contains(&radius)
                    && (0..=64 * ONE).contains(&pass_radius)
                    && (pass_radius == 0 || pass_radius >= radius)
                    && (radius > 0 || pass_radius > 0 || (expire_on_loss && delay == 0))
            }
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LaunchPolicy {
    pub mirror: bool,
    pub ascent: Option<Ascent>,
    pub hold: Option<(super::DataLinkId, u16)>,
}

/// Pitch is a fraction of a quarter turn, height is relative to the receiver.
/// `raise_rate` is the held vertical speed in Q32.32 cells per tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ascent {
    pub height: i64,
    pub rest: i64,
    pub pitch: i64,
    pub wait: u16,
    pub descent: i64,
    pub raise_rate: i64,
}

impl super::LocomotorDef {
    pub fn valid_launch_link(&self, links: &[super::DataLinkDef]) -> bool {
        let Some(v) = self.vector_motion.as_ref() else {
            return true;
        };
        if let Some(a) = v.launch.ascent {
            let hold = v.launch.hold.map_or(0, |(_, delay)| delay);
            if self.mode != Some(LocomotorMode::Ballistic)
                || self.speed_per_tick.is_none_or(|speed| speed <= 0)
                || v.initial_aim != InitialAim::None
                || v.launch_velocity != (0, 0, 0)
                || v.thrust <= 0
                || v.tracking.enabled()
                || v.homing_delay != 0
                || v.homing_altitude != 0
                || v.gravity != 0
                || v.lift_rate != 0
                || v.drag != 0
                || v.min_speed_per_tick != 0
                || v.preferred_height != 0
                || !(1..=64 * ONE).contains(&a.height)
                || !(1..=ONE).contains(&a.pitch)
                || !(0..=ONE).contains(&a.rest)
                || !(1..=8 * ONE).contains(&a.descent)
                || !(0..=16 * ONE).contains(&a.raise_rate)
                || (hold == 0 && (a.wait != 0 || a.rest != a.pitch || a.raise_rate != 0))
                || (hold != 0 && a.wait >= hold)
            {
                return false;
            }
        }
        let Some((id, frames)) = v.launch.hold else {
            return true;
        };
        self.mode == Some(super::LocomotorMode::Ballistic)
            && frames > 0
            && v.lifetime.is_none_or(|n| u32::from(frames) < n)
            && links.get(id.0 as usize).is_some_and(|link| {
                link.on_source_lost == Some(super::SourceLost::Detach)
                    && link.retain_queue.is_some()
            })
    }
}
