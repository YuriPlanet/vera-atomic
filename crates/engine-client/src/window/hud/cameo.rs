// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Display a single projection of each active product on its native icon.
use crate::{
    sidebar::{GridVisual, SidebarDraw},
    sidebar_render::{measure_role, measure_scaled_text},
    ui_canvas::{budget::HudBudget, layout::intersect},
};

pub(super) fn clock_frame(progress: f32, count: usize, first: u32) -> Option<u32> {
    let last = u32::try_from(count.checked_sub(1)?).ok()?;
    let stage = (progress.clamp(0., 1.) * last as f32).round() as u32;
    Some(first.saturating_add(stage).min(last))
}

/// Keep the quantity against the right edge. A paused label uses the
/// remaining width, and a lone label stays centered. Both share the icon clip.
pub(super) fn labels(
    out: &mut Vec<SidebarDraw>,
    slot: &GridVisual,
    color: [f32; 4],
    scale: f32,
    hold_image: bool,
    budget: &mut HudBudget,
) {
    let [left, top, right, bottom] = slot.rect;
    let mut limit = right;
    let mut label = |value: &str, start: f32, size: f32, role: crate::ui_canvas::FontRole| {
        let height = crate::sidebar_render::measure_height(role, value, 1.);
        let bounds = [
            start - 2. * size,
            top,
            start + measure_role(role, value, size) + 2. * size,
            (top + (height + 2.) * size).min(bottom),
        ];
        let clip = intersect(slot.clip, bounds);
        if clip[0] < clip[2] && clip[1] < clip[3] && budget.take(2) == 2 {
            out.push(SidebarDraw::Rect {
                rect: clip,
                color: [0., 0., 0., 0.60],
            });
            out.push(SidebarDraw::ClippedText {
                role,
                origin: [start.round(), top + size],
                text: value.to_owned(),
                color,
                scale: size,
                clip,
            });
        }
    };
    if let Some(n) = slot.quantity {
        let digits = n.to_string();
        let w = measure_scaled_text(&digits, scale);
        label(&digits, right - w, scale, crate::ui_canvas::FontRole::Body);
        limit -= w + 2. * scale;
    }
    if let Some(text) = slot
        .caption
        .as_deref()
        .filter(|s| !s.is_empty() && !hold_image)
    {
        let available = limit - left - 4. * scale;
        if available <= 0. {
            return;
        }
        let width = measure_role(slot.caption_role, text, 1.).max(1.);
        let fit = (available / width).min(scale);
        let x = if slot.quantity.is_some() {
            left + 2. * scale
        } else {
            left + (right - left - width * fit) * 0.5
        };
        label(text, x, fit, slot.caption_role);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_uses_configured_origin_and_nearest_stage_even_with_short_art() {
        for (p, f) in [
            (0., 1),
            (0.01, 2),
            (0.25, 15),
            (0.50, 28),
            (0.99, 54),
            (1., 54),
        ] {
            assert_eq!(clock_frame(p, 55, 1), Some(f));
        }
        assert_eq!(clock_frame(0., 5, 0), Some(0));
        assert_eq!(clock_frame(0.5, 1, 1), Some(0));
        assert_eq!(clock_frame(0.5, 0, 1), None);
    }
}
