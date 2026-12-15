// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded fog edge frames retain the SHP brightness bytes and subframe placement.
use super::{AssetLimits, VisualError, error};
use crate::sprite::MAX_SPRITE_FRAME_EXTENT;
use engine_assets::shp_file::ShpFile;
use std::sync::Arc;

/// Full-canvas index frames. Padding is transparent for fog and neutral for light.
#[derive(Clone, Debug)]
pub struct FogMask {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Arc<[u8]>>,
}

pub(super) fn decode(
    name: &str,
    shape: &ShpFile,
    limits: AssetLimits,
    remaining: &mut usize,
    padding: u8,
) -> Result<Arc<FogMask>, VisualError> {
    let (width, height) = (usize::from(shape.width), usize::from(shape.height));
    let frame_size = width
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= limits.max_frame_pixels)
        .filter(|_| {
            width <= MAX_SPRITE_FRAME_EXTENT as usize && height <= MAX_SPRITE_FRAME_EXTENT as usize
        })
        .ok_or_else(|| error(name, "fog mask canvas exceeds frame budget"))?;
    if shape.frames.is_empty() || shape.frames.len() > 256 {
        return Err(error(name, "fog mask requires 1..=256 frames"));
    }
    let total = frame_size
        .checked_mul(shape.frames.len())
        .ok_or_else(|| error(name, "fog mask size overflow"))?;
    *remaining = remaining
        .checked_sub(total)
        .ok_or_else(|| error(name, "decoded fog mask budget exhausted"))?;
    let mut frames = Vec::with_capacity(shape.frames.len());
    for frame in &shape.frames {
        let mut canvas = vec![padding; frame_size];
        let (fw, fh) = (
            usize::from(frame.frame_width),
            usize::from(frame.frame_height),
        );
        let (fx, fy) = (usize::from(frame.frame_x), usize::from(frame.frame_y));
        if frame.pixels.len() != fw.saturating_mul(fh) {
            return Err(error(name, "invalid fog frame pixels"));
        }
        for row in 0..fh.min(height.saturating_sub(fy)) {
            let count = fw.min(width.saturating_sub(fx));
            let source = row * fw;
            let target = (fy + row) * width + fx;
            if count > 0 {
                canvas[target..target + count]
                    .copy_from_slice(&frame.pixels[source..source + count]);
            }
        }
        frames.push(Arc::from(canvas));
    }
    Ok(Arc::new(FogMask {
        width: width as u32,
        height: height as u32,
        frames,
    }))
}
