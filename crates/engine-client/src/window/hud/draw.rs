// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Convert the resolved canvas into ordered presentation draw commands.
mod standings;
use crate::window::{
    minimap::{Minimap, MinimapRects},
    sidebar::LOCAL_HOUSE,
};
use crate::{
    Camera,
    session::SessionHost,
    sidebar::{SidebarDraw, power_meter::ratio as supply_demand_ratio},
    ui_canvas::{
        BarValue, CanvasConfig, NodeId, Orientation, SliderTarget, TextAlign, TextValue, Widget,
        assets::CanvasAssets,
        budget::HudBudget,
        layout::{CanvasLayout, intersect},
    },
};
mod readout_values;
use engine_render_proto::RenderFramePacket;
use engine_sim::ScopeTarget;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct DrawContext<'a> {
    pub motion: &'a mut super::motion::Motion,
    pub config: &'a CanvasConfig,
    pub layout: &'a CanvasLayout,
    pub host: &'a SessionHost,
    pub frame: &'a RenderFramePacket,
    pub camera: &'a Camera,
    pub minimap: Option<&'a mut Minimap>,
    pub visuals: Option<&'a crate::window::visuals::SceneVisuals>,
    pub disabled: &'a BTreeSet<NodeId>,
    pub counts: &'a BTreeMap<NodeId, engine_sim::DispatchSummary>,
    pub timers: &'a BTreeMap<NodeId, (u64, u64)>,
    pub active: &'a BTreeSet<NodeId>,
    pub hover: Option<NodeId>,
    pub pressed: Option<NodeId>,
    pub settings: crate::window::settings::PanelValues,
    pub extras: &'a BTreeMap<NodeId, Vec<SidebarDraw>>,
}

pub(super) fn power_levels(host: &SessionHost, value: &BarValue) -> Option<(i64, i64)> {
    let BarValue::SupplyDemand {
        supply,
        demand,
        offline,
    } = value
    else {
        return None;
    };
    crate::sidebar::power_meter::supply_demand(
        supply.id?,
        demand.id?,
        offline.as_ref().and_then(|v| v.id),
        |id| counter(host, Some(id)),
    )
}

pub(super) fn counter(host: &SessionHost, id: Option<engine_schema::CounterId>) -> Option<i64> {
    host.sim().counter(ScopeTarget::House(LOCAL_HOUSE), id?)
}

fn visible_rect(rect: [f32; 4], clip: [f32; 4]) -> Option<[f32; 4]> {
    let area = intersect(rect, clip);
    (area[0] < area[2] && area[1] < area[3]).then_some(area)
}

fn minimap_draw_clip(online: bool, content: [f32; 4], clip: [f32; 4]) -> Option<[f32; 4]> {
    if online {
        visible_rect(content, clip)
    } else {
        Some(clip)
    }
}

fn add_clipped(
    out: &mut Vec<SidebarDraw>,
    items: Vec<SidebarDraw>,
    clip: [f32; 4],
    budget: &mut HudBudget,
    charge: bool,
) {
    for item in items {
        match item {
            SidebarDraw::Rect { rect, color } => {
                if let Some(rect) = visible_rect(rect, clip)
                    && (!charge || budget.take(1) == 1)
                {
                    out.push(SidebarDraw::Rect { rect, color });
                }
            }
            SidebarDraw::Text {
                origin,
                text,
                color,
                scale,
            } => {
                let text = if charge { budget.text(&text) } else { text };
                if !text.is_empty() {
                    out.push(SidebarDraw::ClippedText {
                        role: crate::ui_canvas::FontRole::Body,
                        origin,
                        text,
                        color,
                        scale: scale as f32,
                        clip,
                    });
                }
            }
            SidebarDraw::ClippedText {
                role,
                origin,
                text,
                color,
                scale,
                clip: own,
            } => {
                let text = if charge { budget.text(&text) } else { text };
                if !text.is_empty() {
                    out.push(SidebarDraw::ClippedText {
                        role,
                        origin,
                        text,
                        color,
                        scale,
                        clip: intersect(own, clip),
                    });
                }
            }
            SidebarDraw::Cameo {
                rect,
                clip: own,
                image,
            } if !charge || budget.take(1) == 1 => out.push(SidebarDraw::Cameo {
                rect,
                clip: intersect(own, clip),
                image,
            }),
            SidebarDraw::Texture {
                rect,
                clip: own,
                image,
            } if !charge || budget.take(1) == 1 => out.push(SidebarDraw::Texture {
                rect,
                clip: intersect(own, clip),
                image,
            }),
            _ => {}
        }
    }
}

