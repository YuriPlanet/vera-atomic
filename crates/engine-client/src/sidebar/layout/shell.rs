// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sidebar::hud_layout::{HudLayout, SidebarRegions, SidebarSpec};

impl Sidebar {
    pub(super) fn regions(
        &self,
        viewport: [u32; 2],
        content_height: u32,
        status_height: u32,
    ) -> SidebarRegions {
        HudLayout::new(viewport, self.config.width, false, true).sidebar_regions(SidebarSpec {
            top_inset: self.top_inset.round() as u32,
            tab_height: self.config.tab_height,
            tabs: self.config.panels.len(),
            content_height,
            status_height,
            columns: self.config.columns,
            row_height: self.config.row_height,
            gap: self.config.gap,
        })
    }
    pub(super) fn bounds(&self, viewport: [u32; 2]) -> [f32; 4] {
        HudLayout::new(viewport, self.config.width, false, true).sidebar
    }
    pub(super) fn shell(
        &self,
        frame: u64,
        observer: u32,
        tabs: bool,
        regions: &SidebarRegions,
    ) -> SidebarLayout {
        let bounds = regions.bounds;
        let mut out = SidebarLayout {
            frame,
            observer,
            draws: Vec::new(),
            bounds,
            panel: self.active,
            revision: self.revision,
            hits: Vec::new(),
            details: Vec::new(),
            production_hits: Vec::new(),
            cast_hits: Vec::new(),
            tooltip_viewport: None,
            grid_visuals: Vec::new(),
            scroll_max: 0,
        };
        let foreground = [0.92, 0.92, 0.88, 1.0];
        rect(&mut out.draws, bounds, bounds, [0.06, 0.08, 0.09, 0.96]);
        if !tabs {
            return out;
        }
        for (i, panel) in self.config.panels.iter().enumerate() {
            if let Some(hit) = rect(
                &mut out.draws,
                bounds,
                regions.tabs[i],
                if i == self.active {
                    [0.25, 0.34, 0.3, 1.0]
                } else {
                    [0.14, 0.18, 0.18, 1.0]
                },
            ) {
                out.hits.push((hit, Hit::Panel(i)));
                text(
                    &mut out.draws,
                    hit,
                    [hit[0] + 3.0, hit[1] + 4.0],
                    &panel.label,
                    foreground,
                );
            }
        }
        out
    }
}
