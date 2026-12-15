// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Budget GPU materials while protecting every frame needed by the current draw.
use super::*;
use std::collections::{HashMap, HashSet};

pub(super) const MATERIAL_BYTES: usize = 128 * 1024 * 1024;
const MATERIAL_FRAMES: usize = 8192;

pub(super) struct Material {
    pub(super) frame: Arc<SpriteFrame>,
    pub(super) bind_group: wgpu::BindGroup,
}

pub(super) struct Materials {
    pub(super) entries: HashMap<usize, Material>,
    pub(super) bytes: usize,
    pub(super) max_bytes: usize,
    pub(super) max_entries: usize,
    protected: HashSet<usize>,
    last_key: Option<usize>,
}

impl Default for Materials {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            max_bytes: MATERIAL_BYTES,
            max_entries: MATERIAL_FRAMES,
            protected: HashSet::new(),
            last_key: None,
        }
    }
}

impl Materials {
    pub(super) fn begin_frame<'a>(&mut self, frames: impl Iterator<Item = &'a Arc<SpriteFrame>>) {
        self.protected.clear();
        self.last_key = None;
        let mut previous = None;
        for frame in frames {
            let key = Arc::as_ptr(frame) as usize;
            if previous != Some(key) {
                self.protected.insert(key);
                previous = Some(key);
            }
        }
    }

    pub(super) fn prepare(
        &mut self,
        item: &SpriteInstance,
        upload: impl FnOnce(Arc<SpriteFrame>) -> Material,
    ) -> Result<Option<usize>, Box<dyn Error>> {
        if item.position.iter().any(|p| !p.is_finite())
            || !item.opacity.is_finite()
            || item.tint.iter().any(|p| !p.is_finite())
            || item.lighting.iter().any(|p| !p.is_finite())
        {
            return Err("invalid sprite frame or world position".into());
        }
        if item.opacity <= 0.0 {
            return Ok(None);
        }
        self.prepare_frame(&item.frame, upload).map(Some)
    }

    pub(super) fn prepare_frame(
        &mut self,
        frame: &Arc<SpriteFrame>,
        upload: impl FnOnce(Arc<SpriteFrame>) -> Material,
    ) -> Result<usize, Box<dyn Error>> {
        let key = Arc::as_ptr(frame) as usize;
        // A successful lookup pins this frame until the next distinct request.
        // Invalidate before any eviction, including a failed admission.
        if self.last_key == Some(key) {
            return Ok(key);
        }
        self.last_key = None;
        if self.entries.contains_key(&key) {
            self.last_key = Some(key);
            return Ok(key);
        }
        if !frame.valid() {
            return Err("invalid sprite frame".into());
        }
        let size = frame.rgba.len() + frame.depth.len() * 4;
        if size > self.max_bytes {
            return Err("sprite GPU cache budget exhausted".into());
        }
        if self.bytes > self.max_bytes - size || self.entries.len() >= self.max_entries {
            // Release only idle materials. Current-draw and reload-candidate
            // frames stay pinned even when they occur later in draw order.
            let mut bytes = self.bytes;
            let mut count = self.entries.len();
            self.entries.retain(|key, material| {
                if (bytes > self.max_bytes - size || count >= self.max_entries)
                    && !self.protected.contains(key)
                {
                    bytes -= material.frame.rgba.len() + material.frame.depth.len() * 4;
                    count -= 1;
                    false
                } else {
                    true
                }
            });
            self.bytes = bytes;
        }
        if self.bytes > self.max_bytes - size || self.entries.len() >= self.max_entries {
            return Err("sprite GPU cache budget exhausted".into());
        }
        self.entries.insert(key, upload(Arc::clone(frame)));
        self.last_key = Some(key);
        self.bytes += size;
        Ok(key)
    }
}