fn text(
    out: &mut Vec<SidebarDraw>,
    rect: [f32; 4],
    clip: [f32; 4],
    value: String,
    align: TextAlign,
    scale: f32,
    budget: &mut HudBudget,
) {
    let width = crate::sidebar_render::measure_scaled_text(&value, 1.);
    let height =
        crate::sidebar_render::measure_height(crate::ui_canvas::FontRole::Body, &value, 1.);
    let scale = scale
        .min((rect[2] - rect[0]) / width.max(1.))
        .min((rect[3] - rect[1]) / height);
    let mut centered = rect;
    if align == TextAlign::Center {
        centered[1] += (rect[3] - rect[1] - height * scale).max(0.) * 0.5;
    }
    text_colored(
        out,
        centered,
        clip,
        value,
        align,
        scale,
        [0.95, 0.95, 0.86, 1.0],
        crate::ui_canvas::FontRole::Body,
        budget,
    );
}

#[allow(clippy::too_many_arguments)]
fn text_colored(
    out: &mut Vec<SidebarDraw>,
    rect: [f32; 4],
    clip: [f32; 4],
    value: String,
    align: TextAlign,
    scale: f32,
    color: [f32; 4],
    role: crate::ui_canvas::FontRole,
    budget: &mut HudBudget,
) {
    let value = budget.text(&value);
    if value.is_empty() {
        return;
    }
    let width = crate::sidebar_render::measure_role(role, &value, scale);
    let x = match align {
        TextAlign::Left => rect[0],
        TextAlign::Center => (rect[0] + rect[2] - width) / 2.0,
        TextAlign::Right => rect[2] - width,
    };
    let top = rect[1];
    out.push(SidebarDraw::ClippedText {
        role,
        origin: [x, top],
        text: value,
        color,
        scale,
        clip: intersect(rect, clip),
    });
}

fn show_button_label(mode: crate::ui_canvas::LabelMode, draws: &[SidebarDraw]) -> bool {
    mode == crate::ui_canvas::LabelMode::Always
        || !draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Texture { .. }))
}

fn fallback_button_color(disabled: bool, active: bool) -> [f32; 4] {
    if disabled {
        [0.15, 0.15, 0.15, 1.0]
    } else if active {
        [0.30, 0.42, 0.32, 1.0]
    } else {
        [0.24, 0.31, 0.27, 1.0]
    }
}

