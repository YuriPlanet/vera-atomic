// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub(super) const WORK_PER_FRAME: u128 = 1 << 32;

/// Changes settle work at the old rate up to the change frame.
#[derive(Clone, Copy)]
pub(super) struct WorkClock {
    duration: u64,
    anchor: u64,
    progress: u128,
    rate: u64,
}

impl WorkClock {
    pub(super) fn new(duration: u64, frame: u64, rate: i64) -> Self {
        Self {
            duration,
            anchor: frame,
            progress: 0,
            rate: rate.max(0) as u64,
        }
    }

    pub(super) fn duration(self) -> u64 {
        self.duration
    }

    pub(super) fn running(self) -> bool {
        self.rate != 0
    }

    pub(super) fn duration_units(self) -> u128 {
        u128::from(self.duration) * WORK_PER_FRAME
    }

    pub(super) fn progress_at(self, frame: u64) -> u128 {
        let elapsed = frame.saturating_sub(self.anchor);
        self.progress
            .saturating_add(u128::from(elapsed) * u128::from(self.rate))
            .min(self.duration_units())
    }

    pub(super) fn is_complete(self, frame: u64) -> bool {
        self.progress_at(frame) == self.duration_units()
    }

    pub(super) fn deadline(self, target: u128) -> Option<u64> {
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

    pub(super) fn change_rate(&mut self, frame: u64, rate: i64) {
        let rate = rate.max(0) as u64;
        if rate == self.rate {
            return;
        }
        self.progress = self.progress_at(frame);
        self.anchor = frame;
        self.rate = rate;
    }

    pub(super) fn pause_at(&mut self, frame: u64, progress: u128) {
        self.progress = progress.min(self.progress_at(frame));
        self.anchor = frame;
        self.rate = 0;
    }

    pub(super) fn hash(self, hash: &mut crate::hash::Fnv) {
        hash.u64(self.duration);
        hash.u64(self.anchor);
        hash.u64(self.progress as u64);
        hash.u64((self.progress >> 64) as u64);
        hash.u64(self.rate);
    }
}
