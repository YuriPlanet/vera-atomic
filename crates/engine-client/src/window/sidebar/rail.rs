// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{LOCAL_HOUSE, SessionHost, WindowSidebar, canvas::GridObservation};
use crate::{
    sidebar::{Sidebar, SidebarLayout},
    ui_canvas::{
        ButtonRail, SlotGrid,
        layout::{CanvasLayout, PlacedNode, PlacedSlot, intersect},
    },
};
use engine_render_proto::ui::{Button, ButtonValue};
use engine_schema::UiButtonId;
use engine_sim::EntityId;
use std::sync::Arc;

pub(crate) const TOGGLE: u16 = u16::MAX;
#[derive(Default)]
pub(super) struct RailControls {
    pub hidden: bool,
    pub keys: [Option<crate::window::controls::Binding>; 10],
}
pub(super) struct Projection<'a> {
    config: &'a ButtonRail,
    pub slots: Vec<PlacedSlot>,
    pub buttons: Vec<Button>,
    toggle: Option<PlacedSlot>,
}

impl<'a> Projection<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        config: &'a ButtonRail,
        grid: &SlotGrid,
        placed: &PlacedNode,
        scale: f32,
        obs: &GridObservation,
        host: &SessionHost,
        controls: &RailControls,
        budget: usize,
    ) -> Self {
        let side = host.houses()[LOCAL_HOUSE.0 as usize].side;
        let mut buttons: Vec<_> = obs
            .packet
            .buttons
            .iter()
            .filter(|b| {
                matches!(b.value, ButtonValue::Known { visible: true, .. })
                    && config.entries.get(&UiButtonId(b.id)).is_some_and(|rule| {
                        rule.significance >= config.min_significance
                            && (rule.required.is_empty() || rule.required.contains(&side))
                    })
            })
            .copied()
            .collect();
        buttons.sort_by_key(|b| {
            let rule = &config.entries[&UiButtonId(b.id)];
            (
                !rule.priority.contains(&side),
                std::cmp::Reverse(rule.significance),
            )
        });
        let count = buttons.len().min(budget.saturating_sub(1));
        let (slots, toggle) = arrange(grid, config, placed, scale, count, controls.hidden);
        buttons.truncate(slots.len());
        Self {
            config,
            slots,
            buttons,
            toggle,
        }
    }
    pub(super) fn finish(
        mut self,
        layout: &mut SidebarLayout,
        obs: &GridObservation,
        sidebar: &Sidebar,
        host: &SessionHost,
        controls: &RailControls,
    ) -> Vec<PlacedSlot> {
        self.slots.truncate(layout.grid_visuals.len());
        for index in 0..layout.grid_visuals.len() {
            let visual = &mut layout.grid_visuals[index];
            let clock = self.config.entries.get(&visual.button).and_then(|entry| {
                Some((
                    sidebar.canvas_button_ability(obs.panel, visual.button)?,
                    entry.timer?,
                ))
            });
            let timer = clock.and_then(|(ability, ordinal)| {
                let &(handle, _) = obs.candidates.iter().find(|(_, id)| *id == ability.0)?;
                host.sim().observe_ability_timer(
                    LOCAL_HOUSE,
                    EntityId::from_wire(handle.0)?,
                    ability,
                    ordinal,
                )
            });
            let caption = if let Some((remaining, total, paused)) = timer {
                visual.progress = Some(1. - remaining.min(total) as f32 / total.max(1) as f32);
                let seconds = remaining.div_ceil(15);
                format!(
                    "{}{}:{:02}",
                    if paused { "|| " } else { "" },
                    seconds / 60,
                    seconds % 60
                )
            } else if visual.enabled {
                controls
                    .keys
                    .get(index)
                    .copied()
                    .flatten()
                    .map(crate::window::controls::shortcut)
                    .unwrap_or_else(|| sidebar.text("UI:READY", "READY").to_owned())
            } else {
                sidebar
                    .text("UI:BUTTONUNAVAILABLE", "UNAVAILABLE")
                    .to_owned()
            };
            visual.caption_role = if timer.is_some() {
                crate::ui_canvas::FontRole::Countdown
            } else if visual.enabled && controls.keys.get(index).is_some_and(Option::is_some) {
                crate::ui_canvas::FontRole::Shortcut
            } else {
                crate::ui_canvas::FontRole::Body
            };
            visual.caption = Some(caption.clone());
            layout.grid_hint(index, caption);
            if let Some((ability, ordinal)) = clock
                && let Some((_, _, total)) = host.rules().abilities[ability.0 as usize]
                    .observable_reset(&host.rules().cast_steps, ordinal)
            {
                let seconds = total.div_ceil(15);
                let key = sidebar.text("UI:Recharge", "Recharge");
                layout.grid_hint(index, format!("{key} {}:{:02}", seconds / 60, seconds % 60));
            }
        }
        self.slots.extend(self.toggle);
        self.slots
    }
}

