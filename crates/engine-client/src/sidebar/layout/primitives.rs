// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Progress, SidebarDraw};

fn clip(r: [f32; 4], bounds: [f32; 4]) -> Option<[f32; 4]> {
    crate::sidebar::hud_layout::HudLayout::clip(r, bounds)
}
pub(super) fn rect(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    r: [f32; 4],
    color: [f32; 4],
) -> Option<[f32; 4]> {
    let r = clip(r, bounds)?;
    let r = clip(r.map(f32::round), bounds)?;
    out.push(SidebarDraw::Rect { rect: r, color });
    Some(r)
}
pub(super) fn text(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    origin: [f32; 2],
    value: &str,
    color: [f32; 4],
) {
    text_scaled(out, bounds, origin, value, color, 1);
}
pub(super) fn text_scaled(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    origin: [f32; 2],
    value: &str,
    color: [f32; 4],
    scale: u32,
) {
    let origin = origin.map(f32::round);
    let glyph = scale as f32;
    if origin[0] < bounds[0]
        || origin[1] < bounds[1]
        || origin[1]
            + if value.is_ascii() {
                8.0 * glyph
            } else {
                11.0 * glyph
            }
            > bounds[3]
        || origin[0] >= bounds[2]
    {
        return;
    }
    let mut width = 0.0;
    let text: String = value
        .chars()
        .take_while(|ch| {
            width += if ch.is_ascii() {
                6.0 * glyph
            } else {
                12.0 * glyph
            };
            width <= bounds[2] - origin[0]
        })
        .collect();
    if !text.is_empty() {
        out.push(SidebarDraw::Text {
            origin,
            text,
            color,
            scale,
        });
    }
}
pub(super) fn progress(value: Progress) -> Option<f32> {
    if value.total == 0 {
        return None;
    }
    let amount = value.whole as f64 + f64::from(value.fraction_q32) / 4_294_967_296.0;
    Some((amount / value.total as f64).clamp(0.0, 1.0) as f32)
}
