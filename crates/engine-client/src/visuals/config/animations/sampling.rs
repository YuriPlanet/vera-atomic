// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::Clip;

impl Clip {
    fn extra(&self) -> u64 {
        u64::from(self.loop_end - self.loop_start) * u64::from(self.repeats - 1)
    }
    #[cfg(feature = "window")]
    pub(crate) fn cadence(&self, rate: Option<usize>) -> (u64, u64, u64) {
        let next = self
            .ticks_by_rate
            .map_or(self.ticks, |table| table[rate.unwrap_or(2)]);
        (
            self.ticks.into(),
            next.into(),
            self.run.map_or(0, |r| r.elapsed),
        )
    }
    #[cfg(feature = "window")]
    pub(crate) fn set_rate(&mut self, rate: Option<usize>) {
        self.ticks = self.cadence(rate).1 as u16;
    }
    pub(in super::super) fn max_duration(&self) -> u64 {
        self.ticks_by_rate
            .into_iter()
            .flatten()
            .max()
            .map_or_else(|| self.duration(), |delay| self.duration_for(delay))
    }
    pub(crate) fn duration(&self) -> u64 {
        self.duration_for(self.ticks)
    }
    fn duration_for(&self, ticks: u16) -> u64 {
        if let Some(r) = self.run {
            return r.elapsed + u64::from(self.visual.idle.frames - r.tail) * u64::from(ticks);
        }
        (u64::from(self.visual.idle.frames) + self.extra()) * u64::from(ticks)
    }
    #[cfg(any(feature = "window", test))]
    pub(crate) fn stage(&self, elapsed: u64) -> u64 {
        if let Some(r) = self.run {
            let age = elapsed % self.duration();
            return if age < r.elapsed {
                (age / u64::from(r.ticks)) % u64::from(r.frames)
            } else {
                u64::from(r.tail) + (age - r.elapsed) / u64::from(self.ticks)
            };
        }
        let pos = (elapsed % self.duration()) / u64::from(self.ticks);
        let start = u64::from(self.loop_start);
        let end = u64::from(self.loop_end);
        let frame = if pos < start {
            pos
        } else if pos < end + self.extra() {
            start + (pos - start) % (end - start)
        } else {
            pos - self.extra()
        };
        if self.reverse {
            u64::from(self.visual.idle.frames) - 1 - frame
        } else {
            frame
        }
    }
}

impl Clip {
    #[cfg(feature = "window")]
    pub(crate) fn sample(&self, elapsed: u64, seed: u32, mut point: [f32; 3]) -> (u64, [f32; 3]) {
        let mut stage = self.stage(elapsed);
        if let Some(r) = self.run {
            let dir = seed % 8;
            let age = elapsed % self.duration();
            if age < r.elapsed {
                stage += u64::from(dir * r.frames);
            }
            let angle = (dir as f32 - 3.) * std::f32::consts::FRAC_PI_4;
            let dist = age.min(r.elapsed) as f32 * f32::from(r.speed) / 256.;
            point[0] += angle.cos() * dist;
            point[1] += angle.sin() * dist;
        }
        (stage, point)
    }
}
