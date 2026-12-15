// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A change in cadence applies to future ticks only. Keep the fractional
//! position in the displayed frame, including repeated changes while paused.
use crate::visuals::AnimationClip;

#[derive(Clone, Copy, Default)]
pub(super) struct Phase(i128);

const TICK: i128 = 1 << 32;

impl Phase {
    fn at(&self, age: u64) -> i128 {
        (i128::from(age) * TICK + self.0).max(0)
    }

    pub fn elapsed(&self, age: u64) -> u64 {
        (self.at(age) / TICK).min(i128::from(u64::MAX)) as u64
    }

    pub fn retime(&mut self, age: u64, old: u64, new: u64) {
        if old != new {
            self.scale(age, self.at(age), old, new);
        }
    }

    fn scale(&mut self, age: u64, time: i128, old: u64, new: u64) {
        // Round up one fractional unit so an exact boundary survives a round trip.
        let adjusted = (time * i128::from(new) + i128::from(old) - 1) / i128::from(old);
        self.0 = adjusted - i128::from(age) * TICK;
    }

    pub fn retime_clip(&mut self, age: u64, clip: &AnimationClip, rate: Option<usize>) {
        let (old, new, intro) = clip.cadence(rate);
        if old == new {
            return;
        }
        let in_cycle = self.at(age) % (i128::from(clip.duration()) * TICK);
        let prefix = i128::from(intro) * TICK;
        // A directional run has its own fixed timing before the variable tail.
        if in_cycle < prefix {
            self.0 = in_cycle - i128::from(age) * TICK;
        } else {
            self.scale(age, in_cycle - prefix, old, new);
            self.0 += prefix;
        }
    }

    pub fn retime_cycle(&mut self, now: u64, old: u64, new: u64) {
        if old != new {
            let time = self.at(now) % (i128::from(old) * TICK);
            self.scale(now, time.min(i128::from(old - 1) * TICK), old - 1, new - 1);
        }
    }

    pub fn cycle_frame(&self, now: u64, cycle: u64, frames: u64) -> u64 {
        let time = self.at(now) % (i128::from(cycle) * TICK);
        ((time * i128::from(frames - 1) / (i128::from(cycle - 1) * TICK)) as u64).min(frames - 1)
    }
}

#[test]
fn retiming_preserves_partial_ticks_and_endpoint_inclusive_cycles() {
    let mut phase = Phase::default();
    phase.retime(5, 3, 2);
    assert_eq!(phase.elapsed(5) / 2, 1);
    phase.retime(5, 2, 3);
    assert_eq!(phase.elapsed(5), 5);
    phase.retime_cycle(5, 7, 4);
    assert_eq!(phase.cycle_frame(5, 4, 7), 5);
    phase.retime_cycle(5, 4, 7);
    assert_eq!(phase.cycle_frame(5, 7, 7), 5);
    assert_eq!(phase.cycle_frame(6, 7, 7), 6);
    assert_eq!(phase.cycle_frame(7, 7, 7), 0);
}
