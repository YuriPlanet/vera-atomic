// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Assemble frame-specific HUD observations through the production path.
use super::{CanvasState, DrawContext, canvas_draws};
use crate::window::{minimap::Minimap, sidebar::WindowSidebar};
use crate::{
    Camera,
    session::SessionHost,
    sidebar::SidebarDraw,
    ui_canvas::{Widget, budget::HudBudget, layout::contains},
};
use engine_render_proto::{Handle, RenderFramePacket};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

pub(crate) struct FrameContext<'a> {
    pub host: &'a SessionHost,
    pub frame: &'a RenderFramePacket,
    pub selection: &'a BTreeSet<Handle>,
    pub camera: &'a Camera,
    pub sidebar: Option<&'a mut WindowSidebar>,
    pub minimap: Option<&'a mut Minimap>,
    pub visuals: Option<&'a crate::window::visuals::SceneVisuals>,
    pub cursor: [f32; 2],
    pub settings: crate::window::settings::PanelValues,
    pub side: u32,
    pub target: Option<crate::window::TargetPrompt>,
    pub tactical: Option<crate::sidebar::TacticalAbility>,
}

pub(crate) fn draw_for_frame(
    state: &mut CanvasState,
    mut ctx: FrameContext<'_>,
) -> Result<Vec<SidebarDraw>, Box<dyn Error>> {
    let viewport = ctx.camera.size.map(|value| value.max(1.0) as u32);
    state
        .resolve_for_side(
            ctx.host,
            ctx.selection,
            viewport,
            ctx.side,
            ctx.sidebar.as_deref(),
        )
        .ok_or("canvas layout unavailable")?;
    state.motion.begin(ctx.frame.frame, ctx.side);
    let layout = state.layout.as_ref().ok_or("canvas layout unavailable")?;
    let font_scale = state.config.display.font_scale(layout.scale);
    let mut extras = BTreeMap::new();
    let mut budget = HudBudget::default();
    budget.take(layout.slot_work);
    let mut active = BTreeSet::new();
    let mut hovered_item = None;
    let mut tooltip = Vec::new();
    if let Some(sidebar) = ctx.sidebar.as_deref_mut() {
        sidebar.refresh_canvas(ctx.host, ctx.frame, ctx.selection, viewport)?;
        sidebar
            .refresh_canvas_grids(
                ctx.host,
                ctx.frame,
                ctx.selection,
                &state.config,
                layout,
                &mut budget,
            )
            .map_err(|error| format!("canvas grid observation failed: {error:?}"))?;
        if let Some(layout) = state.layout.as_mut() {
            sidebar.sync_rail_slots(layout);
        }
    }
    let layout = state.layout.as_ref().ok_or("canvas layout unavailable")?;
    let hover = state.hit(ctx.cursor);
    if let Some(sidebar) = ctx.sidebar.as_deref_mut() {
        let panels = sidebar.panel_info();
        for placed in &layout.nodes {
            let Some(node) = state.config.node(placed.id) else {
                continue;
            };
            let Widget::Button(button) = &node.widget else {
                continue;
            };
            if let crate::ui_canvas::Action::CommandAction(name) = &button.action
                && let Some(role) =
                    crate::window::controls::action_named(name).and_then(|a| a.tool())
                && ctx.tactical == Some(role)
            {
                active.insert(node.id);
            }
            if let Some(image) = &button.progress_image
                && let Some(value) = panels
                    .iter()
                    .filter(|p| panel_action_active(&button.action, p))
                    .filter_map(|p| sidebar.panel_progress(p.id))
                    .max_by(f32::total_cmp)
            {
                budget.enter(node.id);
                let count = state
                    .assets
                    .frame_count(image)
                    .saturating_sub(image.frame as usize);
                let ratio = value.clamp(0., 1.);
                let draws = if count > 0 {
                    let index = image.frame + ((count - 1) as f32 * ratio).round() as u32;
                    state.assets.draw_budgeted(
                        image,
                        Some(index),
                        placed.rect,
                        placed.clip,
                        layout.scale,
                        &mut budget,
                    )
                } else if let Some(color) = image.fallback_color
                    && budget.take(1) == 1
                {
                    let [x, _, right, bottom] = placed.rect;
                    let start = x + 2. * layout.scale;
                    let top = bottom - 4. * layout.scale;
                    let end = start + ((right - start - 2. * layout.scale) * ratio).max(1.);
                    vec![SidebarDraw::Rect {
                        rect: [start, top, end.min(right), bottom - 2. * layout.scale],
                        color: color.map(|c| f32::from(c) / 255.),
                    }]
                } else {
                    Vec::new()
                };
                extras.insert(node.id, draws);
            }
            if super::motion::pulse(ctx.frame.frame, node.pulse_ticks)
                && panels.iter().any(|panel| {
                    panel.id != sidebar.active_panel()
                        && panel_action_active(&button.action, panel)
                        && sidebar.panel_ready(panel.id)
                })
            {
                active.insert(node.id);
            }
            if let crate::ui_canvas::Action::ScrollSlotGrid { grid, delta } = button.action {
                if sidebar.canvas_grid_can_scroll(grid, delta) {
                    state.disabled.remove(&node.id);
                } else {
                    state.disabled.insert(node.id);
                }
            }
            if let Some(panel) = panels
                .iter()
                .find(|panel| panel.require_items && panel_action_active(&button.action, panel))
            {
                if sidebar.panel_selectable(panel, ctx.host.sim().frame(), ctx.selection) {
                    state.disabled.remove(&node.id);
                } else {
                    state.disabled.insert(node.id);
                }
            }
        }
        for placed in &layout.nodes {
            let Some(node) = state.config.node(placed.id) else {
                continue;
            };
            budget.enter(node.id);
            match &node.widget {
                Widget::SlotGrid(grid) => {
                    let mut draws = super::rail::chrome(
                        grid,
                        placed,
                        &mut state.assets,
                        &mut budget,
                        ctx.side,
                        layout.scale,
                    );
                    let clock = grid
                        .rail
                        .as_ref()
                        .and_then(|rail| rail.skin(ctx.side))
                        .map(|skin| &skin.clock)
                        .or(grid.clock_overlay.as_ref());
                    if let Some(chrome) = &grid.row_chrome
                        && let Some(geometry) = placed.grid
                    {
                        for row in geometry.first_row..geometry.first_row + geometry.full_rows {
                            let rect = row_rect(placed.rect, row, grid.pitch[1], layout.scale);
                            draws.extend(state.assets.draw_budgeted(
                                chrome,
                                None,
                                rect,
                                placed.clip,
                                layout.scale,
                                &mut budget,
                            ));
                        }
                    }
                    if let Some(grid_draws) = sidebar.canvas_grid_draws(node.id) {
                        draws.extend_from_slice(grid_draws);
                    }
                    if let Some(visuals) =
                        sidebar.canvas_grid_visuals(node.id, ctx.frame.frame, ctx.selection)
                    {
                        for visual in visuals {
                            if !visual.enabled && !visual.ready {
                                if let Some(mask) = &grid.disabled_overlay {
                                    draws.extend(state.assets.draw_budgeted(
                                        mask,
                                        None,
                                        visual.rect,
                                        visual.clip,
                                        layout.scale,
                                        &mut budget,
                                    ));
                                } else if budget.take(1) > 0 {
                                    draws.push(SidebarDraw::Rect {
                                        rect: crate::ui_canvas::layout::intersect(
                                            visual.rect,
                                            visual.clip,
                                        ),
                                        color: [0., 0., 0., 0.55],
                                    });
                                }
                            }
                            if let (Some(spec), Some(progress)) = (clock, visual.progress)
                                && let Some(frame) = super::cameo::clock_frame(
                                    progress,
                                    state.assets.frame_count(spec),
                                    spec.frame,
                                )
                            {
                                draws.extend(state.assets.draw_budgeted(
                                    spec,
                                    Some(frame),
                                    visual.rect,
                                    visual.clip,
                                    layout.scale,
                                    &mut budget,
                                ));
                            }

                            let mut hold_image = false;
                            if !visual.ready
                                && (visual.held || visual.waiting_for_funds)
                                && let Some(spec) = &grid.hold_badge
                            {
                                let badge = state.assets.draw_budgeted(
                                    spec,
                                    None,
                                    visual.rect,
                                    visual.clip,
                                    layout.scale,
                                    &mut budget,
                                );
                                hold_image = !badge.is_empty();
                                draws.extend(badge);
                            }
                            let accent = grid.accent_color.map(|v| f32::from(v) / 255.);
                            super::cameo::labels(
                                &mut draws,
                                visual,
                                accent,
                                font_scale,
                                hold_image,
                                &mut budget,
                            );
                            if hover == Some(node.id)
                                && contains(visual.rect, ctx.cursor)
                                && contains(visual.clip, ctx.cursor)
                                && budget.take(4) == 4
                            {
                                hovered_item = Some(visual.button);
                                let [x, y, r, b] = visual.rect;
                                for edge in [
                                    [x, y, r, y + 1.],
                                    [x, b - 1., r, b],
                                    [x, y + 1., x + 1., b - 1.],
                                    [r - 1., y + 1., r, b - 1.],
                                ] {
                                    let rect =
                                        crate::ui_canvas::layout::intersect(edge, visual.clip);
                                    if rect[2] > rect[0] && rect[3] > rect[1] {
                                        draws.push(SidebarDraw::Rect {
                                            rect,
                                            color: accent,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if budget.remaining() > 0
                        && hover == Some(node.id)
                        && contains(placed.rect, ctx.cursor)
                        && contains(placed.clip, ctx.cursor)
                    {
                        tooltip = sidebar.canvas_grid_tooltip(
                            node.id,
                            ctx.cursor,
                            ctx.frame.frame,
                            ctx.selection,
                            ctx.visuals
                                .and_then(|v| v.config()?.tactical.as_ref())
                                .map(|style| (style, viewport)),
                        );
                    }
                    extras.insert(node.id, draws);
                }
                Widget::PanelTabs(tabs) => {
                    let mut draws = Vec::new();
                    let tab_count = budget.take(panels.len());
                    for (panel, rect) in tab_rects(
                        placed.rect,
                        tabs.orientation,
                        tabs.gap as f32 * layout.scale,
                        &panels[..tab_count],
                    ) {
                        if budget.take(1) == 0 {
                            break;
                        }
                        let selected = panel.id == sidebar.active_panel();
                        let selectable =
                            sidebar.panel_selectable(panel, ctx.host.sim().frame(), ctx.selection);
                        draws.push(SidebarDraw::Rect {
                            rect,
                            color: if !selectable {
                                [0.10, 0.10, 0.10, 1.0]
                            } else if selected {
                                [0.30, 0.42, 0.32, 1.0]
                            } else {
                                [0.12, 0.17, 0.14, 1.0]
                            },
                        });
                        let text = budget.text(&panel.label);
                        draws.push(SidebarDraw::ClippedText {
                            role: crate::ui_canvas::FontRole::Body,
                            origin: [rect[0] + 2.0, rect[1] + 2.0],
                            text,
                            color: if selectable {
                                [1.0, 1.0, 0.9, 1.0]
                            } else {
                                [0.55, 0.55, 0.55, 1.0]
                            },
                            scale: font_scale,
                            clip: rect,
                        });
                    }
                    extras.insert(node.id, draws);
                }
                Widget::SidebarReadout(readout) => {
                    let draws = sidebar.canvas_readout_draws(
                        ctx.frame,
                        placed.rect,
                        placed.clip,
                        font_scale,
                        readout.hints_only,
                        &mut budget,
                        ctx.target,
                    );
                    extras.insert(node.id, draws);
                }
                Widget::Button(button)
                    if panels
                        .iter()
                        .find(|panel| panel.id == sidebar.active_panel())
                        .is_some_and(|panel| panel_action_active(&button.action, panel)) =>
                {
                    active.insert(node.id);
                }
                _ => {}
            }
        }
    }
    let pressed = state.capture.as_ref().map(|capture| capture.node);
    let mut draws = canvas_draws(
        DrawContext {
            motion: &mut state.motion,
            config: &state.config,
            layout,
            host: ctx.host,
            frame: ctx.frame,
            camera: ctx.camera,
            minimap: ctx.minimap,
            visuals: ctx.visuals,
            disabled: &state.disabled,
            counts: &state.counts,
            timers: &state.timers,
            active: &active,
            hover,
            pressed,
            settings: ctx.settings,
            extras: &extras,
        },
        &mut state.assets,
        &mut budget,
    );
    if let Some(id) = hover {
        budget.enter(id);
    }
    let style = ctx.visuals.and_then(|v| v.config()?.tactical.as_ref());
    let delay = if tooltip.is_empty() {
        style.map_or(1000, |s| s.delay_ms)
    } else {
        0
    };
    let tooltip_target = hover
        .filter(|_| pressed.is_none())
        .map(|id| (id, hovered_item));
    if !state.config.display.tooltips
        || !state.motion.hover.visible(
            tooltip_target,
            ctx.cursor,
            std::time::Instant::now(),
            delay,
            style.map_or(10000, |s| s.duration_ms),
        )
    {
        tooltip.clear();
    } else if tooltip.is_empty()
        && let Some(style) = style
        && let Some(node) = hover.and_then(|id| state.config.node(id))
    {
        let text = match &node.widget {
            Widget::Button(b) if state.counts.contains_key(&node.id) => {
                let summary = state.counts[&node.id];
                let mut title = format!("{}  Ready {}", b.label, summary.ready);
                if let Some(n) = summary.estimated {
                    title.push_str(&format!("  Up to {n}"));
                }
                Some(title)
            }
            Widget::Button(b) if !b.label.is_empty() => Some(b.label.clone()),
            Widget::CounterBar(bar) => match &bar.value {
                crate::ui_canvas::BarValue::SupplyDemand { .. } => {
                    super::draw::power_levels(ctx.host, &bar.value)
                        .map(|(s, d)| format!("{d} / {s}"))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(text) = text {
            crate::window::controls::tactical::append_tip(
                style,
                &mut tooltip,
                ctx.cursor,
                &text,
                [0., 0., ctx.camera.size[0], ctx.camera.size[1]],
            );
        }
    }
    for draw in tooltip {
        match draw {
            SidebarDraw::Text {
                origin,
                text,
                color,
                scale,
            } => {
                let text = budget.text(&text);
                if !text.is_empty() {
                    draws.push(SidebarDraw::Text {
                        origin,
                        text,
                        color,
                        scale,
                    });
                }
            }
            SidebarDraw::ClippedText {
                role,
                origin,
                text,
                color,
                scale,
                clip,
            } => {
                let text = budget.text(&text);
                if !text.is_empty() {
                    draws.push(SidebarDraw::ClippedText {
                        role,
                        origin,
                        text,
                        color,
                        scale,
                        clip,
                    });
                }
            }
            other => {
                if budget.take(1) == 1 {
                    draws.push(other);
                }
            }
        }
    }
    let exceeded = layout.layout_budget_exceeded.or(budget.exceeded());
    if exceeded != state.budget_exceeded
        && let Some(id) = exceeded
        && let Some(node) = state.config.node(id)
    {
        if let Some(location) = state.config.location(id) {
            eprintln!(
                "{}:{} [{}] HUD primitive budget exceeded at {}",
                state.config.source, location.line, location.section, node.name
            );
        } else {
            eprintln!("HUD primitive budget exceeded at {}", node.name);
        }
    }
    state.budget_exceeded = exceeded;
    Ok(draws)
}

pub(super) fn panel_action_active(
    action: &crate::ui_canvas::Action,
    panel: &crate::sidebar::PanelInfo,
) -> bool {
    use crate::sidebar::TacticalTab;
    use crate::window::controls::Action;
    match action {
        crate::ui_canvas::Action::SwitchPanel(name) => panel.name == *name,
        crate::ui_canvas::Action::CommandAction(name) => {
            let tab = match crate::window::controls::action_named(name) {
                Some(Action::Structure) => Some(TacticalTab::Structure),
                Some(Action::Defense) => Some(TacticalTab::Defense),
                Some(Action::Infantry) => Some(TacticalTab::Infantry),
                Some(Action::Unit) => Some(TacticalTab::Unit),
                _ => None,
            };
            tab.is_some() && panel.tactical_tab == tab
        }
        _ => false,
    }
}

fn row_rect(grid: [f32; 4], row: u16, pitch: u32, scale: f32) -> [f32; 4] {
    let top = grid[1] + f32::from(row) * pitch as f32 * scale;
    [grid[0], top, grid[2], top + pitch as f32 * scale]
}

pub(super) fn tab_rects(
    rect: [f32; 4],
    orientation: crate::ui_canvas::Orientation,
    gap: f32,
    panels: &[crate::sidebar::PanelInfo],
) -> Vec<(&crate::sidebar::PanelInfo, [f32; 4])> {
    if panels.is_empty() {
        return Vec::new();
    }
    let horizontal = matches!(orientation, crate::ui_canvas::Orientation::Horizontal);
    let length = if horizontal {
        rect[2] - rect[0]
    } else {
        rect[3] - rect[1]
    };
    let step =
        (length - gap * panels.len().saturating_sub(1) as f32).max(0.0) / panels.len() as f32;
    panels
        .iter()
        .enumerate()
        .map(|(index, panel)| {
            let offset = index as f32 * (step + gap);
            let area = if horizontal {
                [rect[0] + offset, rect[1], rect[0] + offset + step, rect[3]]
            } else {
                [rect[0], rect[1] + offset, rect[2], rect[1] + offset + step]
            };
            (panel, area)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{panel_action_active, row_rect};
    use crate::sidebar::{PanelContext, PanelInfo, TacticalTab, UiPanelId};
    use crate::ui_canvas::Action;

    #[test]
    fn panel_switch_and_tactical_buttons_reflect_active_panel() {
        let orders = PanelInfo {
            id: UiPanelId(4),
            name: "Orders".into(),
            label: "Orders".into(),
            context: PanelContext::House,
            tactical_tab: None,
            require_items: false,
        };
        let build = PanelInfo {
            id: UiPanelId(0),
            name: "Construction".into(),
            label: "Build".into(),
            context: PanelContext::House,
            tactical_tab: Some(TacticalTab::Structure),
            require_items: false,
        };
        let order_action = Action::SwitchPanel("Orders".into());
        let build_action = Action::CommandAction("Structure".into());
        assert!(panel_action_active(&order_action, &orders));
        assert!(!panel_action_active(&order_action, &build));
        assert!(panel_action_active(&build_action, &build));
        assert!(!panel_action_active(&build_action, &orders));
    }
    #[test]
    fn row_chrome_uses_full_grid_canvas_and_pitch() {
        let grid = [600.0, 100.0, 768.0, 400.0];
        assert_eq!(row_rect(grid, 0, 50, 1.0), [600.0, 100.0, 768.0, 150.0]);
        assert_eq!(row_rect(grid, 1, 50, 1.0), [600.0, 150.0, 768.0, 200.0]);
        assert_eq!(
            row_rect([0.0, -24.0, 168.0, 176.0], 1, 50, 1.0),
            [0.0, 26.0, 168.0, 76.0]
        );
    }
}
