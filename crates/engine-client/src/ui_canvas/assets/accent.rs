// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Colorize the chroma of decoded art once. Keep neutral metal, highlights and coverage.
use super::ImageSpec;

fn hue([r, g, b]: [u8; 3]) -> Option<([f32; 3], u8, u8)> {
    let low = r.min(g).min(b);
    let chroma = r.max(g).max(b) - low;
    (chroma > 0).then(|| {
        (
            [r, g, b].map(|c| f32::from(c - low) / f32::from(chroma)),
            low,
            chroma,
        )
    })
}

pub(super) fn apply(rgba: &mut [u8], spec: &ImageSpec) {
    let Some([r, g, b, opacity]) = spec.accent else {
        return;
    };
    let source = spec.accent_from.and_then(hue).map(|(v, _, _)| v);
    let tint = [r, g, b].map(|c| f32::from(c) / 255.);
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            continue;
        }
        let Some((color, low, chroma)) = hue([pixel[0], pixel[1], pixel[2]]) else {
            continue;
        };
        // With normalized hue, neighbouring primaries and secondaries are one unit apart.
        // Fade across the source sector, reaching zero before another color is touched.
        let mask = source.map_or(1., |src| {
            let distance = (0..3)
                .map(|i| (color[i] - src[i]).abs())
                .fold(0.0_f32, f32::max);
            (1. - distance).clamp(0., 1.)
        });
        let weight = mask * f32::from(opacity) / 255.;
        for c in 0..3 {
            let target = f32::from(low) + f32::from(chroma) * tint[c];
            let old = f32::from(pixel[c]);
            pixel[c] = (old + (target - old) * weight).round() as u8;
        }
    }
}
