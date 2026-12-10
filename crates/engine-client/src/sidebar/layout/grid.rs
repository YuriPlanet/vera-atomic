// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sidebar::UiPanelId;
use crate::ui_canvas::layout::PlacedSlot;
use engine_sim::{EntityId, HouseId, UiButtonContext};

fn button_queue<'a>(
    def: &crate::sidebar::config::Button,
    packet: &'a UiBindingPacket,
    focus: Option<Handle>,
) -> Option<&'a engine_render_proto::ui::ProductionQueue> {
    def.manager.and_then(|(manager, scope)| {
        packet.queues.iter().find(|q| match (scope, q.key) {
            (Scope::House, QueueKey::House { manager: id }) => id == manager.0,
            (
                Scope::Entity,
                QueueKey::Entity {
                    entity,
                    manager: id,
                },
            ) => Some(entity) == focus && id == manager.0,
            _ => false,
        })
    })
}

/// Read-only inputs for one independently scrolled canvas grid.
pub struct GridView<'a> {
    pub panel: UiPanelId,
    pub observer: HouseId,
    pub focus: Option<EntityId>,
    /// The context from the request that produced this packet.
    pub button_context: UiButtonContext,
    pub bounds: [f32; 4],
    pub viewport: [u32; 2],
    pub slots: &'a [PlacedSlot],
    pub columns: u16,
    pub visible_rows: usize,
    pub scroll_rows: &'a mut usize,
    pub house_abilities: &'a [(Handle, u32)],
    pub pending_blueprints: &'a [Handle],
    pub background: bool,
}

impl Sidebar {
    fn button_visible(
        &self,
        def: &crate::sidebar::config::Button,
        value: ButtonValue,
        queue: Option<&engine_render_proto::ui::ProductionQueue>,
        ready: &[(
            engine_schema::AbilityId,
            Handle,
            Option<engine_schema::AbilityId>,
        )],
    ) -> bool {
        let existing = match def.action {
            Action::RequestAbility(ability) if def.manager.is_some() => {
                queue.is_some_and(|queue| {
                    queue.orders.iter().any(|order| order.ability == ability.0)
                }) || ready.iter().any(|(id, _, _)| *id == ability)
            }
            _ => false,
        };
        crate::sidebar::production_visible(
            !matches!(value, ButtonValue::Known { visible: false, .. }),
            existing,
        )
    }

    #[cfg(feature = "window")]
    pub(crate) fn panel_has_visible_entries(
        &self,
        panel: UiPanelId,
        packet: &UiBindingPacket,
        focus: Option<Handle>,
    ) -> bool {
        self.panel_has_visible_entries_with_ready(panel, packet, focus, &self.ready)
    }

