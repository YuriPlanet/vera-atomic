// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{FrameObserver, FramePhase, FrameStats};
use std::time::Instant;

#[derive(Default)]
pub(super) struct PhaseTimes {
    active: Option<(FramePhase, Instant)>,
    pub(super) samples: Vec<(FramePhase, Vec<u128>)>,
    pub(super) weapon_candidates: u64,
    pub(super) weapon_budget_units: u64,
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
    pub(super) fn new(frames: usize) -> Self {
        let phases = [
            FramePhase::Commands,
            FramePhase::RootEvents,
            FramePhase::Ground,
            FramePhase::VectorBody,
            FramePhase::CellEvents,
            FramePhase::VectorProjectile,
            FramePhase::Economy,
            FramePhase::WeaponValidation,
            FramePhase::Production,
            FramePhase::Abilities,
            FramePhase::Weapons,
            FramePhase::EcaStatus,
            FramePhase::AutoProduction,
        ];
        Self {
            active: None,
            samples: phases
                .into_iter()
                .map(|phase| (phase, Vec::with_capacity(frames)))
                .collect(),
            weapon_candidates: 0,
            weapon_budget_units: 0,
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
    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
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
            self.weapon_candidates += stats.weapon_candidates;
            self.weapon_budget_units += stats.weapon_budget_units;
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
