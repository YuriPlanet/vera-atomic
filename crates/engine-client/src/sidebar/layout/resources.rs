// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Configured sidebar resources, power and localized status in a canvas region.
use super::{Sidebar, SidebarDraw};
use engine_render_proto::ui::UiBindingPacket;

impl Sidebar {
    #[allow(clippy::too_many_arguments)]
    pub fn canvas_readout(
        &self,
        packet: Option<&UiBindingPacket>,
        rect: [f32; 4],
        clip: [f32; 4],
        scale: f32,
        hints_only: bool,
        hints: &[(&str, &str)],
        budget: &mut crate::ui_canvas::budget::HudBudget,
    ) -> Vec<SidebarDraw> {
        let bounds = crate::ui_canvas::layout::intersect(rect, clip);
        if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] || !scale.is_finite() || scale <= 0.0 {
            return Vec::new();
        }
        let mut draws = Vec::new();
        let mut y = rect[1];
        let color = [0.92, 0.92, 0.88, 1.0];
        let add = |draws: &mut Vec<SidebarDraw>,
                   y: f32,
                   text: String,
                   color,
                   budget: &mut crate::ui_canvas::budget::HudBudget| {
            if y + 8.0 * scale <= bounds[1] || y >= bounds[3] {
                return;
            }
            let text = budget.text(&text);
            if !text.is_empty() {
                draws.push(SidebarDraw::ClippedText {
                    role: crate::ui_canvas::FontRole::Body,
                    origin: [rect[0], y],
                    text,
                    color,
                    scale,
                    clip: bounds,
                });
            }
        };
        // The final row needs its 11-pixel glyph/bar height, not a full
        // 12-pixel advance to an absent following row.
        let available = (bounds[3] - rect[1]).max(0.0);
        let content_height = 11.0 * scale;
        let rows = if available < content_height {
            0
        } else {
            1 + ((available - content_height) / (12.0 * scale)).floor() as usize
        };
        let power_rows = usize::from(!hints_only && self.config.power_meter.is_some() && rows > 0);
        let hint_rows = hints.len().min(rows.saturating_sub(power_rows));
        let resource_rows = if hints_only {
            0
        } else {
            rows.saturating_sub(power_rows + hint_rows)
        };
        let resource_bottom = rect[1] + resource_rows as f32 * 12.0 * scale;
        for resource in &self.config.resources {
            let value = packet.and_then(|packet| {
                packet
                    .resources
                    .iter()
                    .find(|value| value.counter == resource.counter.0)
            });
            if y + 8.0 * scale > resource_bottom || budget.remaining() == 0 {
                break;
            }
            add(
                &mut draws,
                y,
                value.map_or_else(
                    || format!("{}: ?", resource.label),
                    |value| format!("{}: {}", resource.label, value.value),
                ),
                color,
                budget,
            );
            y += 12.0 * scale;
        }
        if let Some(config) = self.config.power_meter
            && power_rows > 0
        {
            let reading = packet.and_then(|packet| config.reading(&packet.resources));
            let label = reading.map_or_else(
                || format!("{}: ?", self.text("UI:POWER", "POWER")),
                |value| {
                    format!(
                        "{}: {}/{}{}",
                        self.text("UI:POWER", "POWER"),
                        value.supply,
                        value.demand,
                        if value.low {
                            format!(" {}", self.text("UI:LOWPOWER", "LOW POWER"))
                        } else {
                            String::new()
                        }
                    )
                },
            );
            add(
                &mut draws,
                y,
                label,
                if reading.is_some_and(|value| value.low) {
                    [1.0, 0.3, 0.2, 1.0]
                } else {
                    color
                },
                budget,
            );
            if let Some(reading) = reading
                && budget.take(1) == 1
            {
                let width = (rect[2] - rect[0]).max(0.0) * reading.supply_ratio;
                let bar = crate::ui_canvas::layout::intersect(
                    [rect[0], y + 9.0 * scale, rect[0] + width, y + 11.0 * scale],
                    bounds,
                );
                if bar[0] < bar[2] && bar[1] < bar[3] {
                    draws.push(SidebarDraw::Rect {
                        rect: bar,
                        color: if reading.low {
                            [0.85, 0.2, 0.15, 1.0]
                        } else {
                            [0.2, 0.75, 0.3, 1.0]
                        },
                    });
                }
            }
            y += 12.0 * scale;
        }
        for &(key, fallback) in hints.iter().take(hint_rows) {
            if y >= bounds[3] || budget.remaining() == 0 {
                break;
            }
            add(
                &mut draws,
                y,
                self.text(key, fallback).to_owned(),
                color,
                budget,
            );
            y += 12.0 * scale;
        }
        draws
    }
}
