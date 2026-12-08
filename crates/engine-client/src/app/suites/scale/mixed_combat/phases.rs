// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::fog_times;
use engine_sim::{FogOperation, FrameObserver, FramePhase, FrameStats};
use std::time::Instant;

#[derive(Default)]
pub(super) struct PhaseTimes {
    active: Option<(FramePhase, Instant)>,
    detailed: bool,
    pub(super) samples: Vec<(FramePhase, Vec<u128>)>,
    pub(super) fog_samples: [Vec<u128>; 3],
    pub(super) fog_counts: [u64; 3],
    pub(super) weapon_candidates: u64,
    pub(super) weapon_budget_units: u64,
    pub(super) weapon_recheck_units: u64,
    pub(super) weapon_selection_parallel_batches: u64,
    pub(super) weapon_selection_parallel_shooters: u64,
    pub(super) weapon_selection_peak_workers: u64,
    pub(super) production_due: u64,
    pub(super) production_charge_due: u64,
    pub(super) ability_due: u64,
    pub(super) ability_charge_due: u64,
    pub(super) production_lateness: u64,
    pub(super) production_oldest_due_lateness: Option<u64>,
    pub(super) production_charge_lateness: u64,
    pub(super) ability_lateness: u64,
    pub(super) ability_oldest_due_lateness: Option<u64>,
}

impl PhaseTimes {
    pub(super) fn new(frames: usize, detailed: bool) -> Self {
        let phases = [
            FramePhase::Commands,
            FramePhase::FogExpiry,
            FramePhase::CommandDispatch,
            FramePhase::RootEvents,
            FramePhase::Ground,
            FramePhase::GroundPaths,
            FramePhase::GroundMotion,
            FramePhase::GroundMotionCommit,
            FramePhase::GroundContacts,
            FramePhase::VectorBody,
            FramePhase::CellEvents,
            FramePhase::VectorProjectile,
            FramePhase::Economy,
            FramePhase::WeaponValidation,
            FramePhase::Production,
            FramePhase::Abilities,
            FramePhase::Weapons,
            FramePhase::WeaponCommit,
            FramePhase::EcaStatus,
            FramePhase::StatusPeriodic,
            FramePhase::AutoProduction,
        ];
        Self {
            active: None,
            detailed,
            fog_samples: std::array::from_fn(|_| Vec::with_capacity(frames)),
            fog_counts: [0; 3],
            samples: phases
                .into_iter()
                .filter(|phase| {
                    detailed
                        || !matches!(
                            phase,
                            FramePhase::FogExpiry
                                | FramePhase::CommandDispatch
                                | FramePhase::GroundPaths
                                | FramePhase::GroundMotion
                                | FramePhase::GroundMotionCommit
                                | FramePhase::GroundContacts
                                | FramePhase::WeaponCommit
                                | FramePhase::StatusPeriodic
                        )
                })
                .map(|phase| (phase, Vec::with_capacity(frames)))
                .collect(),
            weapon_candidates: 0,
            weapon_budget_units: 0,
            weapon_recheck_units: 0,
            weapon_selection_parallel_batches: 0,
            weapon_selection_parallel_shooters: 0,
            weapon_selection_peak_workers: 0,
            production_due: 0,
            production_charge_due: 0,
            ability_due: 0,
            ability_charge_due: 0,
            production_lateness: 0,
            production_oldest_due_lateness: None,
            production_charge_lateness: 0,
            ability_lateness: 0,
            ability_oldest_due_lateness: None,
        }
    }
}

impl FrameObserver for PhaseTimes {
    fn detailed_phases(&self) -> bool {
        self.detailed
    }

    fn fog_probe(&self) -> Option<fn(FogOperation, bool)> {
        self.detailed.then_some(fog_times::probe)
    }

    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
        if self.detailed && phase == FramePhase::Commands {
            fog_times::reset();
        }
        if let Some((name, start)) = self.active.take() {
            let nanos = start.elapsed().as_nanos();
            self.samples
                .iter_mut()
                .find(|(key, _)| *key == name)
                .expect("known frame phase")
                .1
                .push(nanos);
        }
        if phase != FramePhase::End {
            self.active = Some((phase, Instant::now()));
        } else {
            if self.detailed {
                let (times, counts) = fog_times::finish();
                for i in 0..3 {
                    self.fog_samples[i].push(times[i]);
                    self.fog_counts[i] += counts[i];
                }
            }
            self.weapon_candidates += stats.weapon_candidates;
            self.weapon_budget_units += stats.weapon_budget_units;
            self.weapon_recheck_units += stats.weapon_recheck_units;
            self.weapon_selection_parallel_batches += stats.weapon_selection_parallel_batches;
            self.weapon_selection_parallel_shooters += stats.weapon_selection_parallel_shooters;
            self.weapon_selection_peak_workers = self
                .weapon_selection_peak_workers
                .max(stats.weapon_selection_peak_workers);
            self.production_due += stats.production_due_processed;
            self.production_charge_due += stats.production_charge_due_processed;
            self.ability_due += stats.ability_due_processed;
            self.ability_charge_due += stats.ability_charge_due_processed;
            self.production_charge_lateness = self
                .production_charge_lateness
                .max(stats.production_charge_due_max_lateness);
            self.production_lateness = self
                .production_lateness
                .max(stats.production_due_max_lateness);
            self.production_oldest_due_lateness = self
                .production_oldest_due_lateness
                .max(stats.production_oldest_due_lateness);
            self.ability_lateness = self.ability_lateness.max(stats.ability_due_max_lateness);
            self.ability_oldest_due_lateness = self
                .ability_oldest_due_lateness
                .max(stats.ability_oldest_due_lateness);
        }
    }
}
