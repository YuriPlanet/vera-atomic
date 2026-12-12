// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Display samples only. Never feed interpolated values back into widget permissions.
use crate::ui_canvas::NodeId;
use std::collections::BTreeMap;

pub(super) fn pulse(now: u64, period: u16) -> bool {
    period != 0 && (now / u64::from(period)) % 2 == 1
}

struct Transition {
    start: [i64; 2],
    target: [i64; 2],
    since: u64,
    ticks: u64,
}

impl Transition {
    fn sample(&self, now: u64) -> [i64; 2] {
        let elapsed = now.saturating_sub(self.since);
        if elapsed >= self.ticks {
            return self.target;
        }
        std::array::from_fn(|i| {
            let start = i128::from(self.start[i]);
            let delta = i128::from(self.target[i]) - start;
            (start + delta * i128::from(elapsed) / i128::from(self.ticks)) as i64
        })
    }
}

#[derive(Default)]
pub(super) struct Motion {
    frame: u64,
    side: u32,
    entries: BTreeMap<NodeId, Transition>,
}

impl Motion {
    pub fn begin(&mut self, frame: u64, side: u32) {
        if self.side != side || frame < self.frame {
            self.entries.clear();
        }
        self.frame = frame;
        self.side = side;
    }

    fn advance(&mut self, id: NodeId, target: [i64; 2], ticks: u16, span: Option<u32>) -> [i64; 2] {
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
            let mut duration = u64::from(ticks);
            if let Some(full) = span {
                duration = (duration * current[0].abs_diff(target[0])).div_ceil(u64::from(full));
            }
            *entry = Transition {
                start: current,
                target,
                since: self.frame,
                ticks: duration,
            };
        }
        current
    }

    pub fn values(&mut self, id: NodeId, target: [i64; 2], ticks: u16) -> [i64; 2] {
        self.advance(id, target, ticks, None)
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
        let frame = self.advance(id, [i64::from(target), 0], ticks, Some(end - start))[0] as u32;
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
                m.values(NodeId(1), [amount, 100], 8)[0],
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
        assert_eq!(motion.values(NodeId(1), [500, 100], 8), [500, 100]);
    }
}
