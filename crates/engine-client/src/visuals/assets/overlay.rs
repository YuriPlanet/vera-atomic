// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional, bounded full-canvas UI frames shared by all overlay consumers.
use super::{VisualAssets, load};
use crate::{
    sprite::{MAX_SPRITE_FRAME_EXTENT, SpriteFrame},
    visuals::OverlayArt,
};
use engine_assets::{ArchiveSource, SharedBytes, pal_file::Palette, shp_file::ShpFile};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

impl VisualAssets {
    /// A declared overlay frame, or None when the artwork was unavailable or invalid.
    pub fn overlay_frame(&self, art: &OverlayArt, index: u16) -> Option<&Arc<SpriteFrame>> {
        self.overlay_frames.get(art)?.get(&index)
    }
}

/// Loads optional resources after required scene assets, sharing all existing budgets.
pub(super) fn load(
    assets: &mut VisualAssets,
    frames: Vec<(&OverlayArt, u16)>,
    source: &impl ArchiveSource,
    raw: &mut BTreeMap<String, Option<SharedBytes>>,
    source_left: &mut usize,
    pixels_left: &mut usize,
    shp_index: &mut load::ShpIndex,
) -> (usize, usize) {
    let keys: BTreeSet<_> = frames.into_iter().collect();
    let mut failed_images = BTreeSet::new();
    let mut failed_palettes = BTreeSet::new();
    let mut used_bytes = 0;
    let mut count = 0;
    for (art, index) in keys {
        let (image, palette) = (&art.image, &art.palette);
        if count >= assets.limits.max_cached_frames {
            break;
        }
        if failed_images.contains(image) || failed_palettes.contains(palette) {
            continue;
        }
        if !assets.palettes.contains_key(palette) {
            let parsed = load::read_asset(
                source,
                palette,
                raw,
                source_left,
                assets.limits.max_asset_bytes.min(768),
            )
            .ok()
            .and_then(|bytes| Palette::from_bytes(&bytes).ok());
            let Some(parsed) = parsed else {
                failed_palettes.insert(palette);
                continue;
            };
            assets.palettes.insert(palette.clone(), parsed);
        }
        if load::load_shp(
            assets,
            source,
            image,
            raw,
            source_left,
            pixels_left,
            shp_index,
        )
        .is_err()
        {
            failed_images.insert(image);
            continue;
        }
        if shp_index
            .invalid
            .get(image)
            .is_some_and(|bad| bad.binary_search(&usize::from(index)).is_ok())
        {
            continue;
        }
        let shape = &assets.shps[image];
        let Some((pixels, bytes)) = canvas_size(shape, assets.limits.max_frame_pixels) else {
            continue;
        };
        if bytes > assets.limits.max_cached_bytes - used_bytes {
            continue;
        }
        let Some(frame) = canvas(shape, &assets.palettes[palette], index, pixels, art.opacity)
        else {
            continue;
        };
        used_bytes += bytes;
        assets
            .overlay_frames
            .entry(art.clone())
            .or_default()
            .insert(index, Arc::new(frame));
        count += 1;
    }
    (count, used_bytes)
}

fn canvas_size(shape: &ShpFile, max_pixels: usize) -> Option<(usize, usize)> {
    let width = usize::from(shape.width);
    let height = usize::from(shape.height);
    if width == 0
        || height == 0
        || width > MAX_SPRITE_FRAME_EXTENT as usize
        || height > MAX_SPRITE_FRAME_EXTENT as usize
    {
        return None;
    }
    let pixels = width.checked_mul(height).filter(|&n| n <= max_pixels)?;
    Some((pixels, pixels.checked_mul(8)?))
}

fn canvas(
    shape: &ShpFile,
    palette: &Palette,
    index: u16,
    pixels: usize,
    opacity: u8,
) -> Option<SpriteFrame> {
    let frame = shape.frames.get(usize::from(index))?;
    let (fw, fh) = (
        usize::from(frame.frame_width),
        usize::from(frame.frame_height),
    );
    if frame.pixels.len() != fw.checked_mul(fh)? {
        return None;
    }
    let (width, height) = (usize::from(shape.width), usize::from(shape.height));
    let (fx, fy) = (usize::from(frame.frame_x), usize::from(frame.frame_y));
    let mut rgba = vec![0; pixels.checked_mul(4)?];
    for y in 0..fh.min(height.saturating_sub(fy)) {
        for x in 0..fw.min(width.saturating_sub(fx)) {
            let color_index = frame.pixels[y * fw + x];
            if color_index == 0 {
                continue;
            }
            let color = palette.color(color_index);
            let target = ((fy + y) * width + fx + x) * 4;
            rgba[target..target + 4].copy_from_slice(&[color.r, color.g, color.b, opacity]);
        }
    }
    if !rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
        return None;
    }
    Some(SpriteFrame::new(
        u32::from(shape.width),
        u32::from(shape.height),
        0,
        0,
        rgba,
        vec![0.0; pixels],
    ))
}
