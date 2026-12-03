// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Hit, Sidebar, SidebarAction, SidebarDraw, SidebarHit, SidebarLayout, text};

impl SidebarLayout {
    pub fn batch_limit_at(&self, point: [f32; 2]) -> usize {
        self.details
            .iter()
            .rev()
            .find(|(rect, _, _)| contains(*rect, point))
            .map_or(1, |(_, _, count)| *count)
    }

    pub fn tooltip(&self, point: [f32; 2]) -> Vec<SidebarDraw> {
        let Some((_, lines, _)) = self
            .details
            .iter()
            .rev()
            .find(|(rect, _, _)| contains(*rect, point))
        else {
            return Vec::new();
        };
        let width = match self.tooltip_viewport {
            Some([width, _]) => 210.0_f32.min(width as f32),
            None => 210.0_f32.min(self.bounds[0].max(0.0)),
        };
        if width < 30.0 {
            return Vec::new();
        }
        let height = 8.0 + lines.len() as f32 * 12.0;
        let (left, top, bottom) =
            if let Some([viewport_width, viewport_height]) = self.tooltip_viewport {
                let right_room = viewport_width as f32 - self.bounds[2];
                let left = if right_room >= width {
                    self.bounds[2]
                } else if self.bounds[0] >= width {
                    self.bounds[0] - width
                } else {
                    point[0].clamp(0.0, (viewport_width as f32 - width).max(0.0))
                };
                let top = point[1].clamp(0.0, (viewport_height as f32 - height).max(0.0));
                (left, top, (top + height).min(viewport_height as f32))
            } else {
                let top = point[1].min((self.bounds[3] - height).max(0.0));
                (self.bounds[0] - width, top, top + height)
            };
        let area = [left, top, left + width, bottom];
        let mut draws = vec![SidebarDraw::Rect {
            rect: area,
            color: [0.04, 0.06, 0.05, 0.96],
        }];
        for (index, line) in lines.iter().enumerate() {
            text(
                &mut draws,
                area,
                [area[0] + 4.0, area[1] + 4.0 + index as f32 * 12.0],
                line,
                [0.92, 0.92, 0.88, 1.0],
            );
        }
        draws
    }
    /// True for the complete sidebar, including non-interactive background.
    pub fn contains(&self, point: [f32; 2]) -> bool {
        contains(self.bounds, point)
    }

    /// Returns the topmost actionable hit, independent of sidebar revision.
    pub fn identity_at(&self, point: [f32; 2]) -> Option<SidebarHit> {
        if !self.contains(point) {
            return None;
        }
        self.hits
            .iter()
            .rev()
            .find_map(|(bounds, hit)| {
                if !contains(*bounds, point) {
                    return None;
                }
                Some(match *hit {
                    Hit::Panel(panel) if panel != self.panel => Some(SidebarHit::Panel(panel)),
                    Hit::Button(
                        action @ (SidebarAction::RequestAbility { .. }
                        | SidebarAction::ProductionHold { .. }
                        | SidebarAction::CastHold { .. }
                        | SidebarAction::PreviewBlueprint { .. }),
                    ) => Some(SidebarHit::Button(action)),
                    _ => None,
                })
            })
            .flatten()
    }

    pub fn production_action_at(&self, point: [f32; 2]) -> Option<SidebarAction> {
        if let Some(&(_, caster, cast, held)) = self
            .cast_hits
            .iter()
            .rev()
            .find(|(bounds, ..)| contains(*bounds, point))
        {
            return Some(if held {
                SidebarAction::CastCancel { caster, cast }
            } else {
                SidebarAction::CastHold {
                    caster,
                    cast,
                    held: true,
                }
            });
        }
        self.production_hits
            .iter()
            .rev()
            .find(|(bounds, ..)| contains(*bounds, point))
            .map(|&(_, key, order, held)| {
                if held {
                    SidebarAction::ProductionCancel { key, order }
                } else {
                    SidebarAction::ProductionHold {
                        key,
                        order,
                        held: true,
                    }
                }
            })
    }
}
fn contains(rect: [f32; 4], p: [f32; 2]) -> bool {
    crate::sidebar::hud_layout::HudLayout::contains(rect, p)
}

impl Sidebar {
    /// Fixed-panel grids share the same actions without changing the active panel.
    pub fn click_grid(&self, layout: &SidebarLayout, point: [f32; 2]) -> SidebarAction {
        if !layout.contains(point) {
            return SidebarAction::Ignored;
        }
        if layout.revision != self.revision {
            return SidebarAction::Consumed;
        }
        layout
            .hits
            .iter()
            .rev()
            .find_map(|(bounds, hit)| {
                if !contains(*bounds, point) {
                    return None;
                }
                match hit {
                    Hit::Button(action) => Some(*action),
                    Hit::Panel(_) => None,
                }
            })
            .unwrap_or(SidebarAction::Consumed)
    }

    pub fn right_click_grid(&self, layout: &SidebarLayout, point: [f32; 2]) -> SidebarAction {
        if !layout.contains(point) {
            return SidebarAction::Ignored;
        }
        if layout.revision != self.revision {
            return SidebarAction::Consumed;
        }
        layout
            .production_action_at(point)
            .unwrap_or(SidebarAction::Consumed)
    }

    /// Whether a physical-pixel point is inside the sidebar, including its background.
    pub fn contains(&self, viewport: [u32; 2], point: [f32; 2]) -> bool {
        contains(self.bounds(viewport), point)
    }

    /// Hit test from topmost draw to background. Stale panel layouts cannot act.
    pub fn click(&mut self, layout: &SidebarLayout, point: [f32; 2]) -> SidebarAction {
        if !layout.contains(point) {
            return SidebarAction::Ignored;
        }
        if layout.panel != self.active || layout.revision != self.revision {
            return SidebarAction::Consumed;
        }
        for (bounds, hit) in layout.hits.iter().rev() {
            if contains(*bounds, point) {
                return match *hit {
                    Hit::Panel(panel) if panel != self.active => {
                        self.active = panel;
                        self.scroll_rows = 0;
                        self.revision = self.revision.wrapping_add(1);
                        SidebarAction::PanelChanged
                    }
                    Hit::Panel(_) => SidebarAction::Consumed,
                    Hit::Button(action) => action,
                };
            }
        }
        SidebarAction::Consumed
    }

    pub fn right_click(&self, layout: &SidebarLayout, point: [f32; 2]) -> SidebarAction {
        if !layout.contains(point) {
            return SidebarAction::Ignored;
        }
        if layout.panel != self.active || layout.revision != self.revision {
            return SidebarAction::Consumed;
        }
        layout
            .production_action_at(point)
            .unwrap_or(SidebarAction::Consumed)
    }
}
