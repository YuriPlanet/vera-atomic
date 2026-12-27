// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl WindowSidebar {
    pub fn canvas_grid_tooltip(
        &self,
        id: NodeId,
        point: [f32; 2],
        frame: u64,
        selection: &BTreeSet<Handle>,
        theme: Option<(&crate::visuals::TacticalStyle, [u32; 2])>,
    ) -> Vec<SidebarDraw> {
        if !self.canvas_current(frame, selection) {
            return Vec::new();
        }
        let Some(layout) = self
            .canvas_grids
            .get(&id)
            .and_then(|state| state.layout.as_ref())
        else {
            return Vec::new();
        };
        let Some((style, [w, h])) = theme else {
            return layout.tooltip(point);
        };
        let mut draws = Vec::new();
        if let Some(lines) = layout.tip_lines(point) {
            crate::window::controls::tactical::append_tip_lines(
                style,
                &mut draws,
                point,
                lines.iter().map(String::as_str),
                [0., 0., w as f32, h as f32],
            );
        }
        draws
    }
}