fn arrange(
    grid: &SlotGrid,
    config: &ButtonRail,
    node: &PlacedNode,
    scale: f32,
    count: usize,
    hidden: bool,
) -> (Vec<PlacedSlot>, Option<PlacedSlot>) {
    let [x, y, r, b] = intersect(node.rect, node.clip);
    let [w, h] = grid.cell_size.map(|n| n as f32 * scale);
    let [dx, dy] = grid.pitch.map(|n| n as f32 * scale);
    let [tw, th] = config.toggle.map(|n| n as f32 * scale);
    let offset = grid.origin[0] as f32 * scale;
    let limit = usize::from(config.rows).min(((b - y - th) / dy).floor() as usize);
    if count == 0 || limit == 0 || r - x < w + offset {
        return (vec![], None);
    }
    let mut slots = Vec::with_capacity(count);
    let mut column = 0;
    let height = dy * count.min(limit) as f32;
    let start = (y + (b - y - height - th) * 0.5).round();
    let toggle = [x, start, x + tw, start + th];
    while !hidden && slots.len() < count {
        let left = (x + offset + dx * column as f32).round();
        if left + w > r {
            break;
        }
        let rows = limit
            .saturating_sub(if config.pyramid { column } else { 0 })
            .max(1)
            .min(count - slots.len());
        let top = start + th + (height - dy * rows as f32) * 0.5;
        for row in 0..rows {
            let y = (top + dy * row as f32).round();
            let rect = [left, y, left + w, y + h];
            slots.push(PlacedSlot {
                index: slots.len() as u16,
                rect,
                clip: intersect(node.clip, rect),
            });
        }
        column += 1;
    }
    (
        slots,
        Some(PlacedSlot {
            index: TOGGLE,
            rect: toggle,
            clip: intersect(node.clip, toggle),
        }),
    )
}

impl WindowSidebar {
    pub(crate) fn model(&self) -> &Sidebar {
        &self.sidebar
    }
    pub fn set_rail_keys(&mut self, keys: &crate::window::controls::Hotkeys) {
        use crate::window::controls::Action;
        self.rail.keys = std::array::from_fn(|i| keys.binding(Action::Rail(Some(i as u8))));
    }
    pub fn toggle_rail(&mut self) {
        self.rail.hidden = !self.rail.hidden;
        self.invalidate_canvas_presented();
    }
    pub fn sync_rail_slots(&self, layout: &mut Arc<CanvasLayout>) {
        for (id, state) in &self.canvas_grids {
            let Some(slots) = &state.rail_slots else {
                continue;
            };
            if layout.node(*id).is_some_and(|node| node.slots != *slots)
                && let Some(node) = Arc::make_mut(layout)
                    .nodes
                    .iter_mut()
                    .find(|node| node.id == *id)
            {
                node.slots.clone_from(slots);
            }
        }
    }
}
