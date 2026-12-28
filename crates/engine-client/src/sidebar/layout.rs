// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Physical-pixel drawing and hit testing built from the same rectangles.
use super::{
    Sidebar,
    config::{Action, PanelContext},
};
use engine_render_proto::{
    Handle,
    ui::{AbilityPhase, ButtonValue, ProductionPhase, Progress, QueueKey, UiBindingPacket},
};
use engine_schema::{AbilityId, Scope};

mod grid;
mod hits;
mod interaction;
mod power_meter;
mod primitives;
mod resources;
mod shell;

pub use grid::GridView;
pub use hits::PresentedGridHits;
use primitives::{progress, rect, text, text_scaled};

/// Rectangles are [left, top, right, bottom] in physical pixels, half-open.
#[derive(Clone, Debug, PartialEq)]
pub enum SidebarDraw {
    /// Composite the visible screen behind an active tooltip, before foreground text.
    #[cfg(feature = "window")]
    Backdrop {
        rect: [f32; 4],
        sigma: u16,
    },
    Rect {
        rect: [f32; 4],
        color: [f32; 4],
    },
    Text {
        origin: [f32; 2],
        text: String,
        color: [f32; 4],
        scale: u32,
    },
    /// Text clipped to the inherited canvas rectangle in physical pixels.
    ClippedText {
        role: crate::ui_canvas::FontRole,
        origin: [f32; 2],
        text: String,
        color: [f32; 4],
        scale: f32,
        clip: [f32; 4],
    },
    Cameo {
        rect: [f32; 4],
        clip: [f32; 4],
        image: std::sync::Arc<super::Cameo>,
    },
    Texture {
        rect: [f32; 4],
        clip: [f32; 4],
        image: std::sync::Arc<crate::sprite::SpriteFrame>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SidebarAction {
    Ignored,
    Consumed,
    PanelChanged,
    RequestAbility {
        caster: Handle,
        ability: AbilityId,
    },
    ProductionHold {
        key: QueueKey,
        order: u64,
        held: bool,
    },
    ProductionCancel {
        key: QueueKey,
        order: u64,
    },
    CastHold {
        caster: Handle,
        cast: u64,
        held: bool,
    },
    CastCancel {
        caster: Handle,
        cast: u64,
    },
    PreviewBlueprint {
        entity: Handle,
        ability: Option<AbilityId>,
    },
}

/// Semantic identity of an actionable press in a particular layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SidebarHit {
    Panel(usize),
    Button(SidebarAction),
}

/// Observed operation state for one visible grid slot.
#[derive(Clone, Debug, PartialEq)]
pub struct GridVisual {
    pub button: engine_schema::UiButtonId,
    pub index: u16,
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub progress: Option<f32>,
    pub held: bool,
    pub waiting_for_funds: bool,
    pub ready: bool,
    pub enabled: bool,
    /// A full-size icon only needs an actionable label. A queue fraction belongs to a card.
    pub caption: Option<String>,
    pub caption_role: crate::ui_canvas::FontRole,
    /// Orders for this button, including the active copy when more than one is queued.
    pub quantity: Option<usize>,
}

#[derive(Clone, Copy)]
enum Hit {
    Panel(usize),
    Button(SidebarAction),
}

pub struct SidebarLayout {
    pub frame: u64,
    pub observer: u32,
    pub draws: Vec<SidebarDraw>,
    bounds: [f32; 4],
    panel: usize,
    revision: u64,
    hits: Vec<([f32; 4], Hit)>,
    details: Vec<([f32; 4], Vec<String>, usize)>,
    production_hits: Vec<([f32; 4], QueueKey, u64, bool)>,
    cast_hits: Vec<([f32; 4], Handle, u64, bool)>,
    tooltip_viewport: Option<[u32; 2]>,
    pub grid_visuals: Vec<GridVisual>,
    pub scroll_max: usize,
}
fn production_phase(sidebar: &Sidebar, phase: ProductionPhase) -> &str {
    let (key, fallback) = match phase {
        ProductionPhase::Queued => ("UI:QUEUED", "QUEUED"),
        ProductionPhase::Charging => ("UI:BUILDING", "BUILDING"),
        ProductionPhase::Paused => ("UI:PAUSED", "PAUSED"),
        ProductionPhase::Ready => ("UI:READY", "READY"),
        ProductionPhase::WaitingExit => ("UI:WAITEXIT", "WAIT EXIT"),
    };
    sidebar.text(key, fallback)
}
fn ability_phase(sidebar: &Sidebar, phase: AbilityPhase) -> &str {
    let (key, fallback) = match phase {
        AbilityPhase::Idle | AbilityPhase::Ready => ("UI:READY", "READY"),
        AbilityPhase::Cooldown => ("UI:COOLDOWN", "COOLDOWN"),
        AbilityPhase::Charging => ("UI:CHARGING", "CHARGING"),
        AbilityPhase::WaitingTarget => ("UI:SELECTTARGET", "SELECT TARGET"),
        AbilityPhase::Resolving => ("UI:RESOLVING", "RESOLVING"),
    };
    sidebar.text(key, fallback)
}

impl Sidebar {
    /// Preserve navigation when the UI snapshot cannot be obtained. The observer
    /// comes from the latest trusted request; before one exists it is `u32::MAX`.
    pub fn unavailable_layout(&self, viewport: [u32; 2], frame: u64) -> SidebarLayout {
        let regions = self.regions(viewport, 0, 0);
        let mut out = self.shell(frame, self.observer.unwrap_or(u32::MAX), true, &regions);
        let bounds = out.bounds;
        text(
            &mut out.draws,
            bounds,
            [bounds[0] + 4.0, regions.resources[1] + 4.0],
            self.text("UI:UNAVAILABLE", "UI UNAVAILABLE"),
            [0.92, 0.92, 0.88, 1.0],
        );
        out
    }

