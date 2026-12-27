// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Display samples only. Never feed interpolated values back into widget permissions.
use crate::ui_canvas::NodeId;
use std::collections::BTreeMap;

pub(super) fn pulse(now: u64, period: u16) -> bool {
    period != 0 && (now / u64::from(period)) % 2 == 1
}

struct Transition {
    start: i64,
    target: i64,
    since: u64,
    ticks: u64,
}

impl Transition {
    fn sample(&self, now: u64) -> i64 {
        let elapsed = now.saturating_sub(self.since);
        if elapsed >= self.ticks {
            return self.target;
        }
        let start = i128::from(self.start);
        let delta = i128::from(self.target) - start;
        (start + delta * i128::from(elapsed) / i128::from(self.ticks)) as i64
    }
}

type RouteSample = (u64, Option<(u32, u32)>);

#[derive(Default)]
pub(super) struct Motion {
    frame: u64,
    side: u32,
    credit: BTreeMap<NodeId, (i64, u64)>,
    routes: BTreeMap<NodeId, RouteSample>,
    pub(super) step: Option<bool>,
    pub(super) hover: crate::window::hover::Hover<(NodeId, Option<engine_schema::UiButtonId>)>,
    pub(super) power: BTreeMap<NodeId, super::power_bar::Bands>,
    entries: BTreeMap<NodeId, Transition>,
}

impl Motion {
    pub fn begin(&mut self, frame: u64, side: u32) {
        if self.side != side || frame < self.frame {
            *self = Self::default();
        }
        self.frame = frame;
        self.side = side;
    }

    fn advance(&mut self, id: NodeId, target: i64, ticks: u16, span: u32) -> i64 {
        if ticks == 0 {
            return target;
        }
        let entry = self.entries.entry(id).or_insert(Transition {
            start: target,
            target,
            since: self.frame,
            ticks: 0,
        });
        let current = entry.sample(self.frame);
        if target != entry.target {
            let duration = (u64::from(ticks) * current.abs_diff(target)).div_ceil(u64::from(span));
            *entry = Transition {
                start: current,
                target,
                since: self.frame,
                ticks: duration,
            };
        }
        current
    }

    pub fn route_counts(
        &mut self,
        id: NodeId,
        sample: impl FnOnce() -> Option<(u32, u32)>,
    ) -> Option<(u32, u32)> {
        let pair = self.routes.entry(id).or_insert((u64::MAX, None));
        if pair.0 != self.frame {
            *pair = (self.frame, sample());
        }
        pair.1
    }

    pub fn ticker(&mut self, id: NodeId, target: i64) -> i64 {
        let (value, last) = self.credit.entry(id).or_insert((target, self.frame));
        for _ in 0..self.frame.saturating_sub(*last).min(256) {
            if target == *value {
                break;
            }
            let delta = (*value).abs_diff(target);
            let amount = (delta / 8).clamp(1, 143) as i64;
            let up = target > *value;
            *value += if up { amount } else { -amount };
            self.step = Some(up);
        }
        *last = self.frame;
        *value
    }

    pub fn radar(
        &mut self,
        id: NodeId,
        start: u32,
        end: u16,
        ticks: u16,
        online: bool,
    ) -> Option<u32> {
        let end = u32::from(end);
        let target = if online { end } else { start };
        let frame = self.advance(id, i64::from(target), ticks, end - start) as u32;
        (!online || frame != end).then_some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_reverse_retarget_and_reset_without_drifting_on_redraw() {
        let mut motion = Motion::default();
        let tick = |m: &mut Motion, t, online, amount| {
            m.begin(t, 1);
            (
                m.radar(NodeId(0), 0, 32, 32, online),
                m.advance(NodeId(1), amount, 8, 80),
            )
        };
        assert_eq!(tick(&mut motion, 0, false, 100), (Some(0), 100));
        tick(&mut motion, 1, true, 180);
        assert_eq!(tick(&mut motion, 5, true, 180), (Some(4), 140));
        assert_eq!(tick(&mut motion, 5, false, 60), (Some(4), 140));
        assert_eq!(tick(&mut motion, 9, false, 60), (Some(0), 100));
        assert_eq!(tick(&mut motion, 13, true, 60), (Some(0), 60));
        assert_eq!(tick(&mut motion, 45, true, 60), (None, 60));
        assert_eq!(tick(&mut motion, 0, false, 400), (Some(0), 400));
        assert!(!pulse(10, 0));
        assert!(pulse(10, 10));
        assert!(!pulse(20, 10));
        motion.begin(1, 2);
        assert_eq!(motion.advance(NodeId(1), 500, 8, 80), 500);
    }
}

#[test]
fn credit_steps_use_displayed_delta_once_per_tick() {
    let mut m = Motion::default();
    let id = NodeId(1);
    assert_eq!(m.ticker(id, 20), 20);
    assert_eq!(m.step, None);
    m.begin(1, 0);
    assert_eq!(m.ticker(id, 1020), 145);
    assert_eq!(m.ticker(id, 1020), 145);
    m.begin(2, 0);
    assert_eq!(m.ticker(id, 50000), 288);
    m.begin(3, 0);
    assert_eq!(m.ticker(id, 287), 287);
    assert_eq!(m.step, Some(false));
}
