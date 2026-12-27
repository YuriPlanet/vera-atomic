// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Common popup chrome. The canvas and overlays use the same theme and label metrics.
use crate::{
    sidebar::SidebarDraw,
    sidebar_render::{measure_height, measure_scaled_text},
    ui_canvas::{
        DialogTheme, FontRole,
        assets::CanvasAssets,
        budget::HudBudget,
        layout::{Rect, intersect},
    },
};

pub(in crate::window) fn accent(theme: Option<&DialogTheme>) -> [f32; 4] {
    theme
        .and_then(|t| t.accent)
        .unwrap_or([48, 78, 97, 255])
        .map(|v| f32::from(v) / 255.)
}

pub(in crate::window) fn highlight(theme: Option<&DialogTheme>) -> [f32; 4] {
    theme
        .and_then(|t| t.highlight)
        .unwrap_or([255, 222, 122, 255])
        .map(|v| f32::from(v) / 255.)
}

pub(in crate::window) fn panel(
    draws: &mut Vec<SidebarDraw>,
    area: Rect,
    theme: Option<&DialogTheme>,
    assets: &mut CanvasAssets,
    scale: f32,
    budget: &mut HudBudget,
) {
    if let Some(bg) = theme.and_then(|theme| theme.panel.as_ref()) {
        draws.extend(assets.draw_budgeted(bg, None, area, area, scale, budget));
    }
}

pub(in crate::window) fn caption(
    out: &mut Vec<SidebarDraw>,
    area: Rect,
    clip: Rect,
    text: &str,
    scale: f32,
    color: [f32; 4],
    budget: &mut HudBudget,
) {
    let value = budget.text(text);
    if value.is_empty() {
        return;
    }
    let [l, t, r, b] = area;
    let w = measure_scaled_text(&value, 1.).max(1.);
    let h = measure_height(FontRole::Body, &value, 1.);
    let size = scale.min(0.91 * (r - l) / w).min(0.85 * (b - t) / h);
    if size <= 0. {
        return;
    }
    let origin = [
        ((l + r - w * size) * 0.5).round(),
        ((t + b - h * size) * 0.5).round(),
    ];
    let clip = intersect(area, clip);
    if budget.take(1) == 1 {
        out.push(SidebarDraw::ClippedText {
            role: FontRole::Body,
            origin: origin.map(|p| p + 1.),
            text: value.clone(),
            color: [0., 0., 0., 0.9],
            scale: size,
            clip,
        });
    }
    out.push(SidebarDraw::ClippedText {
        role: FontRole::Body,
        origin,
        text: value,
        color,
        scale: size,
        clip,
    });
}
