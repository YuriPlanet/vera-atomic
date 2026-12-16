// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn seeded_delays_skip_idle_frames() {
    for seed in 0..50 {
        assert_eq!(periodic_age(5, seed, 6, [120, 300]), Some(5));
        assert_eq!(periodic_age(6, seed, 6, [120, 300]), None);
        assert_eq!(periodic_age(125, seed, 6, [120, 300]), None);
        assert!((126..=306).any(|t| periodic_age(t, seed, 6, [120, 300]) == Some(0)));
    }
}

impl SceneVisuals {
    pub(in crate::window::visuals) fn first_twinkle(&self, start: u64) -> (u64, Cell) {
        let cfg = self.config().unwrap();
        let map = self.environment.map.as_ref().unwrap();
        map.initial
            .iter()
            .filter_map(|&(cell, id)| {
                let t = cfg.environment.resources.get(&id)?.twinkle?;
                let duration = cfg.animations.clips[t.clip].duration();
                let f = (start..=start + u64::from(t.delay[1]) + duration)
                    .find(|&f| periodic_age(f, seed(cell), duration, t.delay) == Some(0))?;
                Some((f, cell))
            })
            .min()
            .unwrap()
    }
}
