// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Lightweight hit identities retained only after a successful presentation.
use super::{Handle, Hit, QueueKey, SidebarAction, SidebarHit, SidebarLayout};

pub struct PresentedGridHits {
    bounds: [f32; 4],
    panel: usize,
    hits: Vec<([f32; 4], Hit)>,
    production: Vec<([f32; 4], QueueKey, u64, bool)>,
    casts: Vec<([f32; 4], Handle, u64, bool)>,
    buttons: Vec<([f32; 4], engine_schema::UiButtonId)>,
    batch_limits: Vec<([f32; 4], usize)>,
}

impl SidebarLayout {
    pub fn presented_grid_hits(&self) -> PresentedGridHits {
        PresentedGridHits {
            bounds: self.bounds,
            panel: self.panel,
            hits: self.hits.clone(),
            production: self.production_hits.clone(),
            casts: self.cast_hits.clone(),
            buttons: self
                .grid_visuals
                .iter()
                .map(|visual| (visual.clip, visual.button))
                .collect(),
            batch_limits: self
                .details
                .iter()
                .map(|(rect, _, limit)| (*rect, *limit))
                .collect(),
        }
    }
}

impl PresentedGridHits {
    pub fn hit(&self, point: [f32; 2], right: bool) -> Option<SidebarHit> {
        if right {
            production_action(&self.casts, &self.production, point).map(SidebarHit::Button)
        } else {
            identity(self.bounds, self.panel, &self.hits, point)
        }
    }
    pub fn button_at(&self, point: [f32; 2]) -> Option<engine_schema::UiButtonId> {
        self.buttons
            .iter()
            .rev()
            .find(|(bounds, _)| contains(*bounds, point))
            .map(|(_, id)| *id)
    }
    pub fn batch_limit_at(&self, point: [f32; 2]) -> usize {
        self.batch_limits
            .iter()
            .rev()
            .find(|(rect, _)| contains(*rect, point))
            .map_or(1, |(_, limit)| *limit)
    }
}

pub(super) fn identity(
    bounds: [f32; 4],
    panel: usize,
    hits: &[([f32; 4], Hit)],
    point: [f32; 2],
) -> Option<SidebarHit> {
    if !contains(bounds, point) {
        return None;
    }
    hits.iter()
        .rev()
        .find_map(|(bounds, hit)| {
            if !contains(*bounds, point) {
                return None;
            }
            Some(match *hit {
                Hit::Panel(index) if index != panel => Some(SidebarHit::Panel(index)),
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

pub(super) fn production_action(
    casts: &[([f32; 4], Handle, u64, bool)],
    production: &[([f32; 4], QueueKey, u64, bool)],
    point: [f32; 2],
) -> Option<SidebarAction> {
    if let Some(&(_, caster, cast, held)) = casts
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
    production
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

fn contains(rect: [f32; 4], point: [f32; 2]) -> bool {
    crate::sidebar::hud_layout::HudLayout::contains(rect, point)
}
