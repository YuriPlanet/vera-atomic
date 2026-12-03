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
}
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
        let width = 210.0_f32.min(self.bounds[0].max(0.0));
        if width < 30.0 {
            return Vec::new();
        }
        let height = 8.0 + lines.len() as f32 * 12.0;
        let area = [
            self.bounds[0] - width,
            point[1].min((self.bounds[3] - height).max(0.0)),
            self.bounds[0],
            0.0,
        ];
        let area = [area[0], area[1], area[2], area[1] + height];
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
                        | SidebarAction::PreviewBlueprint { .. }),
                    ) => Some(SidebarHit::Button(action)),
                    _ => None,
                })
            })
            .flatten()
    }

    pub fn production_action_at(&self, point: [f32; 2]) -> Option<SidebarAction> {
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
    p[0] >= rect[0] && p[0] < rect[2] && p[1] >= rect[1] && p[1] < rect[3]
}
fn clip(r: [f32; 4], bounds: [f32; 4]) -> Option<[f32; 4]> {
    let c = [
        r[0].max(bounds[0]),
        r[1].max(bounds[1]),
        r[2].min(bounds[2]),
        r[3].min(bounds[3]),
    ];
    (c[0] < c[2] && c[1] < c[3]).then_some(c)
}
fn rect(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    r: [f32; 4],
    color: [f32; 4],
) -> Option<[f32; 4]> {
    let r = clip(r, bounds)?;
    let r = clip(r.map(f32::round), bounds)?;
    out.push(SidebarDraw::Rect { rect: r, color });
    Some(r)
}
fn text(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    origin: [f32; 2],
    value: &str,
    color: [f32; 4],
) {
    text_scaled(out, bounds, origin, value, color, 1);
}
fn text_scaled(
    out: &mut Vec<SidebarDraw>,
    bounds: [f32; 4],
    origin: [f32; 2],
    value: &str,
    color: [f32; 4],
    scale: u32,
) {
    let origin = origin.map(f32::round);
    let glyph = scale as f32;
    if origin[0] < bounds[0]
        || origin[1] < bounds[1]
        || origin[1]
            + if value.is_ascii() {
                8.0 * glyph
            } else {
                11.0 * glyph
            }
            > bounds[3]
        || origin[0] >= bounds[2]
    {
        return;
    }
    let mut width = 0.0;
    let text: String = value
        .chars()
        .take_while(|ch| {
            width += if ch.is_ascii() {
                6.0 * glyph
            } else {
                12.0 * glyph
            };
            width <= bounds[2] - origin[0]
        })
        .collect();
    if !text.is_empty() {
        out.push(SidebarDraw::Text {
            origin,
            text,
            color,
            scale,
        });
    }
}
fn progress(value: Progress) -> Option<f32> {
    if value.total == 0 {
        return None;
    }
    let amount = value.whole as f64 + f64::from(value.fraction_q32) / 4_294_967_296.0;
    Some((amount / value.total as f64).clamp(0.0, 1.0) as f32)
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
    fn bounds(&self, viewport: [u32; 2]) -> [f32; 4] {
        let width = self.config.width.min(viewport[0]) as f32;
        [
            viewport[0] as f32 - width,
            0.0,
            viewport[0] as f32,
            viewport[1] as f32,
        ]
    }

    /// Whether a physical-pixel point is inside the sidebar, including its background.
    pub fn contains(&self, viewport: [u32; 2], point: [f32; 2]) -> bool {
        contains(self.bounds(viewport), point)
    }

    fn shell(&self, viewport: [u32; 2], frame: u64, observer: u32, tabs: bool) -> SidebarLayout {
        let bounds = self.bounds(viewport);
        let width = bounds[2] - bounds[0];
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
        };
        let foreground = [0.92, 0.92, 0.88, 1.0];
        rect(&mut out.draws, bounds, bounds, [0.06, 0.08, 0.09, 0.96]);
        if !tabs {
            return out;
        }
        let tab_width = width / self.config.panels.len() as f32;
        let tab_height = self.config.tab_height as f32;
        for (i, panel) in self.config.panels.iter().enumerate() {
            let tab = [
                bounds[0] + tab_width * i as f32,
                self.top_inset,
                bounds[0] + tab_width * (i + 1) as f32,
                self.top_inset + tab_height,
            ];
            if let Some(hit) = rect(
                &mut out.draws,
                bounds,
                tab,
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

    /// Preserve navigation when the UI snapshot cannot be obtained. The observer
    /// comes from the latest trusted request; before one exists it is `u32::MAX`.
    pub fn unavailable_layout(&self, viewport: [u32; 2], frame: u64) -> SidebarLayout {
        let mut out = self.shell(viewport, frame, self.observer.unwrap_or(u32::MAX), true);
        let bounds = out.bounds;
        text(
            &mut out.draws,
            bounds,
            [
                bounds[0] + 4.0,
                self.top_inset + self.config.tab_height as f32 + 4.0,
            ],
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
        let mut out = self.shell(viewport, packet.frame, packet.observer, authorized);
        let bounds = out.bounds;
        let width = bounds[2] - bounds[0];
        let foreground = [0.92, 0.92, 0.88, 1.0];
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
        let tab_height = self.top_inset + self.config.tab_height as f32;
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
        let status_top = if lines == 0 {
            bounds[3]
        } else {
            (bounds[3] - (lines as f32 * status_stride + 8.0)).max(tab_height.min(bounds[3]))
        };
        let body_bounds = [bounds[0], bounds[1], bounds[2], status_top];
        let mut y = tab_height + 4.0;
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
            y += 12.0;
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
        let row_height = self.config.row_height as f32;
        let gap = self.config.gap as f32;
        let available = ((body_bounds[3] - y).max(0.0) / (row_height + gap)).floor() as usize;
        self.scroll_rows = self.scroll_rows.min(rows.saturating_sub(available.max(1)));
        let cell_width = (width - gap * (cols + 1) as f32) / cols as f32;
        for (index, (def, value)) in buttons.iter().enumerate().skip(self.scroll_rows * cols) {
            let row = index / cols - self.scroll_rows;
            let col = index % cols;
            let x = bounds[0] + gap + col as f32 * (cell_width + gap);
            let top = y + row as f32 * (row_height + gap);
            let button_rect = [x, top, x + cell_width, top + row_height];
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
                                        if order.waiting_for_funds && !order.held {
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
                                status = if view.waiting_for_funds {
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