    #[cfg(feature = "window")]
    pub(crate) fn panel_has_visible_entries_with_ready(
        &self,
        panel: UiPanelId,
        packet: &UiBindingPacket,
        focus: Option<Handle>,
        ready: &[(
            engine_schema::AbilityId,
            Handle,
            Option<engine_schema::AbilityId>,
        )],
    ) -> bool {
        let Some(index) = self.panel_index(panel) else {
            return false;
        };
        packet.buttons.iter().any(|observed| {
            matches!(observed.value, ButtonValue::Known { .. })
                && self
                    .config
                    .buttons
                    .iter()
                    .find(|button| button.panel == index && button.rule_button.0 == observed.id)
                    .is_some_and(|def| {
                        self.button_visible(
                            def,
                            observed.value,
                            button_queue(def, packet, focus),
                            ready,
                        )
                    })
        })
    }
    pub fn layout_grid(
        &self,
        packet: &UiBindingPacket,
        view: &mut GridView<'_>,
    ) -> Option<SidebarLayout> {
        let panel = self.panel_index(view.panel)?;
        let context_matches = match (
            self.config.panels[panel].context,
            view.focus,
            view.button_context,
        ) {
            (PanelContext::House, _, UiButtonContext::House) => true,
            (PanelContext::Entity, Some(focus), UiButtonContext::Entity(entity)) => entity == focus,
            (PanelContext::Entity, None, UiButtonContext::House) => packet.buttons.is_empty(),
            _ => false,
        };
        if packet.observer != view.observer.0
            || view.columns == 0
            || view.slots.len() > 1024
            || !context_matches
            || view.focus.is_some_and(|focus| {
                !packet
                    .selected
                    .iter()
                    .any(|entity| entity.entity.0 == focus.to_wire())
            })
            || view.bounds.iter().any(|value| !value.is_finite())
        {
            return None;
        }
        let slots: Vec<_> = view
            .slots
            .iter()
            .filter_map(|slot| {
                if slot
                    .rect
                    .iter()
                    .chain(slot.clip.iter())
                    .any(|value| !value.is_finite())
                {
                    return None;
                }
                let clip = crate::sidebar::hud_layout::HudLayout::clip(slot.clip, view.bounds)
                    .and_then(|clip| {
                        crate::sidebar::hud_layout::HudLayout::clip(slot.rect, clip)
                    })?;
                Some(PlacedSlot {
                    index: slot.index,
                    rect: slot.rect,
                    clip,
                })
            })
            .collect();
        let mut out = SidebarLayout {
            frame: packet.frame,
            observer: packet.observer,
            draws: Vec::new(),
            bounds: view.bounds,
            panel,
            revision: self.revision,
            hits: Vec::new(),
            details: Vec::new(),
            production_hits: Vec::new(),
            cast_hits: Vec::new(),
            tooltip_viewport: Some(view.viewport),
            grid_visuals: Vec::new(),
            scroll_max: 0,
        };
        self.draw_grid(
            &mut out,
            packet,
            panel,
            view.focus.map(|id| Handle(id.to_wire())),
            &slots,
            view.columns as usize,
            view.visible_rows,
            view.scroll_rows,
            view.house_abilities,
            view.pending_blueprints,
            view.background,
        );
        Some(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_grid(
        &self,
        out: &mut SidebarLayout,
        packet: &UiBindingPacket,
        panel_index: usize,
        focus: Option<Handle>,
        slots: &[PlacedSlot],
        cols: usize,
        visible_rows: usize,
        scroll_rows: &mut usize,
        house_abilities: &[(Handle, u32)],
        pending_blueprints: &[Handle],
        background: bool,
    ) {
        let panel = &self.config.panels[panel_index];
        let focused =
            focus.and_then(|focus| packet.selected.iter().find(|entity| entity.entity == focus));
        let foreground = [0.92, 0.92, 0.88, 1.0];
        let mut buttons = Vec::new();
        for observed in &packet.buttons {
            let Some(def) =
                self.config.buttons.iter().find(|button| {
                    button.panel == panel_index && button.rule_button.0 == observed.id
                })
            else {
                continue;
            };
            let queue = button_queue(def, packet, focus);
            if !self.button_visible(def, observed.value, queue, &self.ready) {
                continue;
            }
            buttons.push((def, observed.value, queue));
        }
        let rows = buttons.len().div_ceil(cols);
        out.scroll_max = if visible_rows == 0 {
            0
        } else {
            rows.saturating_sub(visible_rows)
        };
        *scroll_rows = (*scroll_rows).min(out.scroll_max);
        for slot in slots {
            let index = scroll_rows
                .saturating_mul(cols)
                .saturating_add(usize::from(slot.index));
            let Some((def, value, queue)) = buttons.get(index).copied() else {
                continue;
            };
            let button_rect = slot.rect;
            let body_bounds = slot.clip;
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
            let mut waiting_for_funds = false;
            let mut status_caster = focus;
            let mut cast_hit = None;
            let mut enabled = can_rule;
            let mut batch_limit = 1;
            // Right-click controls the live order independently of whether the
            // left-click action is currently a completed blueprint preview.
            let queue_caption =
                queue.map(|queue| format!("{}/{}", queue.orders.len(), queue.capacity));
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
            let mut operation_ready = ready.is_some();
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
                                            && view.upfront_affordable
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
                                status.clear();
                                if let Some(order) =
                                    queue.orders.iter().find(|order| order.ability == ability.0)
                                {
                                    waiting_for_funds = order.waiting_for_funds;
                                    operation_ready |= order.phase == ProductionPhase::Ready;
                                    if order.held {
                                        resume = Some(SidebarAction::ProductionHold {
                                            key: queue.key,
                                            order: order.id,
                                            held: false,
                                        });
                                        enabled = true;
                                    }
                                    status = if order.held {
                                        self.text("UI:ONHOLD", "ON HOLD")
                                    } else if order.waiting_for_funds {
                                        self.text("UI:NOFUNDS", "NO FUNDS")
                                    } else {
                                        production_phase(self, order.phase)
                                    }
                                    .to_owned();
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
                                view.phase == AbilityPhase::Idle
                                    && view.upfront_affordable
                                    && !view.busy
                                    && !view.suspended
                            });
                            if let Some(view) = ability_view {
                                waiting_for_funds = view.waiting_for_funds;
                                operation_ready |= matches!(
                                    view.phase,
                                    AbilityPhase::Ready | AbilityPhase::WaitingTarget
                                );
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
            let cameo = def.cameo.as_ref().and_then(|name| self.cameos.get(name));
            let full_cameo = !background && cameo.is_some();
            if let Some(visible) = if !full_cameo {
                rect(&mut out.draws, body_bounds, button_rect, color)
            } else {
                crate::sidebar::hud_layout::HudLayout::clip(button_rect, body_bounds)
            } {
                out.grid_visuals.push(GridVisual {
                    index: slot.index,
                    button: def.rule_button,
                    rect: button_rect,
                    clip: visible,
                    progress: ratio,
                    held: production_hit.is_some_and(|(_, _, held)| held)
                        || cast_hit.is_some_and(|(_, _, held)| held),
                    waiting_for_funds,
                    ready: operation_ready,
                    enabled,
                    overlay_draws: Vec::new(),
                });
                let icon_width = if cameo.is_some() {
                    (row_height - 8.0).max(0.0).min(cell_width / 2.0)
                } else {
                    0.0
                };
                if let Some(image) = cameo {
                    let (available_width, available_height) = if full_cameo {
                        (cell_width, row_height)
                    } else {
                        (icon_width, icon_width)
                    };
                    let factor = (available_width / image.width as f32)
                        .min(available_height / image.height as f32);
                    let actual_width = image.width as f32 * factor;
                    let actual_height = image.height as f32 * factor;
                    let inset = if full_cameo { 0.0 } else { 4.0 };
                    let left = x + inset + (available_width - actual_width) / 2.0;
                    let image_top = top + inset + (available_height - actual_height) / 2.0;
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
                let combined_status =
                    if ready.is_none() && matches!(def.action, Action::RequestAbility(_)) {
                        match queue_caption.as_deref() {
                            Some(count) if status.is_empty() => count.to_owned(),
                            Some(count) => format!("{status} {count}"),
                            None => status.clone(),
                        }
                    } else {
                        status.clone()
                    };
                let mut details = vec![def.label.clone()];
                if let Some((name, amount)) = &def.cost {
                    details.push(format!("{}: {}", name, amount));
                } else {
                    details.push("COST: NONE".to_owned());
                }
                details.push(if combined_status.is_empty() {
                    if enabled { "AVAILABLE" } else { "UNAVAILABLE" }.to_owned()
                } else {
                    combined_status.clone()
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
                if !full_cameo {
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
                        &combined_status,
                        if enabled {
                            foreground
                        } else {
                            [0.68, 0.68, 0.68, 1.0]
                        },
                    );
                } else {
                    let overlay = &mut out.grid_visuals.last_mut().unwrap().overlay_draws;
                    if !enabled && !operation_ready {
                        rect(overlay, visible, button_rect, [0.0, 0.0, 0.0, 0.55]);
                    }
                    if !status.is_empty() {
                        rect(
                            overlay,
                            visible,
                            [x, top, x + cell_width, top + 12.0],
                            [0.0, 0.0, 0.0, 0.7],
                        );
                        text(overlay, visible, [x + 2.0, top + 2.0], &status, foreground);
                    }
                    if let Some(count) = queue_caption
                        .as_deref()
                        .filter(|_| production_hit.is_some())
                    {
                        rect(
                            overlay,
                            visible,
                            [x, top + 12.0, x + cell_width, top + 24.0],
                            [0.0, 0.0, 0.0, 0.7],
                        );
                        text(overlay, visible, [x + 2.0, top + 14.0], count, foreground);
                    }
                }
                if let Some(ratio) = ratio {
                    let draws = if full_cameo {
                        &mut out.grid_visuals.last_mut().unwrap().overlay_draws
                    } else {
                        &mut out.draws
                    };
                    let bar = [
                        x + 3.0,
                        top + row_height - 7.0,
                        x + cell_width - 3.0,
                        top + row_height - 3.0,
                    ];
                    rect(draws, visible, bar, [0.12, 0.12, 0.12, 1.0]);
                    rect(
                        draws,
                        visible,
                        [bar[0], bar[1], bar[0] + (bar[2] - bar[0]) * ratio, bar[3]],
                        [0.2, 0.75, 0.3, 1.0],
                    );
                }
            }
        }
    }
}
