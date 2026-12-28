// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::ProductionDiagnosticKind;
pub(super) type Denials = std::collections::BTreeMap<AbilityId, ProductionDiagnosticKind>;

fn denial_text(sidebar: &Sidebar, reason: ProductionDiagnosticKind) -> &str {
    use ProductionDiagnosticKind as D;
    let (key, fallback) = match reason {
        D::ProductLimit => ("UI:PRODUCTLIMIT", "Production limit reached"),
        D::QueueFull | D::WorldQueueFull => ("UI:QUEUEFULL", "Queue full"),
        D::ServiceFull => ("UI:SERVICEFULL", "No free service slots"),
        D::InsufficientFunds => ("UI:INSUFFICIENTFUNDS", "Insufficient funds"),
        D::ConditionDenied => ("UI:PREREQUISITE", "Requirements not met"),
        _ => ("UI:BUTTONUNAVAILABLE", "Unavailable"),
    };
    sidebar.text(key, fallback)
}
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
    pub denied: &'a Denials,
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

    /// The active order nearest completion, independent of carousel scroll and
    /// the active tab. Multiple panels may observe one manager.
    #[cfg(feature = "window")]
    pub(crate) fn panel_progress(&self, panel: UiPanelId, packet: &UiBindingPacket) -> Option<f32> {
        let index = self.panel_index(panel)?;
        packet
            .queues
            .iter()
            .flat_map(|queue| &queue.orders)
            .filter(|order| order.phase != ProductionPhase::Queued)
            .filter_map(|order| {
                let ratio = order.progress.and_then(progress)?;
                self.config
                    .buttons
                    .iter()
                    .any(|btn| {
                        btn.panel == index && btn.ability().is_some_and(|id| id.0 == order.ability)
                    })
                    .then_some(ratio)
            })
            .max_by(f32::total_cmp)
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
        self.layout_grid_buttons(packet, None, view)
    }

    /// Reuse all ordinary eligibility and targeting for a projected ordering
    /// without copying the packet's selected entities and production queues.
    pub(crate) fn layout_grid_buttons(
        &self,
        packet: &UiBindingPacket,
        ordered: Option<&[engine_render_proto::ui::Button]>,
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
            ordered,
            panel,
            view.focus.map(|id| Handle(id.to_wire())),
            &slots,
            view.columns as usize,
            view.visible_rows,
            view.scroll_rows,
            view.house_abilities,
            view.denied,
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
        ordered: Option<&[engine_render_proto::ui::Button]>,
        panel_index: usize,
        focus: Option<Handle>,
        slots: &[PlacedSlot],
        cols: usize,
        visible_rows: usize,
        scroll_rows: &mut usize,
        house_abilities: &[(Handle, u32)],
        denied: &Denials,
        pending_blueprints: &[Handle],
        background: bool,
    ) {
        let panel = &self.config.panels[panel_index];
        let focused =
            focus.and_then(|focus| packet.selected.iter().find(|entity| entity.entity == focus));
        let foreground = [0.92, 0.92, 0.88, 1.0];
        let mut buttons = Vec::new();
        for observed in ordered.unwrap_or(&packet.buttons) {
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
            buttons.push((def, observed.value, queue, observed.sort_weight));
        }
        if ordered.is_none() && self.config.cameos.by_name {
            buttons.sort_unstable_by(|a, b| {
                a.3.cmp(&b.3).then_with(|| {
                    self.config
                        .cameos
                        .compare(a.0, b.0, self.order_side, self.config.price_counter)
                })
            });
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
            let Some((def, value, queue, _)) = buttons.get(index).copied() else {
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
            let production = match (def.action, queue) {
                (Action::RequestAbility(ability), Some(queue)) => {
                    let mut matches = queue
                        .orders
                        .iter()
                        .filter(|order| order.ability == ability.0);
                    matches
                        .next()
                        .map(|order| (queue.key, order, 1 + matches.count()))
                }
                _ => None,
            };
            let production_hit = production.map(|(key, order, _)| (key, order.id, order.held));
            let mut resume = None;
            let ready = match def.action {
                Action::RequestAbility(ability) => {
                    self.ready.iter().find(|(id, _, _)| *id == ability).copied()
                }
                Action::Unavailable | Action::PreviewBlueprint(_) => None,
            };
            let mut operation_ready = ready.is_some();
            let action = if let Some((_, entity, ability)) = ready {
                enabled = true;
                status = self.text("UI:READY", "READY").to_owned();
                Some(SidebarAction::PreviewBlueprint { entity, ability })
            } else {
                match def.action {
                    Action::Unavailable => {
                        enabled = false;
                        None
                    }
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
                            enabled &= !denied.contains_key(&ability);
                            enabled &= queue.is_some_and(|queue| {
                                queue.orders.len() < usize::from(queue.capacity)
                            });
                            if let Some(queue) = queue {
                                batch_limit = usize::from(queue.capacity)
                                    .saturating_sub(queue.orders.len())
                                    .min(5);
                                status.clear();
                                if let Some((_, order, _)) = production {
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
                                    if order.phase != ProductionPhase::Queued && !operation_ready {
                                        ratio =
                                            Some(order.progress.and_then(progress).unwrap_or(0.));
                                    }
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
            let cameo = def
                .alt_cameo
                .as_ref()
                .and_then(|(file, status)| {
                    let selected = packet
                        .selected
                        .iter()
                        .find(|unit| Some(unit.entity) == status_caster)?;
                    selected
                        .statuses
                        .iter()
                        .any(|s| s.status == status.0)
                        .then(|| self.cameos.get(file))
                        .flatten()
                })
                .or_else(|| def.cameo.as_ref().and_then(|name| self.button_cameo(name)));
            let full_cameo = !background && cameo.is_some();
            if let Some(visible) = if !full_cameo {
                rect(&mut out.draws, body_bounds, button_rect, color)
            } else {
                crate::sidebar::hud_layout::HudLayout::clip(button_rect, body_bounds)
            } {
                let quantity = production.and_then(|(_, order, count)| {
                    (full_cameo && (count > 1 || order.phase == ProductionPhase::Queued))
                        .then_some(count)
                });
                let show_status = full_cameo
                    && !status.is_empty()
                    && (operation_ready
                        || production.is_none_or(|(_, order, _)| {
                            order.held
                                || order.waiting_for_funds
                                || !matches!(
                                    order.phase,
                                    ProductionPhase::Charging | ProductionPhase::Queued
                                )
                        }));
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
                    caption_role: Default::default(),
                    caption: show_status.then(|| status.clone()),
                    quantity,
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
                let queue_caption = queue
                    .filter(|_| !full_cameo)
                    .map(|queue| format!("{}/{}", queue.orders.len(), queue.capacity));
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
                let mut details = if self.config.extended_tips {
                    // Inventory tokens and other internal counters do not have a
                    // cash price. Only the HUD's declared resources are quoted.
                    let mut lines = vec![def.label.clone()];
                    for (counter, _, amount) in &def.costs {
                        if let Some(resource) =
                            self.config.resources.iter().find(|r| r.counter == *counter)
                        {
                            if self.config.price_counter == Some(*counter) {
                                lines[0].push_str(&format!(" ${amount}"));
                            } else {
                                lines.push(format!("{}: {amount}", resource.label));
                            }
                        }
                    }
                    lines.extend(def.production_stats.iter().cloned());
                    lines
                } else if full_cameo && let [(_, _, amount)] = def.costs.as_slice() {
                    vec![format!("{} ${amount}", def.label)]
                } else {
                    let mut lines = vec![def.label.clone()];
                    for (_, name, amount) in &def.costs {
                        lines.push(format!("{name}: {amount}"));
                    }
                    if !full_cameo {
                        if !combined_status.is_empty() {
                            lines.push(combined_status.clone());
                        }
                        lines.extend(def.conditions.iter().take(6).cloned());
                    }
                    lines
                };
                if let Some(note) = &def.note {
                    details.push(note.clone());
                }
                if !enabled
                    && ready.is_none()
                    && (def.note.is_none() || can_rule)
                    && let Some(reason) = def.ability().and_then(|id| denied.get(&id))
                {
                    details.push(denial_text(self, *reason).to_owned());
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
                }
                if let Some(ratio) = ratio.filter(|_| !full_cameo) {
                    let draws = &mut out.draws;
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

impl SidebarLayout {
    /// Add the same live status that the grid printed on the icon to its tooltip.
    #[cfg(feature = "window")]
    pub(crate) fn grid_hint(&mut self, index: usize, hint: String) {
        if let Some((_, details, _)) = self.details.get_mut(index) {
            details.push(hint);
        }
    }
}
