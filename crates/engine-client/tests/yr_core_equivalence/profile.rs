// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in observations on the original test inputs. Use one libtest thread per
//! process (one filter) and --nocapture. Hash comparisons stay outside the timer.
use engine_sim::{Command, FrameObserver, FramePhase, FrameStats, Sim};
use std::{cell::RefCell, time::Instant};

thread_local! {
    static SAMPLE: RefCell<Option<Sample>> = RefCell::new(
        std::env::var_os("VERA_TEST_STEP_PROFILE").map(|_| Sample::default())
    );
}

#[derive(Default)]
struct Sample {
    nanos: Vec<u128>,
    candidates: u64,
    batches: u64,
    work_peak: u64,
    diagnostics: usize,
    live_peak: usize,
    owner_links_peak: usize,
}

impl FrameObserver for Sample {
    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
        if phase == FramePhase::End {
            self.candidates += stats.weapon_candidates;
            self.batches += stats.weapon_selection_parallel_batches;
            self.work_peak = self.work_peak.max(stats.weapon_budget_units);
        }
    }
}

pub(super) fn step(sim: &mut Sim, commands: &[Command]) {
    SAMPLE.with_borrow_mut(|sample| {
        let Some(sample) = sample else {
            sim.step(commands).unwrap();
            return;
        };
        let start = Instant::now();
        sim.step_observed(commands, sample).unwrap();
        sample.nanos.push(start.elapsed().as_nanos());
        sample.diagnostics = sample.diagnostics.max(sim.diagnostics().len());
        sample.live_peak = sample.live_peak.max(sim.entities().count());
        let links = sim.entities().map(|e| sim.owner_link_count(e)).sum();
        sample.owner_links_peak = sample.owner_links_peak.max(links);
    });
}

impl Drop for Sample {
    fn drop(&mut self) {
        let n = self.nanos.len();
        if n > 0 {
            self.nanos.sort_unstable();
            eprintln!(
                "step_profile frames={n} p95_ns={} candidates={} parallel_batches={} work_peak={} diagnostics_peak={} live_peak={} owner_links_peak={}",
                self.nanos[(95 * n).div_ceil(100) - 1],
                self.candidates,
                self.batches,
                self.work_peak,
                self.diagnostics,
                self.live_peak,
                self.owner_links_peak
            );
        }
    }
}
