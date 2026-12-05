// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub(crate) const WORK_PER_FRAME: u128 = 1 << 32;

/// Changes settle work at the old rate up to the change frame.
#[derive(Clone, Copy)]
pub(crate) struct WorkClock {
    duration: u64,
    anchor: u64,
    progress: u128,
    rate: u64,
}

impl WorkClock {
    pub(crate) fn new(duration: u64, frame: u64, rate: i64) -> Self {
        Self {
            duration,
            anchor: frame,
            progress: 0,
            rate: rate.max(0) as u64,
        }
    }

    pub(crate) fn duration(self) -> u64 {
        self.duration
    }

    pub(crate) fn running(self) -> bool {
        self.rate != 0
    }

    pub(crate) fn duration_units(self) -> u128 {
        u128::from(self.duration) * WORK_PER_FRAME
    }

    /// Work at which the next whole unit of a charge becomes due.
    pub(crate) fn next_payment_work(self, total: i64, paid: i64) -> u128 {
        if paid >= total {
            return self.duration_units();
        }
        ((paid as u128 + 1) * u128::from(self.duration)).div_ceil(total as u128) * WORK_PER_FRAME
    }

    /// Whole units owed at the current work position, excluding earlier payments.
    pub(crate) fn payment_due(self, frame: u64, total: i64, paid: i64) -> i64 {
        if self.duration == 0 {
            return total - paid;
        }
        let charged = self.progress_at(frame) / WORK_PER_FRAME;
        (total as u128 * charged / u128::from(self.duration)) as i64 - paid
    }

    pub(crate) fn progress_at(self, frame: u64) -> u128 {
        let elapsed = frame.saturating_sub(self.anchor);
        self.progress
            .saturating_add(u128::from(elapsed) * u128::from(self.rate))
            .min(self.duration_units())
    }

    pub(crate) fn is_complete(self, frame: u64) -> bool {
        self.progress_at(frame) == self.duration_units()
    }

    pub(crate) fn deadline(self, target: u128) -> Option<u64> {
        let remaining = target.saturating_sub(self.progress);
        if remaining == 0 {
            return Some(self.anchor);
        }
        if self.rate == 0 {
            return None;
        }
        let wait = u64::try_from(remaining.div_ceil(u128::from(self.rate))).ok()?;
        self.anchor.checked_add(wait)
    }

    pub(crate) fn change_rate(&mut self, frame: u64, rate: i64) {
        let rate = rate.max(0) as u64;
        if rate == self.rate {
            return;
        }
        self.progress = self.progress_at(frame);
        self.anchor = frame;
        self.rate = rate;
    }

    pub(crate) fn pause_at(&mut self, frame: u64, progress: u128) {
        self.progress = progress.min(self.progress_at(frame));
        self.anchor = frame;
        self.rate = 0;
    }

    pub(crate) fn hash(self, hash: &mut crate::hash::Fnv) {
        hash.u64(self.duration);
        hash.u64(self.anchor);
        hash.u64(self.progress as u64);
        hash.u64((self.progress >> 64) as u64);
        hash.u64(self.rate);
    }
}
