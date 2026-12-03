// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Physical-screen HUD geometry shared by drawing and input.

pub type Rect = [f32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct HudLayout {
    pub sidebar: Rect,
    pub radar_outer: Option<Rect>,
    pub radar_inner: Option<Rect>,
    pub tactical: Rect,
    pub command_rail: Option<Rect>,
    pub command_buttons: [Option<Rect>; 4],
    pub settings: Option<Rect>,
}

impl HudLayout {
    /// Physical pixels; right and bottom edges are excluded.
    pub fn new(screen: [u32; 2], sidebar_width: u32, radar: bool, command_strip: bool) -> Self {
        let [w, h] = screen;
        let left = w.saturating_sub(sidebar_width.min(w));
        let sidebar = [left as f32, 0.0, w as f32, h as f32];
        let radar_height = h.saturating_sub(220).min(156);
        let radar_outer = (radar && radar_height >= 64 && w.saturating_sub(left) > 8).then_some({
            [
                left as f32 + 4.0,
                4.0,
                w as f32 - 4.0,
                radar_height as f32 - 4.0,
            ]
        });
        let radar_inner = radar_outer.and_then(|area| Self::inset(area, 4.0));
        let rail = (command_strip && left >= 200 && h >= 48)
            .then(|| [0.0, (h - 48) as f32, left as f32, h as f32]);
        let tactical = [0.0, 0.0, left as f32, rail.map_or(h as f32, |area| area[1])];
        let command_buttons = std::array::from_fn(|index| {
            rail.and_then(|area| {
                let pitch = (left.saturating_sub(8) / 4).min(62);
                let x = 4 + pitch * index as u32;
                Self::clip(
                    [
                        (x + 2) as f32,
                        area[1] + 3.0,
                        (x + pitch).saturating_sub(2) as f32,
                        area[3] - 3.0,
                    ],
                    area,
                )
            })
        });
        let settings = (left > 0 && h > 0).then_some({
            [
                left.saturating_sub(76) as f32,
                0.0,
                left as f32,
                h.min(20) as f32,
            ]
        });
        Self {
            sidebar,
            radar_outer,
            radar_inner,
            tactical,
            command_rail: rail,
            command_buttons,
            settings,
        }
    }

    pub fn contains(rect: Rect, point: [f32; 2]) -> bool {
        rect[0] < rect[2]
            && rect[1] < rect[3]
            && point[0] >= rect[0]
            && point[0] < rect[2]
            && point[1] >= rect[1]
            && point[1] < rect[3]
    }
    pub fn clip(rect: Rect, bounds: Rect) -> Option<Rect> {
        let area = [
            rect[0].max(bounds[0]),
            rect[1].max(bounds[1]),
            rect[2].min(bounds[2]),
            rect[3].min(bounds[3]),
        ];
        (area[0] < area[2] && area[1] < area[3]).then_some(area)
    }
    pub fn inset(rect: Rect, amount: f32) -> Option<Rect> {
        Self::clip(
            [
                rect[0] + amount,
                rect[1] + amount,
                rect[2] - amount,
                rect[3] - amount,
            ],
            rect,
        )
    }
    pub fn sidebar_regions(&self, spec: SidebarSpec) -> SidebarRegions {
        SidebarRegions::new(self.sidebar, spec)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SidebarSpec {
    pub top_inset: u32,
    pub tab_height: u32,
    pub tabs: usize,
    pub content_height: u32,
    pub status_height: u32,
    pub columns: u32,
    pub row_height: u32,
    pub gap: u32,
}

#[derive(Clone, Debug)]
pub struct SidebarRegions {
    pub bounds: Rect,
    pub tabs: Vec<Rect>,
    pub resources: Rect,
    pub grid: Rect,
    pub status: Rect,
    pub columns: u32,
    pub row_height: u32,
    pub gap: u32,
}

impl SidebarRegions {
    fn new(bounds: Rect, spec: SidebarSpec) -> Self {
        let left = bounds[0] as u32;
        let right = bounds[2] as u32;
        let width = right.saturating_sub(left);
        let height = bounds[3] as u32;
        let top = spec.top_inset.min(height);
        let tab_bottom = top.saturating_add(spec.tab_height).min(height);
        let tabs = (0..spec.tabs)
            .map(|i| {
                let x0 = left + (u64::from(width) * i as u64 / spec.tabs as u64) as u32;
                let x1 = left + (u64::from(width) * (i + 1) as u64 / spec.tabs as u64) as u32;
                [x0 as f32, top as f32, x1 as f32, tab_bottom as f32]
            })
            .collect();
        let status_top = height.saturating_sub(spec.status_height).max(tab_bottom);
        let resource_bottom = tab_bottom
            .saturating_add(spec.content_height)
            .min(status_top);
        let resources = [
            left as f32,
            tab_bottom as f32,
            right as f32,
            resource_bottom as f32,
        ];
        let grid = [
            left as f32,
            resource_bottom as f32,
            right as f32,
            status_top as f32,
        ];
        let status = [left as f32, status_top as f32, right as f32, height as f32];
        Self {
            bounds,
            tabs,
            resources,
            grid,
            status,
            columns: spec.columns.max(1),
            row_height: spec.row_height.max(1),
            gap: spec.gap,
        }
    }
    pub fn cell(&self, index: usize) -> Rect {
        let column = index as u32 % self.columns;
        let row = index as u32 / self.columns;
        let left = self.grid[0] as u32;
        let width = (self.grid[2] - self.grid[0]).max(0.0) as u32;
        let inner = width.saturating_sub(self.gap.saturating_mul(self.columns + 1));
        let x0 = left
            + self.gap
            + (u64::from(inner) * u64::from(column) / u64::from(self.columns)) as u32
            + self.gap * column;
        let x1 = left
            + self.gap
            + (u64::from(inner) * u64::from(column + 1) / u64::from(self.columns)) as u32
            + self.gap * column;
        let y = (self.grid[1] as u32)
            .saturating_add(row.saturating_mul(self.row_height.saturating_add(self.gap)));
        [
            x0 as f32,
            y as f32,
            x1 as f32,
            y.saturating_add(self.row_height) as f32,
        ]
    }
    pub fn visible_rows(&self) -> usize {
        ((self.grid[3] - self.grid[1]).max(0.0) as u32 / (self.row_height + self.gap)) as usize
    }
}

#[cfg(test)]
#[path = "hud_layout_tests.rs"]
mod tests;
