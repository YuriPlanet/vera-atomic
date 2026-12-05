// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional numerical frame observations. Timing belongs to the caller.

/// Non-overlapping portions of the existing frame execution order.
/// Nested event handling is included in the phase that invokes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FramePhase {
    Commands,
    RootEvents,
    Ground,
    VectorBody,
    CellEvents,
    VectorProjectile,
    Economy,
    WeaponValidation,
    Production,
    Abilities,
    Weapons,
    EcaStatus,
    AutoProduction,
    End,
}

/// Cumulative observations for this frame. Due lateness is measured in frames.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FrameStats {
    /// Candidates delivered to the automatic weapon selector, after area filters.
    pub weapon_candidates: u64,
    /// Work units spent on weapon selection and the separate fire recheck.
    pub weapon_budget_units: u64,
    /// Due production orders selected for an attempt, including blocked attempts.
    pub production_due_processed: u64,
    pub production_due_max_lateness: u64,
    /// Due production charge installments actually processed.
    pub production_charge_due_processed: u64,
    pub production_charge_due_max_lateness: u64,
    /// Oldest due production deadline still pending after its phase.
    pub production_oldest_due_lateness: Option<u64>,
    /// Due ability executions attempted, excluding charge-only deadlines.
    pub ability_due_processed: u64,
    pub ability_charge_due_processed: u64,
    pub ability_due_max_lateness: u64,
    /// Oldest due ability deadline still pending after its phase.
    pub ability_oldest_due_lateness: Option<u64>,
}

/// Called at the start of each phase, with cumulative observations so far.
/// `End` closes the last phase, including when a frame fails after it starts.
pub trait FrameObserver {
    fn transition(&mut self, phase: FramePhase, stats: FrameStats);
}

pub(crate) struct NoFrameObserver;

impl FrameObserver for NoFrameObserver {
    #[inline(always)]
    fn transition(&mut self, _: FramePhase, _: FrameStats) {}
}

#[inline(always)]
pub(crate) fn transition<const OBSERVE: bool>(
    observer: &mut dyn FrameObserver,
    phase: FramePhase,
    stats: &FrameStats,
) {
    if OBSERVE {
        observer.transition(phase, *stats);
    }
}
