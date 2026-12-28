// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    sidebar::SidebarDraw,
    ui_canvas::{
        SlotGrid,
        assets::CanvasAssets,
        budget::HudBudget,
        layout::{PlacedNode, Rect, intersect},
    },
    window::sidebar::rail::TOGGLE,
};

/// Optional art is decorative; missing chrome must never hide a command.
pub(super) fn chrome(
    grid: &SlotGrid,
    placed: &PlacedNode,
    assets: &mut CanvasAssets,
    budget: &mut HudBudget,
    side: u32,
    scale: f32,
) -> Vec<SidebarDraw> {
    let Some(rail) = grid.rail.as_deref() else {
        return Vec::new();
    };
    let Some((toggle, slots)) = placed
        .slots
        .split_last()
        .filter(|(last, _)| last.index == TOGGLE)
    else {
        return Vec::new();
    };
    let mut draws = Vec::new();
    let skin = rail.skin(side);
    let dx = grid.pitch[0] as f32 * scale;
    let dy = grid.pitch[1] as f32 * scale;
    let clip = intersect(placed.rect, placed.clip);
    if let Some(skin) = skin {
        let top = assets.image_size(&skin.top).map_or(2., |[_, n]| n as f32) * scale;
        let bottom = assets
            .image_size(&skin.bottom)
            .map_or(2., |[_, n]| n as f32)
            * scale;
        for (index, slot) in slots.iter().enumerate() {
            let x = slot.rect[0] - grid.origin[0] as f32 * scale;
            let y = slot.rect[1];
            let mut paint = |spec: &crate::ui_canvas::ImageSpec, rect: Rect| {
                draws.extend(assets.draw_budgeted(spec, None, rect, clip, scale, budget));
            };
            if index == 0 || slots[index - 1].rect[0] != slot.rect[0] {
                paint(&skin.top, [x, y - top, x + dx, y]);
            }
            paint(&skin.center, [x, y, x + dx, y + dy]);
            if index + 1 == slots.len() || slots[index + 1].rect[0] != slot.rect[0] {
                paint(&skin.bottom, [x, y + dy, x + dx, y + dy + bottom]);
            }
        }
    }
    let art = skin.map(|skin| {
        if slots.is_empty() {
            &skin.off
        } else {
            &skin.on
        }
    });
    if let Some(spec) = art.filter(|s| assets.frame_count(s) > 0) {
        draws.extend(assets.draw_budgeted(spec, None, toggle.rect, clip, scale, budget));
    } else if budget.take(2) == 2 {
        let [x, y, r, b] = toggle.rect;
        draws.push(SidebarDraw::Rect {
            rect: toggle.clip,
            color: [0.08, 0.13, 0.17, 0.9],
        });
        draws.push(SidebarDraw::ClippedText {
            role: crate::ui_canvas::FontRole::Body,
            origin: [
                ((x + r) * 0.5 - 3. * scale).round(),
                ((y + b) * 0.5 - 4. * scale).round(),
            ],
            text: if slots.is_empty() {
                ">".into()
            } else {
                "<".into()
            },
            color: grid.accent_color.map(|v| f32::from(v) / 255.),
            scale,
            clip: toggle.clip,
        });
    }
    draws
}

impl super::CanvasState {
    /// Hotkeys refer to positions in the last successfully displayed frame.
    /// No guessing from the current tech tree while a new image is pending.
    pub(in crate::window) fn rail_position(
        &self,
        index: Option<u8>,
    ) -> Option<(crate::ui_canvas::NodeId, u16, [f32; 2])> {
        let layout = self.presented_layout()?;
        let slot = index.map_or(TOGGLE, u16::from);
        layout.nodes.iter().rev().find_map(|node|{
            if !matches!(&self.config.node(node.id)?.widget,crate::ui_canvas::Widget::SlotGrid(g) if g.rail.is_some()){return None}
            let [x,y,r,b]=node.slots.iter().find(|p|p.index==slot)?.clip;
            let point=[(x+r)*0.5,(y+b)*0.5];
            (self.presented_hit(point)==Some(node.id)).then_some((node.id,slot,point))
        })
    }
}
