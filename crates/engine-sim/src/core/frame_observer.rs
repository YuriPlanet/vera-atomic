// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional numerical frame observations. Timing belongs to the caller.

/// Non-overlapping portions of the existing frame execution order.
/// Nested event handling is included in the phase that invokes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FramePhase {
    Commands,
    /// Timed sight-reveal expiry only; other fog work remains in its calling phase.
    FogExpiry,
    /// Remaining initialization (including expired-status cleanup), command execution and initial spawns.
    CommandDispatch,
    RootEvents,
    Ground,
    /// Path request preparation, searches and their interleaved serial commits.
    GroundPaths,
    /// Ground motion planning before the frozen delta commits.
    GroundMotion,
    /// Serial ground motion commits, including position, indices and vision deltas.
    GroundMotionCommit,
    /// Ground contact dispatch and post-commit movement bookkeeping.
    GroundContacts,
    VectorBody,
    CellEvents,
    VectorProjectile,
    Economy,
    WeaponValidation,
    Production,
    Abilities,
    Weapons,
    /// Sort, revalidate and commit the previously collected weapon intents.
    WeaponCommit,
    EcaStatus,
    /// Due status processing and its nested effects/counter events.
    StatusPeriodic,
    AutoProduction,
    End,
}

/// Inclusive fog mutation probes, called on the simulation thread. These are
/// nested within frame phases and must not be added to the phase totals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FogOperation {
    /// Insert or remove one entity's sight footprint (spawn, owner, topology).
    Sight,
    /// Update one moving entity's sight footprint.
    MoveSight,
    /// Commit an authored reveal/shroud batch, excluding its preflight.
    Commit,
}

/// Cumulative observations for this frame. Due lateness is measured in frames.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FrameStats {
    /// Candidates delivered to the automatic weapon selector, after area filters.
    pub weapon_candidates: u64,
    /// Work units spent on weapon selection and the separate fire recheck.
    pub weapon_budget_units: u64,
    /// Portion of weapon work spent rechecking selected intents at commit.
    pub weapon_recheck_units: u64,
    /// Observed automatic-selection batches with at least two workers.
    pub weapon_selection_parallel_batches: u64,
    /// Automatic shooters evaluated by those batches.
    pub weapon_selection_parallel_shooters: u64,
    /// Largest number of workers assigned in a selection batch.
    pub weapon_selection_peak_workers: u64,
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
    /// Opt in to detailed boundaries. Keep this result constant for a frame.
    /// With the default, phase sequence and coarse timings are unchanged.
    /// Fine phases partition their parent phases and can contain nested work.
    fn detailed_phases(&self) -> bool {
        false
    }
    /// Optional paired `(operation, begin)` notifications, with no clock in
    /// simulation. Installed only for this observed step and removed afterward.
    fn fog_probe(&self) -> Option<fn(FogOperation, bool)> {
        None
    }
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

#[inline(always)]
pub(crate) fn detail<const OBSERVE: bool>(
    observer: &mut dyn FrameObserver,
    phase: FramePhase,
    stats: &FrameStats,
) {
    if OBSERVE && observer.detailed_phases() {
        observer.transition(phase, *stats);
    }
}
