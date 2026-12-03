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

mod interaction;
mod power_meter;
mod primitives;
mod shell;

use primitives::{progress, rect, text, text_scaled};

/// Rectangles are [left, top, right, bottom] in physical pixels, half-open.
#[derive(Clone, Debug, PartialEq)]
pub enum SidebarDraw {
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
            status.iter().copied().map(|fallback| ("", fallback)),
        )
    }

    pub fn layout_with_hints(
        &mut self,
        packet: &UiBindingPacket,
        viewport: [u32; 2],
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
        hints: &[(&str, &str)],
    ) -> SidebarLayout {
        self.layout_inner(
            packet,
            viewport,
            house_abilities,
            pending_blueprints,
            hints.iter().copied(),
        )
    }

    fn layout_inner<'a>(
        &mut self,
        packet: &UiBindingPacket,
        viewport: [u32; 2],
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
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
        let mut buttons = Vec::new();
        for observed in &packet.buttons {
            if observed.panel != Some(panel.rule.0) {
                continue;
            }
            let Some(def) =
                self.config.buttons.iter().find(|button| {
                    button.panel == self.active && button.rule_button.0 == observed.id
                })
            else {
                continue;
            };
            if matches!(observed.value, ButtonValue::Known { visible: false, .. }) {
                continue;
            }
            buttons.push((def, observed.value));
        }
        let cols = self.config.columns as usize;
        let rows = buttons.len().div_ceil(cols);
        let available = regions.visible_rows();
        self.scroll_rows = self.scroll_rows.min(rows.saturating_sub(available.max(1)));
        for (index, (def, value)) in buttons.iter().enumerate().skip(self.scroll_rows * cols) {
            let button_rect = regions.cell(index - self.scroll_rows * cols);
            let x = button_rect[0];
            let top = button_rect[1];
            let cell_width = button_rect[2] - x;
            let row_height = button_rect[3] - top;
            let can_rule = matches!(
                value,
                ButtonValue::Known {
                    visible: true,
                    enabled: true
                }
            );
            let mut status = if matches!(value, ButtonValue::Known { .. }) {
                "".to_owned()
            } else {
                self.text("UI:BUTTONUNAVAILABLE", "UNAVAILABLE").to_owned()
            };
            let mut ratio = None;
            let mut status_caster = self.focus;
            let mut cast_hit = None;
            let mut enabled = can_rule;
            let mut batch_limit = 1;
            // Right-click controls the live order independently of whether the
            // left-click action is currently a completed blueprint preview.
            let queue = def.manager.and_then(|(manager, scope)| {
                packet.queues.iter().find(|q| match (scope, q.key) {
                    (Scope::House, QueueKey::House { manager: id }) => id == manager.0,
                    (
                        Scope::Entity,
                        QueueKey::Entity {
                            entity,
                            manager: id,
                        },
                    ) => Some(entity) == self.focus && id == manager.0,
                    _ => false,
                })
            });
            let production_hit = match (def.action, queue) {
                (Action::RequestAbility(ability), Some(queue)) => queue
                    .orders
                    .iter()
                    .find(|order| order.ability == ability.0)
                    .map(|order| (queue.key, order.id, order.held)),
                _ => None,
            };
            let mut resume = None;
            let ready = match def.action {
                Action::RequestAbility(ability) => {
                    self.ready.iter().find(|(id, _, _)| *id == ability).copied()
                }
                Action::PreviewBlueprint(_) => None,
            };
            let action = if let Some((_, entity, ability)) = ready {
                enabled = true;
                status = self.text("UI:READY", "READY").to_owned();
                Some(SidebarAction::PreviewBlueprint { entity, ability })
            } else {
                match def.action {
                    Action::PreviewBlueprint(ability) => {
                        let entity = focused.filter(|entity| {
                            self.config
                                .blueprint
                                .get(entity.template as usize)
                                .copied()
                                .unwrap_or(false)
                                && pending_blueprints.contains(&entity.entity)
                        });
                        enabled &= entity.is_some();
                        if let Some(ability) = ability {
                            enabled &= entity.is_some_and(|entity| {
                                self.config
                                    .mounted_abilities
                                    .get(entity.template as usize)
                                    .is_some_and(|ids| ids.contains(&ability))
                                    && entity.abilities.iter().any(|view| {
                                        view.ability == ability.0
                                            && view.phase == AbilityPhase::Idle
                                            && !view.busy
                                            && !view.suspended
                                    })
                            });
                        }
                        entity.map(|entity| SidebarAction::PreviewBlueprint {
                            entity: entity.entity,
                            ability,
                        })
                    }
                    Action::RequestAbility(ability) => {
                        let caster = match panel.context {
                            PanelContext::House => house_abilities
                                .iter()
                                .filter(|(_, id)| *id == ability.0)
                                .map(|(handle, _)| *handle)
                                .min(),
                            PanelContext::Entity => focused
                                .filter(|entity| {
                                    self.config
                                        .mounted_abilities
                                        .get(entity.template as usize)
                                        .is_some_and(|ids| ids.contains(&ability))
                                })
                                .map(|entity| entity.entity),
                        };
                        status_caster = caster;
                        enabled &= caster.is_some();
                        if def.manager.is_some() {
                            enabled &= queue.is_some_and(|queue| {
                                queue.orders.len() < usize::from(queue.capacity)
                            });
                            if let Some(queue) = queue {
                                batch_limit = usize::from(queue.capacity)
                                    .saturating_sub(queue.orders.len())
                                    .min(5);
                                status = format!("{}/{}", queue.orders.len(), queue.capacity);
                                if let Some(order) =
                                    queue.orders.iter().find(|order| order.ability == ability.0)
                                {
                                    if order.held {
                                        resume = Some(SidebarAction::ProductionHold {
                                            key: queue.key,
                                            order: order.id,
                                            held: false,
                                        });
                                        enabled = true;
                                    }
                                    status = format!(
                                        "{} {}/{}",
                                        if order.held {
                                            self.text("UI:ONHOLD", "ON HOLD")
                                        } else if order.waiting_for_funds {
                                            self.text("UI:NOFUNDS", "NO FUNDS")
                                        } else {
                                            production_phase(self, order.phase)
                                        },
                                        queue.orders.len(),
                                        queue.capacity
                                    );
                                    ratio = order.progress.and_then(progress);
                                }
                            } else {
                                status = self.text("UI:QUEUEUNKNOWN", "QUEUE UNKNOWN").into();
                            }
                        } else {
                            let ability_view = caster
                                .and_then(|caster| {
                                    packet
                                        .selected
                                        .iter()
                                        .find(|entity| entity.entity == caster)
                                })
                                .and_then(|entity| {
                                    entity
                                        .abilities
                                        .iter()
                                        .find(|view| view.ability == ability.0)
                                });
                            enabled &= ability_view.is_some_and(|view| {
                                view.phase == AbilityPhase::Idle && !view.busy && !view.suspended
                            });
                            if let Some(view) = ability_view {
                                if let (Some(caster), Some(cast), Some(held)) =
                                    (caster, view.cast, view.held)
                                {
                                    cast_hit = Some((caster, cast, held));
                                    if held {
                                        resume = Some(SidebarAction::CastHold {
                                            caster,
                                            cast,
                                            held: false,
                                        });
                                        enabled = true;
                                    }
                                }
                                status = if view.held == Some(true) {
                                    self.text("UI:ONHOLD", "ON HOLD").into()
                                } else if view.waiting_for_funds {
                                    self.text("UI:NOFUNDS", "NO FUNDS").into()
                                } else if view.zero_speed {
                                    self.text("UI:PAUSED", "PAUSED").into()
                                } else {
                                    ability_phase(self, view.phase).into()
                                };
                                ratio = view.progress.and_then(progress);
                            } else {
                                status = self.text("UI:ABILITYUNKNOWN", "ABILITY UNKNOWN").into();
                            }
                        }
                        resume.or_else(|| {
                            caster.map(|caster| SidebarAction::RequestAbility { caster, ability })
                        })
                    }
                }
            };
            if let Some(status) = def.timer_status {
                ratio = status_caster
                    .and_then(|caster| {
                        packet
                            .selected
                            .iter()
                            .find(|entity| entity.entity == caster)
                    })
                    .and_then(|entity| {
                        entity
                            .statuses
                            .iter()
                            .find(|value| value.status == status.0)
                    })
                    .and_then(|value| {
                        progress(Progress {
                            whole: value.remaining,
                            fraction_q32: 0,
                            total: value.total,
                        })
                    });
            }
            let color = if ready.is_some() {
                if (packet.frame / 8).is_multiple_of(2) {
                    [0.65, 0.57, 0.12, 1.0]
                } else {
                    [0.4, 0.42, 0.12, 1.0]
                }
            } else if enabled {
                [0.22, 0.31, 0.25, 1.0]
            } else {
                [0.17, 0.17, 0.17, 1.0]
            };
            if let Some(visible) = rect(&mut out.draws, body_bounds, button_rect, color) {
                let cameo = def.cameo.as_ref().and_then(|name| self.cameos.get(name));
                let icon_width = if cameo.is_some() {
                    (row_height - 8.0).max(0.0).min(cell_width / 2.0)
                } else {
                    0.0
                };
                if let Some(image) = cameo {
                    let factor = (icon_width / f32::from(image.width))
                        .min(icon_width / f32::from(image.height));
                    let actual_width = f32::from(image.width) * factor;
                    let actual_height = f32::from(image.height) * factor;
                    let left = x + 4.0 + (icon_width - actual_width) / 2.0;
                    let image_top = top + 4.0 + (icon_width - actual_height) / 2.0;
                    out.draws.push(SidebarDraw::Cameo {
                        rect: [
                            left,
                            image_top,
                            left + actual_width,
                            image_top + actual_height,
                        ],
                        clip: visible,
                        image: std::sync::Arc::clone(image),
                    });
                }
                let mut details = vec![def.label.clone()];
                if let Some((name, amount)) = &def.cost {
                    details.push(format!("{}: {}", name, amount));
                } else {
                    details.push("COST: NONE".to_owned());
                }
                details.push(if status.is_empty() {
                    if enabled { "AVAILABLE" } else { "UNAVAILABLE" }.to_owned()
                } else {
                    status.clone()
                });
                details.push(format!(
                    "UI CONDITIONS: {}",
                    if can_rule {
                        "MET"
                    } else {
                        "NOT MET OR UNKNOWN"
                    }
                ));
                if def.conditions.is_empty() {
                    details.push("REQUIREMENTS: NONE".to_owned());
                } else {
                    details.extend(def.conditions.iter().take(6).cloned());
                }
                out.details.push((visible, details, batch_limit));
                if let Some((key, order, held)) = production_hit {
                    out.production_hits.push((visible, key, order, held));
                }
                if let Some((caster, cast, held)) = cast_hit {
                    out.cast_hits.push((visible, caster, cast, held));
                }
                // A partially clipped row is never activated outside its visible area.
                out.hits.push((
                    visible,
                    Hit::Button(if enabled {
                        action.unwrap_or(SidebarAction::Consumed)
                    } else {
                        SidebarAction::Consumed
                    }),
                ));
                text(
                    &mut out.draws,
                    visible,
                    [x + 4.0 + icon_width, top + 4.0],
                    &def.label,
                    foreground,
                );
                text(
                    &mut out.draws,
                    visible,
                    [x + 4.0 + icon_width, top + 16.0],
                    &status,
                    if enabled {
                        foreground
                    } else {
                        [0.68, 0.68, 0.68, 1.0]
                    },
                );
                if let Some(ratio) = ratio {
                    let bar = [
                        x + 3.0,
                        top + row_height - 7.0,
                        x + cell_width - 3.0,
                        top + row_height - 3.0,
                    ];
                    rect(&mut out.draws, visible, bar, [0.12, 0.12, 0.12, 1.0]);
                    rect(
                        &mut out.draws,
                        visible,
                        [bar[0], bar[1], bar[0] + (bar[2] - bar[0]) * ratio, bar[3]],
                        [0.2, 0.75, 0.3, 1.0],
                    );
                }
            }
        }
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
