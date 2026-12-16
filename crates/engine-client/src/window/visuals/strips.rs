// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Repeated horizontal runs of opaque/masked SHP frames. Compose once per
//! sheet and length. Unusual spacing or exhausted cache uses individual cells.
use crate::{
    sprite::{MAX_SPRITE_FRAME_EXTENT, SpriteFrame},
    visuals::{OverlayArt, VisualAssets, VisualConfig},
};
use std::{collections::BTreeMap, sync::Arc};

type Run = (u16, i16, u8);
type Sheet = BTreeMap<Run, Arc<SpriteFrame>>;

#[derive(Default)]
pub(super) struct Strips(BTreeMap<OverlayArt, Sheet>);

impl Strips {
    pub(super) fn load(config: &VisualConfig, assets: &VisualAssets) -> Self {
        let mut cache = Self::default();
        let mut budget = 256 * 1024;
        for b in config.insignia.health.values() {
            let [step, dy] = b.spacing;
            if dy != 0 || step <= 0 || b.empty.is_some() {
                continue;
            }
            let sheet = cache.0.entry(b.art.clone()).or_default();
            for index in b.frames {
                let Some(src) = assets.overlay_frame(&b.art, index) else {
                    continue;
                };
                for count in (2..=b.slots).rev() {
                    let key = (index, step, count);
                    if sheet.contains_key(&key) {
                        continue;
                    }
                    let width = src.width + (count as u32 - 1) * step as u32;
                    if width > MAX_SPRITE_FRAME_EXTENT {
                        continue;
                    }
                    let pixels = width * src.height;
                    if pixels > budget {
                        continue;
                    }
                    budget -= pixels;
                    sheet.insert(key, Arc::new(repeat(src, width, step as usize, count)));
                }
            }
        }
        cache
    }
    pub(super) fn get(&self, art: &OverlayArt, key: Run) -> Option<&Arc<SpriteFrame>> {
        self.0.get(art)?.get(&key)
    }
}

fn repeat(src: &SpriteFrame, width: u32, step: usize, count: u8) -> SpriteFrame {
    let size = (width * src.height) as usize;
    let mut rgba = vec![0; size * 4];
    for (i, pixel) in src.rgba().as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] == 0 {
            continue;
        }
        let x = i % src.width as usize;
        let y = i / src.width as usize;
        // Original order is left to right: if masks overlap, the leftmost
        // source column belongs to the last instance and wins.
        for n in 0..count as usize {
            let at = 4 * (y * width as usize + x + step * n);
            if rgba[at + 3] == 0 {
                rgba[at..at + 4].copy_from_slice(pixel);
            }
        }
    }
    SpriteFrame::new(width, src.height, 0, 0, rgba, vec![0.; size])
}

#[test]
fn adjacent_masks_preserve_transparency_and_left_to_right_overlap() {
    let src = SpriteFrame::new(
        3,
        1,
        0,
        0,
        vec![1, 0, 0, 255, 0, 0, 0, 0, 3, 0, 0, 255],
        vec![0.; 3],
    );
    let full = repeat(&src, 7, 2, 3);
    assert_eq!(
        full.rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0])
            .collect::<Vec<_>>(),
        [1, 0, 1, 0, 1, 0, 3]
    );
}
