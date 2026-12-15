// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared least-recently-used budget for decoded frames and shadow images.
use super::FrameKey;
use crate::sprite::SpriteFrame;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum CacheKey {
    Frame(FrameKey),
    Shadow(u32, u32),
    TerrainShadow(u32, u32),
    IndependentShadow(u32, String, u32),
    VoxelShadow {
        frame: u32,
        material: u32,
        heading: u16,
        section: u32,
        airborne: bool,
        ramp: Option<u8>,
        ground_gradient: Option<[i16; 2]>,
        voxel_pose: Option<crate::visuals::voxel::pose::VoxelPose>,
        offset: [i32; 2],
    },
}

struct Entry {
    frame: Arc<SpriteFrame>,
    bytes: usize,
    used: u64,
}

pub(super) struct FrameCache {
    entries: BTreeMap<CacheKey, Entry>,
    recency: BTreeMap<u64, CacheKey>,
    bytes: usize,
    max_frames: usize,
    max_bytes: usize,
    clock: u64,
}

impl FrameCache {
    #[cfg(all(test, feature = "window"))]
    pub(super) fn usage(&self) -> (usize, usize) {
        (self.entries.len(), self.bytes)
    }
    pub(super) fn new(max_frames: usize, max_bytes: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            recency: BTreeMap::new(),
            bytes: 0,
            max_frames,
            max_bytes,
            clock: 0,
        }
    }

    fn tick(&mut self) -> u64 {
        if self.clock == u64::MAX {
            let keys = std::mem::take(&mut self.recency);
            for (index, (_, key)) in keys.into_iter().enumerate() {
                let used = index as u64;
                self.entries.get_mut(&key).expect("LRU key exists").used = used;
                self.recency.insert(used, key);
            }
            self.clock = self.entries.len() as u64;
        }
        let used = self.clock;
        self.clock += 1;
        used
    }

    pub(super) fn get(&mut self, key: &CacheKey) -> Option<Arc<SpriteFrame>> {
        let old = self.entries.get(key)?.used;
        self.recency.remove(&old);
        let used = self.tick();
        let entry = self.entries.get_mut(key).expect("LRU key exists");
        entry.used = used;
        let result = Arc::clone(&entry.frame);
        self.recency.insert(used, key.clone());
        Some(result)
    }

    pub(super) fn insert(&mut self, key: CacheKey, frame: Arc<SpriteFrame>) {
        // Charge the allocated buffers, including spare capacity. Live Arcs held
        // by callers after eviction are outside this cache's residency budget.
        let Some(bytes) = frame
            .depth
            .capacity()
            .checked_mul(size_of::<f32>())
            .and_then(|depth| depth.checked_add(frame.rgba.capacity()))
        else {
            return;
        };
        #[cfg(all(feature = "app", feature = "window"))]
        let Some(bytes) = frame
            .support_rows
            .capacity()
            .checked_mul(size_of::<Option<(u32, u32, f32)>>())
            .and_then(|rows| bytes.checked_add(rows))
        else {
            return;
        };
        if self.max_frames == 0 || bytes > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.recency.remove(&old.used);
            self.bytes -= old.bytes;
        }
        while self.entries.len() >= self.max_frames || self.bytes > self.max_bytes - bytes {
            let (_, victim) = self.recency.pop_first().expect("nonempty cache");
            self.bytes -= self.entries.remove(&victim).expect("LRU key exists").bytes;
        }
        let used = self.tick();
        self.bytes += bytes;
        self.recency.insert(used, key.clone());
        self.entries.insert(key, Entry { frame, bytes, used });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite(pixels: usize) -> Arc<SpriteFrame> {
        Arc::new(SpriteFrame::new(
            pixels as u32,
            1,
            0,
            0,
            vec![0; pixels * 4],
            vec![0.0; pixels],
        ))
    }

    #[test]
    fn frame_and_shadow_share_lru_and_byte_budget() {
        let frame = CacheKey::Frame(FrameKey {
            writes_depth: true,
            material: 0,
            frame: 0,
            heading: 0,
            remap: None,
            voxel_pose: None,
            voxel_lighting: Default::default(),
            palette_id: 0,
        });
        let shadow = CacheKey::Shadow(0, 0);
        let next = CacheKey::Shadow(1, 0);
        let mut cache = FrameCache::new(2, 16);
        cache.insert(frame.clone(), sprite(1));
        cache.insert(shadow.clone(), sprite(1));
        assert!(cache.get(&frame).is_some());
        cache.insert(next.clone(), sprite(1));
        assert!(cache.get(&shadow).is_none());
        assert!(cache.get(&frame).is_some());
        assert!(cache.get(&next).is_some());
        assert_eq!(cache.bytes, 16);
        cache.insert(shadow.clone(), sprite(2));
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.bytes, 16);
        assert!(cache.get(&shadow).is_some());
    }

    #[test]
    fn oversized_and_disabled_cache_do_not_displace_resident_frames() {
        let key = CacheKey::Shadow(0, 0);
        let mut cache = FrameCache::new(1, 8);
        cache.insert(key.clone(), sprite(1));
        cache.insert(CacheKey::Shadow(1, 0), sprite(2));
        assert!(cache.get(&key).is_some());
        assert_eq!(cache.bytes, 8);
        let mut disabled = FrameCache::new(0, 8);
        disabled.insert(key.clone(), sprite(1));
        assert!(disabled.get(&key).is_none());
        assert_eq!(disabled.bytes, 0);
    }

    #[test]
    fn recency_clock_rollover_preserves_order() {
        let mut cache = FrameCache::new(2, 16);
        let a = CacheKey::Shadow(0, 0);
        let b = CacheKey::Shadow(1, 0);
        cache.insert(a.clone(), sprite(1));
        cache.insert(b.clone(), sprite(1));
        cache.clock = u64::MAX;
        assert!(cache.get(&a).is_some());
        cache.insert(CacheKey::Shadow(2, 0), sprite(1));
        assert!(cache.get(&b).is_none());
        assert!(cache.get(&a).is_some());
    }

    #[test]
    fn default_limits_bound_count_and_allocated_pixel_bytes() {
        let limits = super::super::AssetLimits::default();
        assert_eq!(limits.max_cached_frames, 8192);
        assert_eq!(limits.max_cached_bytes, 128 * 1024 * 1024);
        let mut cache = FrameCache::new(limits.max_cached_frames, limits.max_cached_bytes);
        for index in 0..=limits.max_cached_frames {
            cache.insert(CacheKey::Shadow(index as u32, 0), sprite(1));
        }
        assert_eq!(cache.entries.len(), 8192);
        assert!(cache.get(&CacheKey::Shadow(0, 0)).is_none());
        assert!(cache.get(&CacheKey::Shadow(8192, 0)).is_some());

        // Reserving the payload tests the allocated-byte accounting without
        // touching 128 MiB of physical memory in every test run.
        let large = Arc::new(SpriteFrame::new(
            0,
            0,
            0,
            0,
            Vec::with_capacity(limits.max_cached_bytes),
            Vec::new(),
        ));
        cache.insert(CacheKey::Shadow(9000, 0), large);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.bytes, limits.max_cached_bytes);
        cache.insert(CacheKey::Shadow(9001, 0), sprite(1));
        assert_eq!(cache.bytes, 8);
        assert!(cache.get(&CacheKey::Shadow(9000, 0)).is_none());
    }
}
