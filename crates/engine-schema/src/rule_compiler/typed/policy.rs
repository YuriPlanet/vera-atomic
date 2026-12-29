// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compiled policies. Execution does not infer placement from the trigger or guidance from speed.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductPlacement {
    Target,
    Exit {
        delay: u16,
        transfer: bool,
    },
    Track {
        delay: u16,
        transfer: bool,
        path: ExitTrackDef,
    },
}

/// First exit of the manager is the handoff cell. Ground offsets are
/// relative to that cell's center, in 1/256 cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExitTrackDef {
    pub origin: (i32, i32),
    pub door_ticks: u16,
    pub poll_ticks: u16,
    pub poll_jitter: u16,
    pub approach: (i32, i32),
    pub samples: u16,
    pub step_cost: u16,
    pub lift_divisor: u16,
    pub cruise_divisor: u16,
    pub contact_radius: u16,
    pub scatter: bool,
}

impl ExitTrackDef {
    pub(crate) fn valid(self) -> bool {
        [self.origin.0, self.origin.1]
            .into_iter()
            .all(|v| (-64..=64).contains(&v))
            && [self.approach.0, self.approach.1]
                .into_iter()
                .all(|v| (-16384..=16384).contains(&v))
            && self.approach != (0, 0)
            && [
                self.door_ticks,
                self.poll_ticks,
                self.samples,
                self.step_cost,
                self.lift_divisor,
                self.cruise_divisor,
                self.contact_radius,
            ]
            .into_iter()
            .all(|v| v > 0)
    }
}

impl AbilityDef {
    /// A UI binding may reference a reset by declaration order without
    /// exporting internal event IDs. Ignore effects on unrelated actors.
    pub fn observable_reset(
        &self,
        steps: &[CastStepDef],
        ordinal: std::num::NonZeroU8,
    ) -> Option<(ActorSelector, EventId, u64)> {
        let mut index = ordinal.get();
        let candidates = std::iter::once(Some(&self.effects)).chain(
            self.cast_steps
                .iter()
                .map(|step| steps.get(step.0 as usize).map(|def| &def.effects)),
        );
        for effects in candidates {
            for &effect in effects? {
                if let EffectOp::ResetTimer(
                    actor @ (ActorSelector::Self_ | ActorSelector::OwnerHouse),
                    signal,
                    total,
                ) = effect
                {
                    index -= 1;
                    if index == 0 {
                        return Some((actor, signal, u64::try_from(total).ok()?));
                    }
                }
            }
        }
        None
    }

