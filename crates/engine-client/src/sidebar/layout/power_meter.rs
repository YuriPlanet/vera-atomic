// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Sidebar, SidebarDraw, rect, text};
use engine_render_proto::ui::UiBindingPacket;

impl Sidebar {
    pub(super) fn draw_power_meter(
        &self,
        draws: &mut Vec<SidebarDraw>,
        bounds: [f32; 4],
        y: f32,
        packet: &UiBindingPacket,
    ) -> f32 {
        let Some(config) = self.config.power_meter else {
            return y;
        };
        let reading = config.reading(&packet.resources);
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
        let color = if reading.is_some_and(|value| value.low) {
            [1.0, 0.3, 0.2, 1.0]
        } else {
            [0.92, 0.92, 0.88, 1.0]
        };
        text(draws, bounds, [bounds[0] + 4.0, y], &label, color);
        let frame = [bounds[0] + 4.0, y + 11.0, bounds[2] - 4.0, y + 20.0];
        rect(draws, bounds, frame, [0.12, 0.12, 0.12, 1.0]);
        if let Some(value) = reading {
            let bar = [
                frame[0] + 1.0,
                frame[1] + 1.0,
                frame[2] - 1.0,
                frame[3] - 1.0,
            ];
            let width = (bar[2] - bar[0]).max(0.0);
            let fill = [bar[0], bar[1], bar[0] + width * value.supply_ratio, bar[3]];
            rect(
                draws,
                bounds,
                fill,
                if value.low {
                    [0.85, 0.2, 0.15, 1.0]
                } else {
                    [0.2, 0.75, 0.3, 1.0]
                },
            );
            if value.demand > 0 {
                let marker = (bar[0] + width * value.demand_ratio).min(bar[2] - 1.0);
                rect(
                    draws,
                    bounds,
                    [marker, bar[1], marker + 1.0, bar[3]],
                    [1.0, 1.0, 1.0, 1.0],
                );
            }
        }
        y + 24.0
    }
}
