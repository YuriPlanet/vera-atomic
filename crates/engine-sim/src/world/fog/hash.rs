// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{FogState, Reverse};
use crate::hash::HashSink;

impl FogState {
    pub(crate) fn hash(&self, h: &mut impl HashSink) {
        // Zero denotes disabled fog. Include room policy even before any
        // differences in exploration, occupancy or unit targeting occur.
        h.u8(1 + self.mode.wire());
        h.u64(self.explored.len() as u64);
        h.masks(&self.explored);
        h.masks(&self.visible);
        h.u64(self.counts.len() as u64);
        h.counts(&self.counts);
        h.u32(self.map_sight_mask);
        h.counts(&self.map_sight_counts);
        h.counts(&self.map_sight_sources);
        h.masks(&self.map_shroud_mask);
        h.counts(&self.map_shroud_counts);
        for source in &self.map_shroud_sources {
            match source {
                Some(source) => {
                    h.u8(1);
                    h.u16(source.house);
                    h.u32(source.mask);
                    h.u16(source.radius);
                    h.u32(source.center.x as u32);
                    h.u32(source.center.y as u32);
                }
                None => h.u8(0),
            }
        }
        let timers = self.timers.clone().into_sorted_vec();
        h.u64(self.expiry_work as u64);
        h.u64(timers.len() as u64);
        for Reverse((end, house, x, y, radius)) in timers {
            h.u64(end);
            h.u32(house);
            h.u32(x as u32);
            h.u32(y as u32);
            h.u32(u32::from(radius));
        }
    }
}
