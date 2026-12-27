// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl AbilityDef {
    /// The same domain applies after INI parsing, preset calculation and binary decoding.
    pub fn invalid_timing(&self) -> Option<(&'static str, &'static str)> {
        if !matches!(
            self.charge_modifier,
            ModifierKind::BuildSpeed | ModifierKind::RechargeSpeed
        ) {
            return Some((
                "ChargeModifier",
                "ChargeModifier requires BuildSpeed or RechargeSpeed",
            ));
        }
        if !(1..=256).contains(&self.burst) {
            return Some(("Burst", "Burst must be between 1 and 256"));
        }
        if self.burst > 1 && self.burst_delay == 0 {
            return Some((
                "BurstDelay",
                "Burst greater than 1 requires positive BurstDelay",
            ));
        }
        if self.burst == 1 && self.burst_delay != 0 {
            return Some(("BurstDelay", "BurstDelay requires multiple shots"));
        }
        if self.cooldown.frames() < 0 {
            return Some(("Cooldown", "Cooldown cannot be negative"));
        }
        if self.charge_time.is_some_and(|x| x < 0) {
            return Some(("ChargeTime", "ChargeTime cannot be negative"));
        }
        if self.activation.charge_condition.is_some()
            && (self.charge_time.unwrap_or(0) == 0 || self.queue_manager.is_some())
        {
            return Some((
                "ChargeCondition",
                "ChargeCondition requires positive ChargeTime and a direct ability without QueueManager",
            ));
        }
        None
    }

    pub fn valid_payment(&self, counters: &[CounterDef]) -> bool {
        if matches!(self.payment, PaymentPlan::Free) {
            return self.cost_scope == CostScope::Shot;
        }
        let costs = self.costs();
        (1..=MAX_COSTS).contains(&costs.len())
            && costs.iter().all(|c| {
                c.amount > 0
                    && counters
                        .get(c.counter.0 as usize)
                        .is_some_and(|d| matches!(d.scope, Scope::House | Scope::Entity))
            })
            && costs
                .windows(2)
                .all(|p| PaymentPlan::key(&p[0], counters) < PaymentPlan::key(&p[1], counters))
    }
    /// Retained weapon operations use the sampled clock, including a skipped wind-up.
    pub fn instant_operation(&self, duration: u64) -> bool {
        (self.burst > 1
            || self.activation.sustain.is_some()
            || self.activation.charge_condition.is_some())
            && self.immediate_effect_at(duration)
    }

    pub fn immediate_effect(&self) -> bool {
        self.immediate_effect_at(self.charge_time.unwrap_or(0) as u64)
    }

    fn immediate_effect_at(&self, duration: u64) -> bool {
        self.queue_manager.is_none()
            && duration == 0
            && self.cast_steps.is_empty()
            && self.produce_entity.is_none()
    }
}

impl VectorMotionDef {
    pub fn lands_when_idle(&self) -> bool {
        self.ground_contact == GroundContactPolicy::LandWhenIdle
    }

    pub(crate) fn valid_contact(&self, mode: Option<LocomotorMode>) -> bool {
        !self.lands_when_idle()
            || (mode == Some(LocomotorMode::Flight)
                && self.preferred_height > 0
                && self.lift_rate > 0
                && self.min_speed_per_tick == 0
                && self.circling_radius == 0)
    }
}

impl LocomotorDef {
    /// Free vector profiles are also used by impulses and projectiles.
    pub fn valid_vector_profile(&self) -> bool {
        if !self.response.valid(self.mode, self.vector_motion.as_ref()) {
            return false;
        }
        let Some(motion) = &self.vector_motion else {
            return false;
        };
        let one = 1_i64 << 32;
        let steering_valid = if self.turn_speed > 0 {
            (1_i64 << 16..=MAX_TURN_SPEED).contains(&self.turn_speed) && motion.steering_gain == 0
        } else {
            (0..=one).contains(&motion.steering_gain)
        };
        matches!(
            self.mode,
            Some(LocomotorMode::Flight | LocomotorMode::Ballistic)
        ) && self.nav_clearance == 1
            && self.corner_arc == CornerArc::None
            && self.corner_arc_radius == 1_i64 << 31
            && self.accel_fraction == 0
            && self.brake_fraction == 0
            && self.slowdown_distance == 0
            && self.surfaces == SurfaceMask::AIR
            && self.speed_by_land == [one; 9]
            && self.uphill_speed_factor == one
            && self.downhill_speed_factor == one
            && self.move_while_turning_angle == 0
            && self.corner_speed_factor == one
            && self.speed_per_tick.is_none_or(valid_speed_per_tick)
            && (0..=MAX_TURN_SPEED).contains(&self.turn_speed)
            && steering_valid
            && !(motion.blocked_by_tags.len() > MAX_COLLISION_TAGS
                || motion
                    .blocked_by_tags
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || !(0..=(64_i64 << 32)).contains(&motion.circling_radius)
                || (motion.circling_radius > 0 && self.mode != Some(LocomotorMode::Flight))
                || motion.landing_radius > 16
                || !motion.valid_contact(self.mode)
                || !motion.flight.valid(self.mode)
                || !motion.tracking.valid(self.mode)
                || motion.min_speed_per_tick < 0
                || motion.min_speed_per_tick > self.speed_per_tick.unwrap_or(one)
                || motion.thrust < 0
                || !(0..=(1_i64 << 32)).contains(&motion.drag)
                || motion.gravity < 0
                || motion.max_fall_speed < 0
                || motion.preferred_height < 0
                || motion.lift_rate < 0
                || motion.homing_altitude < 0
                || !(0..=(64_i64 << 32)).contains(&motion.scatter)
                || motion.lifetime.is_some_and(|n| !(1..=65535).contains(&n))
                || motion.flight_time > 65535
                || motion
                    .variation_error(self.mode, self.speed_per_tick)
                    .is_some()
                || !motion.valid_launch_offset(self.mode)
                || !motion.valid_ballistic_aim(self.mode))
    }

    pub fn valid_controlled_flight(&self) -> bool {
        self.mode == Some(LocomotorMode::Flight)
            && self.valid_vector_profile()
            && self.vector_motion.as_ref().is_some_and(|v| {
                v.initial_aim != InitialAim::Ballistic
                    && v.flight_time == 0
                    && v.scatter == 0
                    && v.homing_delay == 0
                    && v.homing_altitude == 0
            })
    }
}
