// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Wall-clock hover shared by screen controls, production items and world labels.
use std::time::Instant;

pub(super) struct Hover<K>(Option<(K, [f32; 2], Instant)>);
impl<K> Default for Hover<K> {
    fn default() -> Self {
        Self(None)
    }
}
impl<K: Copy + Eq> Hover<K> {
    pub(super) fn visible(
        &mut self,
        key: Option<K>,
        pointer: [f32; 2],
        now: Instant,
        delay_ms: u64,
        duration_ms: u64,
    ) -> bool {
        let Some(key) = key else {
            self.0 = None;
            return false;
        };
        let here = pointer.map(f32::floor);
        let since = match self.0 {
            Some((last, at, since)) if last == key && at == here => since,
            _ => {
                self.0 = Some((key, here, now));
                now
            }
        };
        let elapsed = now.saturating_duration_since(since).as_millis();
        let delay = u128::from(delay_ms);
        (delay..delay + u128::from(duration_ms)).contains(&elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn motion_restarts_delay_but_repainting_does_not_extend_duration() {
        let now = Instant::now();
        let mut clock = Hover::default();
        let mut shows = |key, x, ms, delay| {
            clock.visible(key, [x, 5.], now + Duration::from_millis(ms), delay, 10_000)
        };
        assert!(!shows(Some(1), 3., 0, 1000));
        assert!(!shows(Some(1), 4., 999, 1000));
        assert!(!shows(Some(1), 4.5, 1000, 1000));
        assert!(shows(Some(1), 4., 1999, 1000));
        assert!(!shows(Some(1), 4., 11_999, 1000));
        assert!(shows(Some(2), 4., 12_000, 0));
        assert!(!shows(Some(2), 4., 22_000, 0));
        // The production item at the very same pixel changes after scrolling.
        assert!(shows(Some(3), 4., 22_001, 0));
        assert!(!shows(None, 4., 22_002, 0));
        assert!(!shows(Some(3), 4., 22_003, 1000));
    }
}
