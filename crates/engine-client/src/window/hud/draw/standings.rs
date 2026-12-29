// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn draw(
    context: &DrawContext<'_>,
    counter: &crate::ui_canvas::NamedId<engine_schema::CounterId>,
    area: [f32; 4],
    out: &mut Vec<SidebarDraw>,
    budget: &mut HudBudget,
) {
    let scale = context.layout.scale;
    let text_scale = context.config.display.font_scale(scale);

    if let Some(slots) = context.host.spectator_slots() {
        let row = ((area[3] - area[1]) / (slots.len() + 1) as f32).min(scale * 22.);
        let bottom = area[1] + (slots.len() + 1) as f32 * row;
        if budget.take(1) == 1 {
            out.push(SidebarDraw::Rect {
                rect: [area[0], area[1], area[2], bottom],
                color: [0.035, 0.055, 0.07, 0.9],
            });
        }
        let font = text_scale.min(row / 16.);
        let mut label = |index: usize, s: String, align| {
            let top = area[1] + row * index as f32;
            text_colored(
                out,
                [area[0] + 18. * scale, top, area[2] - 6. * scale, top + row],
                area,
                s,
                align,
                font,
                [1.; 4],
                crate::ui_canvas::FontRole::Body,
                budget,
            );
        };
        label(0, "观战".into(), TextAlign::Left);
        label(
            0,
            format!("第 {} 帧", context.frame.frame),
            TextAlign::Right,
        );
        for (i, &slot) in slots.iter().enumerate() {
            let house = engine_sim::HouseId(i as u32);
            let value = match context.host.sim().house_outcome(house) {
                Some(engine_sim::HouseOutcome::Defeated) => "战败".into(),
                Some(engine_sim::HouseOutcome::Victorious) => "胜利".into(),
                _ => counter
                    .id
                    .and_then(|id| {
                        context
                            .host
                            .sim()
                            .counter(engine_sim::ScopeTarget::House(house), id)
                    })
                    .map_or_else(|| "-".to_owned(), |v| v.to_string()),
            };
            label(i + 1, format!("AI {}", slot + 1), TextAlign::Left);
            label(i + 1, value, TextAlign::Right);
        }
        if let Some(map) = context.minimap.as_ref() {
            for i in 0..slots.len() {
                let y = area[1] + (i as f32 + 1.25) * row;
                if budget.take(1) == 1 {
                    out.push(SidebarDraw::Rect {
                        rect: [
                            area[0] + 4. * scale,
                            y,
                            (area[0] + 13. * scale).min(area[2]),
                            y + row * 0.5,
                        ],
                        color: map.player_color(i),
                    });
                }
            }
        }
    }
}