    /// `house_abilities` is a trusted host-built list of live, spatial, owned
    /// casters and abilities they mount. The host revalidates before submission.
    pub fn layout(
        &mut self,
        packet: &UiBindingPacket,
        viewport: [u32; 2],
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
        status: &[&str],
    ) -> SidebarLayout {
        self.layout_inner(
            packet,
            viewport,
            house_abilities,
            pending_blueprints,
            &Default::default(),
            status.iter().copied().map(|fallback| ("", fallback)),
        )
    }

    pub fn layout_with_hints(
        &mut self,
        packet: &UiBindingPacket,
        viewport: [u32; 2],
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
        denied: &grid::Denials,
        hints: &[(&str, &str)],
    ) -> SidebarLayout {
        self.layout_inner(
            packet,
            viewport,
            house_abilities,
            pending_blueprints,
            denied,
            hints.iter().copied(),
        )
    }

    fn layout_inner<'a>(
        &mut self,
        packet: &UiBindingPacket,
        viewport: [u32; 2],
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
        denied: &grid::Denials,
        hints: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> SidebarLayout {
        let authorized = self.observer == Some(packet.observer);
        let bounds = self.bounds(viewport);
        let width = bounds[2] - bounds[0];
        let foreground = [0.92, 0.92, 0.88, 1.0];
        let mut status = [""; 3];
        let mut lines = 0;
        for (slot, (key, fallback)) in status.iter_mut().zip(hints) {
            *slot = self.config.strings.text(key, fallback);
            lines += 1;
        }
        let roomy = bounds[3] >= 240.0
            && status
                .iter()
                .take(lines)
                .all(|line| line.chars().count() as f32 * 12.0 <= width - 8.0);
        let (status_scale, status_stride) = if roomy { (2, 20.0) } else { (1, 12.0) };
        let content_height = 4
            + self.config.resources.len() as u32 * 12
            + if self.config.power_meter.is_some() {
                24
            } else {
                0
            }
            + if self.config.panels[self.active].context == PanelContext::Entity {
                12
            } else {
                0
            };
        let status_height = if lines == 0 {
            0
        } else {
            (lines as f32 * status_stride + 8.0) as u32
        };
        let regions = self.regions(viewport, content_height, status_height);
        let mut out = self.shell(packet.frame, packet.observer, authorized, &regions);
        if !authorized {
            text(
                &mut out.draws,
                bounds,
                [bounds[0] + 4.0, 4.0],
                self.text("UI:UNAVAILABLE", "UI UNAVAILABLE"),
                foreground,
            );
            return out;
        }
        let status_top = regions.status[1];
        let body_bounds = [bounds[0], bounds[1], bounds[2], regions.grid[3]];
        let mut y = regions.resources[1] + 4.0;
        for resource in &self.config.resources {
            let value = packet
                .resources
                .iter()
                .find(|value| value.counter == resource.counter.0);
            let label = value.map_or_else(
                || format!("{}: ?", resource.label),
                |value| format!("{}: {}", resource.label, value.value),
            );
            text(
                &mut out.draws,
                body_bounds,
                [bounds[0] + 4.0, y],
                &label,
                foreground,
            );
            y += 12.0;
        }
        y = self.draw_power_meter(&mut out.draws, body_bounds, y, packet);
        let panel = &self.config.panels[self.active];
        let focused = self
            .focus
            .and_then(|focus| packet.selected.iter().find(|entity| entity.entity == focus));
        if panel.context == PanelContext::Entity {
            let header = match focused {
                None => self.text("UI:SELECTENTITY", "SELECT ENTITY").to_owned(),
                Some(entity) => entity.health.map_or_else(
                    || self.text("UI:SELECTED", "SELECTED").to_owned(),
                    |hp| {
                        format!(
                            "{}: {}/{}",
                            self.text("UI:HEALTH", "HP"),
                            hp.current,
                            hp.maximum
                        )
                    },
                ),
            };
            text(
                &mut out.draws,
                body_bounds,
                [bounds[0] + 4.0, y],
                &header,
                foreground,
            );
        }
        let cols = self.config.columns as usize;
        let available = regions.visible_rows();
        let count = available.saturating_add(1).saturating_mul(cols).min(256);
        let slots: Vec<_> = (0..count)
            .map(|index| crate::ui_canvas::layout::PlacedSlot {
                index: index as u16,
                rect: regions.cell(index),
                clip: body_bounds,
            })
            .collect();
        let mut scroll = self.scroll_rows;
        self.draw_grid(
            &mut out,
            packet,
            None,
            self.active,
            self.focus,
            &slots,
            cols,
            available,
            &mut scroll,
            house_abilities,
            denied,
            pending_blueprints,
            true,
        );
        self.scroll_rows = scroll;
        if lines > 0 {
            let area = [bounds[0], status_top, bounds[2], bounds[3]];
            rect(&mut out.draws, bounds, area, [0.10, 0.14, 0.12, 1.0]);
            for (index, line) in status.iter().take(lines).enumerate() {
                text_scaled(
                    &mut out.draws,
                    area,
                    [
                        bounds[0] + 4.0,
                        status_top + 4.0 + index as f32 * status_stride,
                    ],
                    line,
                    foreground,
                    status_scale,
                );
            }
        }
        out
    }
}
