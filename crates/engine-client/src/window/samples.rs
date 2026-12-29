// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional wall-clock diagnostics for bounded, offline spectator runs.
use crate::session::SessionHost;
use std::{
    hash::{DefaultHasher, Hasher},
    num::NonZeroU64,
    time::Instant,
};

pub(super) struct Samples {
    period: NonZeroU64,
    previous: Option<(Instant, u64)>,
    last_present: Option<Instant>,
    intervals: Vec<u64>,
    presents: u64,
    commands: u64,
    rejected: u64,
    orders: DefaultHasher,
}

impl Samples {
    pub fn new(period: NonZeroU64) -> Self {
        Self {
            period,
            previous: None,
            last_present: None,
            intervals: Vec::new(),
            presents: 0,
            commands: 0,
            rejected: 0,
            orders: DefaultHasher::new(),
        }
    }

    pub fn present(&mut self, now: Instant) {
        self.presents += 1;
        if let Some(last) = self.last_present.replace(now) {
            self.intervals
                .push(now.saturating_duration_since(last).as_micros() as u64);
        }
    }

    pub fn step(&mut self, host: &SessionHost, tick: u64, start: Instant, last: bool) {
        // Compare the actual issued orders between runs of the same executable.
        // This diagnostic is deliberately separate from the replay format.
        for (cmd, rejection) in host.ai_commands() {
            self.commands += 1;
            self.rejected += u64::from(rejection.is_some());
            self.orders
                .write(format!("{tick} {rejection:?} {cmd:?}").as_bytes());
        }
        if !last && !tick.is_multiple_of(self.period.get()) {
            return;
        }
        let now = Instant::now();
        let (before, first) = self.previous.replace((now, tick)).unwrap_or((start, 0));
        let seconds = now.duration_since(before).as_secs_f64();
        self.intervals.sort_unstable();
        let percentile = |n| nearest_rank(&self.intervals, n);
        println!(
            "sample_tick={tick} seconds={seconds:.6} presents={} tps={:.2} fps={:.2} intervals={} p50_us={} p95_us={} p99_us={} commands={} rejected={} orders={:016x} state={:016x}",
            self.presents,
            (tick - first) as f64 / seconds,
            self.presents as f64 / seconds,
            self.intervals.len(),
            percentile(50),
            percentile(95),
            percentile(99),
            self.commands,
            self.rejected,
            self.orders.finish(),
            host.sim().state_hash()
        );
        self.presents = 0;
        self.intervals.clear();
    }
}

fn nearest_rank(sorted: &[u64], percent: usize) -> u64 {
    let i = (sorted.len() * percent).div_ceil(100).saturating_sub(1);
    sorted.get(i).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_use_successful_presents_and_keep_the_cross_sample_gap() {
        let mut samples = Samples::new(NonZeroU64::new(10).unwrap());
        let start = Instant::now();
        assert_eq!(nearest_rank(&samples.intervals, 95), 0);
        for us in [0, 10, 20, 35, 135] {
            samples.present(start + std::time::Duration::from_micros(us));
        }
        assert_eq!(samples.presents, 5);
        assert_eq!(nearest_rank(&samples.intervals, 50), 10);
        assert_eq!(nearest_rank(&samples.intervals, 95), 100);
        samples.intervals.clear();
        samples.present(start + std::time::Duration::from_micros(170));
        assert_eq!(samples.intervals, [35]);
    }
}