    /// A tracked event has neither a manual selection nor a reserved service
    /// slot. Queue steps may resolve their own inputs, unlike direct casts.
    /// Grants, mounted abilities, funds and actual targets stay runtime gates.
    pub(crate) fn validate_enqueue_inputs(
        &self,
        steps: &[CastStepDef],
    ) -> Result<(), &'static str> {
        if self.activation.triggers == Some(TriggerMode::VACANCY) {
            return Err("an event cannot synthesize a service vacancy");
        }
        let queued = self.queue_manager.is_some();
        if !queued
            && (!self
                .activation
                .triggers
                .is_some_and(TriggerMode::allows_active)
                || self.search_area.is_some()
                || self.produce_entity.is_some()
                || !self.select_conditions.is_empty()
                || self.target_filter.is_some())
        {
            return Err("direct enqueue requires an active ability without a target or product");
        }
        let mut has_input = false;
        for step in &self.cast_steps {
            let step = steps
                .get(step.0 as usize)
                .ok_or("invalid enqueued CastStep")?;
            if step.input.is_some() {
                if !queued || step.auto_search_area.is_none() {
                    return Err(
                        "enqueue cannot supply CastStep.Input without a queued automatic search",
                    );
                }
                has_input = true;
            }
        }
        if !has_input && self.search_area.is_some() {
            return Err("queued weapon enqueue requires an automatically resolved target");
        }
        Ok(())
    }
    pub fn uses_exits(&self) -> bool {
        !matches!(self.product_placement, ProductPlacement::Target)
    }
    pub fn transfers_release(&self) -> bool {
        matches!(
            self.product_placement,
            ProductPlacement::Exit { transfer: true, .. }
                | ProductPlacement::Track { transfer: true, .. }
        )
    }

    pub fn exit_track(&self) -> Option<ExitTrackDef> {
        match self.product_placement {
            ProductPlacement::Track { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn valid_track_product(&self, entities: &[EntityDef], locomotors: &[LocomotorDef]) -> bool {
        if self.exit_track().is_none() {
            return true;
        }
        let Some(child) = self
            .produce_entity
            .and_then(|id| entities.get(id.0 as usize))
        else {
            return false;
        };
        if child.footprint.len() > 1 || child.blueprint {
            return false;
        }
        let Some(motion) = child.locomotor.and_then(|id| locomotors.get(id.0 as usize)) else {
            return false;
        };
        match motion.mode {
            Some(LocomotorMode::Flight) => motion.vector_motion.as_ref().is_some_and(|p| {
                p.preferred_height > 0 && p.lift_rate > 0 && p.min_speed_per_tick == 0
            }),
            Some(LocomotorMode::Ground | LocomotorMode::Teleport) => {
                motion.speed_per_tick.is_some_and(|speed| speed > 0)
            }
            _ => false,
        }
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
        if let Some(path) = self.exit_track()
            && (!path.valid()
                || self.burst != 1
                || self
                    .queue_manager
                    .and_then(|id| queues.get(id.0 as usize))
                    .is_none_or(|q| {
                        q.service.is_some()
                            || q.exit_offsets
                                .first()
                                .is_none_or(|&offset| offset == path.origin)
                    }))
        {
            return false;
        }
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
        }
        | ProductPlacement::Track {
            delay,
            transfer: true,
            ..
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
            // The caller diagnoses absent or invalid SpeedPerTick separately.
            && self.speed_per_tick.is_none_or(|speed| {
                !valid_speed_per_tick(speed)
                    || [self.uphill_speed_factor, self.downhill_speed_factor]
                        .into_iter()
                        .all(|factor| {
                            slope_speed_resolves(speed, &self.speed_by_land, self.surfaces, factor)
                        })
            })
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

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LaunchPolicy {
    /// Keep the named impact amount independent from the launcher's modifiers.
    pub independent_firepower: bool,
    pub mirror: bool,
    /// Absolute aim-relative offsets for shots two onward. Missing entries
    /// use the ordinary muzzle and its optional lateral mirror.
    pub followup_offsets: Vec<(i64, i64, i64)>,
    pub velocity_spread: Option<(i64, i64, i64)>,
    pub ascent: Option<Ascent>,
    pub hold: Option<(super::DataLinkId, u16)>,
}

impl VectorMotionDef {
    pub fn muzzle_offset(&self, burst_index: u16) -> (i64, i64, i64) {
        if let Some(index) = burst_index.checked_sub(1)
            && let Some(&position) = self.launch.followup_offsets.get(usize::from(index))
        {
            return position;
        }
        let (forward, left, up) = self.launch_offset;
        let mirror = self.launch.mirror && burst_index % 2 == 1;
        (forward, if mirror { -left } else { left }, up)
    }

    pub fn valid_launch_offset(&self, mode: Option<LocomotorMode>) -> bool {
        const LIMIT: i64 = 64 << 32;
        let valid = |&(forward, left, up): &(i64, i64, i64)| {
            (-LIMIT..=LIMIT).contains(&forward)
                && (-LIMIT..=LIMIT).contains(&left)
                && (-2 * LIMIT..=2 * LIMIT).contains(&up)
        };
        if mode == Some(LocomotorMode::Ballistic) {
            valid(&self.launch_offset)
                && (-LIMIT..=LIMIT).contains(&self.launch_pivot)
                && self.launch.followup_offsets.len() <= 255
                && self.launch.followup_offsets.iter().all(valid)
        } else {
            self.launch_offset == (0, 0, 0)
                && self.launch_pivot == 0
                && !self.launch.mirror
                && !self.launch.independent_firepower
                && self.launch.followup_offsets.is_empty()
        }
    }
}

/// Aim straight at the target inside a distance/height ratio or blend the
/// climb angle into the direct line of sight as horizontal range falls.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Descent {
    Dive(i64),
    Blend,
}

/// Pitch is a fraction of a quarter turn, height is relative to the receiver.
/// `raise_rate` is the held vertical speed in Q32.32 cells per tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ascent {
    pub height: i64,
    pub rest: i64,
    pub pitch: i64,
    pub wait: u16,
    pub descent: Descent,
    /// Additional forward distance swept while descending, in Q32.32 cells.
    pub probe: i64,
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
                || matches!(a.descent, Descent::Dive(ratio) if !(1..=8 * ONE).contains(&ratio))
                || !(0..=16 * ONE).contains(&a.probe)
                || (a.probe > 0 && !v.blocked_by_terrain && v.blocked_by_tags.is_empty())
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

/// Optional bounded horizontal acceleration for free trajectories. The
/// velocity limit is the profile's existing SpeedPerTick, per component.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Drift {
    pub interval: u16,
    pub chance: i64,
    pub step: i64,
}

impl Drift {
    pub fn valid(self, speed: Option<i64>) -> bool {
        self.interval > 0
            && (1..=1_i64 << 32).contains(&self.chance)
            && speed.is_some_and(|v| (1..=v).contains(&self.step))
    }
}

impl VectorMotionDef {
    pub(crate) fn variation_error(
        &self,
        mode: Option<LocomotorMode>,
        speed: Option<i64>,
    ) -> Option<&'static str> {
        if self.drift.is_none()
            && self.lifetime_max.is_none()
            && self.launch.velocity_spread.is_none()
        {
            return None;
        }
        if mode != Some(LocomotorMode::Ballistic) {
            return Some("Drift, VelocitySpread and LifetimeMax require Mode=Ballistic");
        }
        let staged = self.launch.ascent.is_some() || self.launch.hold.is_some();
        if let Some(axes) = self.launch.velocity_spread
            && (staged
                || axes == (0, 0, 0)
                || [axes.0, axes.1, axes.2]
                    .into_iter()
                    .any(|axis| !(0..=64_i64 << 32).contains(&axis)))
        {
            return Some(
                "VelocitySpread requires an unstaged launch and at least one positive bound, all in [0,64]",
            );
        }
        if let Some(max) = self.lifetime_max
            && self.lifetime.is_none_or(|n| u32::from(max) <= n)
        {
            return Some("LifetimeMax must exceed Lifetime");
        }
        if let Some(d) = self.drift
            && (!d.valid(speed)
                || self.initial_aim != InitialAim::None
                || self.tracking.enabled()
                || self.thrust != 0
                || staged)
        {
            return Some(
                "Drift requires InitialAim=None without homing, thrust or staged launch, positive Interval, Chance in (0,1] and Step in (0,SpeedPerTick]",
            );
        }
        None
    }
}