pub(super) fn canvas_draws(
    mut context: DrawContext<'_>,
    assets: &mut CanvasAssets,
    budget: &mut HudBudget,
) -> Vec<SidebarDraw> {
    let mut out = Vec::new();
    let scale = context.layout.scale;
    let theme = context
        .host
        .houses()
        .get(LOCAL_HOUSE.0 as usize)
        .and_then(|h| context.config.layout_for_side(h.side))
        .map(|l| &l.dialog);
    let text_scale = context.config.display.font_scale(scale);
    for placed in &context.layout.nodes {
        let Some(node) = context.config.node(placed.id) else {
            continue;
        };
        budget.enter(node.id);
        let Some(area) = visible_rect(placed.rect, placed.clip) else {
            continue;
        };
        match &node.widget {
            Widget::Image(spec) => out.extend(assets.draw_budgeted(
                spec,
                None,
                placed.rect,
                placed.clip,
                scale,
                budget,
            )),
            Widget::Button(button) => {
                let disabled = context.disabled.contains(&node.id);
                let active = context.pressed == Some(node.id) || context.active.contains(&node.id);
                let frame = if disabled {
                    button.disabled_frame
                } else if active {
                    button.pressed_frame
                } else if context.hover == Some(node.id) {
                    button.hover_frame
                } else {
                    None
                };
                let image = button
                    .image
                    .as_ref()
                    .or_else(|| theme.filter(|_| button.dialog)?.button.as_ref())
                    .map(|spec| {
                        assets.draw_budgeted(spec, frame, placed.rect, placed.clip, scale, budget)
                    })
                    .unwrap_or_default();
                let show_label = show_button_label(button.label_mode, &image);
                if image.is_empty() && budget.take(1) == 1 {
                    out.push(SidebarDraw::Rect {
                        rect: area,
                        color: if button.dialog && !disabled {
                            super::dialog::accent(theme)
                        } else {
                            fallback_button_color(disabled, active)
                        },
                    });
                } else {
                    out.extend(image);
                }
                if disabled && button.dialog && budget.take(1) == 1 {
                    out.push(SidebarDraw::Rect {
                        rect: area,
                        color: [0.01, 0.02, 0.025, 0.64],
                    });
                }
                if show_label {
                    let title = context.settings.label(button, context.config.display);
                    if button.dialog {
                        let color = if disabled {
                            [0.47, 0.49, 0.50, 1.]
                        } else if context.hover == Some(node.id) {
                            super::dialog::highlight(theme)
                        } else {
                            [0.98, 0.97, 0.86, 1.]
                        };
                        super::dialog::caption(
                            &mut out,
                            placed.rect,
                            area,
                            &title,
                            text_scale * 1.38,
                            color,
                            budget,
                        );
                    } else {
                        text(
                            &mut out,
                            placed.rect,
                            placed.clip,
                            title,
                            TextAlign::Center,
                            text_scale,
                            budget,
                        );
                    }
                }
            }
            Widget::CounterText(value) => {
                let (content, color) = readout_values::resolve(
                    value,
                    node.id,
                    context.host,
                    context.frame.frame,
                    context.motion,
                );
                let mut font_scale = text_scale * f32::from(value.scale_percent) / 100.0;
                if value.fit_width {
                    let width = crate::sidebar_render::measure_role(value.font, &content, 1.0);
                    font_scale = font_scale.min((placed.rect[2] - placed.rect[0]) / width.max(1.0));
                }
                let height =
                    crate::sidebar_render::measure_height(value.font, &content, font_scale);
                let free = (placed.rect[3] - placed.rect[1] - height).max(0.0);
                let mut rect = placed.rect;
                rect[1] += match value.valign {
                    crate::ui_canvas::TextVAlign::Top => 0.0,
                    crate::ui_canvas::TextVAlign::Center => free * 0.5,
                    crate::ui_canvas::TextVAlign::Bottom => free,
                };
                text_colored(
                    &mut out,
                    rect,
                    placed.clip,
                    content,
                    value.align,
                    font_scale,
                    color.map_or([0.95, 0.95, 0.86, 1.0], |c| {
                        c.map(|channel| f32::from(channel) / 255.0)
                    }),
                    value.font,
                    budget,
                );
            }
            Widget::CounterBar(bar) => {
                if bar.segment_style.is_some() {
                    let values = power_levels(context.host, &bar.value);

                    out.extend(super::power_bar::draw(
                        bar,
                        placed,
                        context.layout,
                        assets,
                        budget,
                        values,
                        (node.pulse_ticks, Some((context.motion, node.id))),
                    ));
                } else {
                    let ratio = match &bar.value {
                        BarValue::SupplyDemand { .. } => power_levels(context.host, &bar.value)
                            .map(|(s, d)| supply_demand_ratio(s, d)),
                        BarValue::CounterMax { counter: id, max } => {
                            counter(context.host, id.id).map(|v| v.max(0) as f32 / *max as f32)
                        }
                    }
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                    if budget.take(1) == 1 {
                        out.push(SidebarDraw::Rect {
                            rect: area,
                            color: [0.08, 0.10, 0.09, 1.0],
                        });
                    }
                    let segments = usize::from(bar.segments.max(1));
                    let filled = if segments == 1 {
                        usize::from(ratio > 0.0)
                    } else {
                        (ratio * segments as f32).ceil() as usize
                    };
                    for index in 0..filled.min(segments) {
                        if budget.remaining() == 0 {
                            budget.take(1);
                            break;
                        }
                        let mut fill = placed.rect;
                        match bar.orientation {
                            Orientation::Horizontal => {
                                let pitch = (placed.rect[2] - placed.rect[0]) / segments as f32;
                                fill[0] += pitch * index as f32;
                                fill[2] = fill[0] + pitch * if segments == 1 { ratio } else { 1.0 };
                            }
                            Orientation::Vertical => {
                                let natural = (bar.tile_height as f32 * scale).max(1.0);
                                let pitch = if segments == 1 {
                                    placed.rect[3] - placed.rect[1]
                                } else {
                                    natural.min((placed.rect[3] - placed.rect[1]) / segments as f32)
                                };
                                fill[3] -= pitch * index as f32;
                                fill[1] = fill[3] - pitch * if segments == 1 { ratio } else { 1.0 };
                            }
                        }
                        if let Some(spec) = &bar.image {
                            let image =
                                assets.draw_budgeted(spec, None, fill, placed.clip, scale, budget);
                            if image.is_empty() {
                                if let Some(fill) = visible_rect(fill, placed.clip)
                                    && budget.take(1) == 1
                                {
                                    out.push(SidebarDraw::Rect {
                                        rect: fill,
                                        color: [0.25, 0.8, 0.35, 1.0],
                                    });
                                }
                            } else {
                                out.extend(image);
                            }
                        } else if let Some(fill) = visible_rect(fill, placed.clip)
                            && budget.take(1) == 1
                        {
                            out.push(SidebarDraw::Rect {
                                rect: fill,
                                color: [0.25, 0.8, 0.35, 1.0],
                            });
                        }
                    }
                }
            }
            Widget::Standings(counter) => {
                standings::draw(&context, counter, area, &mut out, budget)
            }
            Widget::Minimap(map) => {
                let disabled = context.disabled.contains(&node.id);
                let content = map.content_rect(placed.rect, scale);
                if disabled && context.frame.radar_enabled {
                    if budget.take(1) == 1 {
                        out.push(SidebarDraw::Rect {
                            rect: area,
                            color: [0.04, 0.04, 0.04, 1.0],
                        });
                    }
                } else if let Some(clip) =
                    minimap_draw_clip(context.frame.radar_enabled, content, placed.clip)
                    && let Some(minimap) = context.minimap.as_deref_mut()
                {
                    let items = minimap.draws_budgeted(
                        MinimapRects {
                            outer: placed.rect,
                            content,
                            tactical: context.layout.tactical,
                        },
                        context.camera,
                        context.frame,
                        budget,
                        context.visuals,
                    );
                    add_clipped(&mut out, items, clip, budget, false);
                }
                let online = !disabled && context.frame.radar_enabled;
                if let Some(mask) = &map.mask {
                    let transition = node.online_frame.and_then(|end| {
                        if assets.frame_count(mask) <= usize::from(end) {
                            return None;
                        }
                        context.motion.radar(
                            node.id,
                            mask.frame,
                            end,
                            node.transition_ticks,
                            online,
                        )
                    });
                    if online && transition.is_none() {
                        continue;
                    }
                    out.extend(assets.draw_budgeted(
                        mask,
                        transition,
                        placed.rect,
                        placed.clip,
                        scale,
                        budget,
                    ));
                }
            }
            Widget::Overlay(overlay) if budget.take(1) == 1 => {
                out.push(SidebarDraw::Rect {
                    rect: area,
                    color: [0.05, 0.07, 0.07, 0.98],
                });
                if !overlay.title.is_empty() {
                    super::dialog::panel(&mut out, area, theme, assets, scale, budget);
                    let [l, t, r, b] = area;
                    super::dialog::caption(
                        &mut out,
                        [l, t + 0.055 * (b - t), r, t + 0.14 * (b - t)],
                        area,
                        &overlay.title,
                        text_scale * 1.8,
                        super::dialog::highlight(theme),
                        budget,
                    );
                }
            }
            Widget::Slider(slider) => {
                let value = match slider.target {
                    SliderTarget::Fx => context.settings.volumes[0],
                    SliderTarget::Eva => context.settings.volumes[1],
                    SliderTarget::Score => context.settings.volumes[2],
                };
                let ratio = f32::from(value.saturating_sub(slider.min))
                    / f32::from(slider.max - slider.min);
                if budget.take(1) == 1 {
                    out.push(SidebarDraw::Rect {
                        rect: area,
                        color: [0.12, 0.14, 0.13, 1.0],
                    });
                }
                let fill = [
                    placed.rect[0],
                    placed.rect[1],
                    placed.rect[0] + (placed.rect[2] - placed.rect[0]) * ratio.clamp(0.0, 1.0),
                    placed.rect[3],
                ];
                if let Some(fill) = visible_rect(fill, placed.clip)
                    && budget.take(1) == 1
                {
                    out.push(SidebarDraw::Rect {
                        rect: fill,
                        color: super::dialog::accent(theme),
                    });
                }
                if !slider.label.is_empty() {
                    text(
                        &mut out,
                        placed.rect,
                        placed.clip,
                        format!("{}  {}%", slider.label, value),
                        TextAlign::Center,
                        text_scale,
                        budget,
                    );
                }
            }
            Widget::SidebarReadout(readout)
                if !readout.hints_only && !context.extras.contains_key(&node.id) =>
            {
                if let Some(money) = &readout.money {
                    let value = counter(context.host, money.id)
                        .map_or_else(|| "?".to_owned(), |v| v.to_string());
                    text(
                        &mut out,
                        placed.rect,
                        placed.clip,
                        format!("$ {value}"),
                        TextAlign::Left,
                        text_scale,
                        budget,
                    );
                }
                if let (Some(supply), Some(demand)) = (&readout.supply, &readout.demand) {
                    let supply = counter(context.host, supply.id);
                    let demand = counter(context.host, demand.id);
                    let line = match (supply, demand) {
                        (Some(s), Some(d)) if s < d => format!("{s}/{d} LOW POWER"),
                        (Some(s), Some(d)) => format!("{s}/{d}"),
                        _ => "?/?".to_owned(),
                    };
                    let mut rect = placed.rect;
                    rect[1] += 12.0 * scale;
                    text(
                        &mut out,
                        rect,
                        placed.clip,
                        line,
                        TextAlign::Left,
                        text_scale,
                        budget,
                    );
                }
            }
            Widget::Container
            | Widget::SlotGrid(_)
            | Widget::PanelTabs(_)
            | Widget::Overlay(_)
            | Widget::SidebarReadout(_) => {}
        }
        if let Some(extra) = context.extras.get(&node.id) {
            add_clipped(
                &mut out,
                extra.clone(),
                placed.clip,
                budget,
                matches!(node.widget, Widget::SlotGrid(_)),
            );
        }
        if let Some(summary) = context.counts.get(&node.id)
            && let Widget::Button(button) = &node.widget
            && let Some(count) = button.badge(*summary)
        {
            let mut rect = placed.rect;
            rect[1] = (rect[3] - 12.0 * scale).max(rect[1]);
            if let Some(clip) = visible_rect(placed.rect, placed.clip) {
                text(
                    &mut out,
                    rect,
                    clip,
                    count.to_string(),
                    TextAlign::Right,
                    text_scale,
                    budget,
                );
            }
        }
        if let Some(&(remaining, total)) = context.timers.get(&node.id)
            && total > 0
        {
            let width = (placed.rect[2] - placed.rect[0])
                * (remaining as f32 / total as f32).clamp(0.0, 1.0);
            let bar = [
                placed.rect[0],
                placed.rect[3] - 3.0,
                placed.rect[0] + width,
                placed.rect[3],
            ];
            if let Some(rect) = visible_rect(bar, placed.clip)
                && budget.take(1) == 1
            {
                out.push(SidebarDraw::Rect {
                    rect,
                    color: [0.85, 0.75, 0.25, 1.0],
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod label_tests {
    use super::*;
    use crate::{sprite::SpriteFrame, ui_canvas::LabelMode};
    use std::sync::Arc;

    #[test]
    fn fallback_label_is_visible_only_without_a_real_texture() {
        let texture = SidebarDraw::Texture {
            rect: [0.0, 0.0, 1.0, 1.0],
            clip: [0.0, 0.0, 1.0, 1.0],
            image: Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0])),
        };
        let fallback = SidebarDraw::Rect {
            rect: [0.0, 0.0, 1.0, 1.0],
            color: [0.0; 4],
        };
        assert!(!show_button_label(
            LabelMode::Fallback,
            std::slice::from_ref(&texture)
        ));
        assert!(show_button_label(LabelMode::Always, &[texture]));
        assert!(show_button_label(LabelMode::Fallback, &[fallback]));
        assert!(show_button_label(LabelMode::Fallback, &[]));
    }

    #[test]
    fn minimap_empty_content_skips_online_work_but_keeps_offline_frame() {
        let clip = [0.0, 0.0, 100.0, 100.0];
        let empty = [20.0, 20.0, 20.0, 30.0];
        let clipped_out = [100.0, 10.0, 120.0, 20.0];
        assert_eq!(minimap_draw_clip(true, empty, clip), None);
        assert_eq!(minimap_draw_clip(true, clipped_out, clip), None);
        assert_eq!(minimap_draw_clip(false, empty, clip), Some(clip));
        assert_eq!(
            minimap_draw_clip(true, [90.0, 10.0, 110.0, 20.0], clip),
            Some([90.0, 10.0, 100.0, 20.0])
        );
    }

    #[test]
    fn fallback_button_distinguishes_active_and_prioritizes_disabled() {
        assert_ne!(
            fallback_button_color(false, false),
            fallback_button_color(false, true)
        );
        assert_eq!(
            fallback_button_color(true, false),
            fallback_button_color(true, true)
        );
    }

    #[test]
    fn power_bar_ratio_handles_idle_and_zero_demand() {
        assert_eq!(supply_demand_ratio(0, 0), 0.0);
        assert_eq!(supply_demand_ratio(10, 0), 1.0);
        assert_eq!(supply_demand_ratio(0, 10), 0.0);
        assert_eq!(supply_demand_ratio(5, 10), 0.5);
        assert_eq!(supply_demand_ratio(-1, 0), 0.0);
        assert_eq!(supply_demand_ratio(10, -1), 1.0);
        assert_eq!(supply_demand_ratio(20, 10), 1.0);
    }
}
