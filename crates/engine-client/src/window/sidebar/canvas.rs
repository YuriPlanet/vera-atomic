// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canvas grids reuse the same observer-bound sidebar operations as the legacy view.
use super::*;
use crate::sidebar::UiPanelId;
use crate::{
    session::ui::UiRequest,
    sidebar::{GridView, GridVisual, PanelInfo, PresentedGridHits, SidebarDraw, SidebarHit},
    ui_canvas::{CanvasConfig, NodeId, PanelRef, Widget, layout::CanvasLayout},
};
use engine_render_proto::ui::UiBindingPacket;
use std::sync::Arc;

pub(super) struct GridObservation {
    pub panel: UiPanelId,
    pub request: UiRequest,
    pub packet: UiBindingPacket,
    pub focus: Option<EntityId>,
    pub candidates: Vec<(Handle, u32)>,
    pub denied: BTreeMap<AbilityId, engine_sim::ProductionDiagnosticKind>,
    pub pending: Vec<Handle>,
    pub blueprint_ready: bool,
}

pub(super) struct CanvasSnapshot {
    pub(super) frame: u64,
    pub(super) selection: BTreeSet<Handle>,
    pub(super) preview: Option<EntityId>,
    pub(super) observations: BTreeMap<UiPanelId, Option<GridObservation>>,
}

#[derive(Default)]
pub(super) struct GridState {
    pub(super) scroll_rows: usize,
    scroll_max: Option<usize>,
    active_panel: Option<UiPanelId>,
    follows_active: bool,
    layout: Option<SidebarLayout>,
    context: Option<(UiPanelId, UiButtonContext)>,
    presented: Option<PresentedGrid>,
}

struct PresentedGrid {
    selection: Arc<BTreeSet<Handle>>,
    hits: PresentedGridHits,
    context: UiButtonContext,
    panel: UiPanelId,
    follows_active: bool,
}

impl WindowSidebar {
    pub(super) fn canvas_observation_cached(
        &self,
        frame: u64,
        selection: &BTreeSet<Handle>,
        panel: UiPanelId,
    ) -> bool {
        self.canvas_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.frame == frame
                && snapshot.selection == *selection
                && snapshot.preview == self.preview
                && snapshot.observations.contains_key(&panel)
        })
    }

    pub(super) fn cache_canvas_observation(
        &mut self,
        frame: u64,
        selection: &BTreeSet<Handle>,
        panel: UiPanelId,
        observation: Option<GridObservation>,
    ) {
        if !self.canvas_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.frame == frame
                && snapshot.selection == *selection
                && snapshot.preview == self.preview
        }) {
            self.canvas_snapshot = Some(CanvasSnapshot {
                frame,
                selection: selection.clone(),
                preview: self.preview,
                observations: BTreeMap::new(),
            });
        }
        self.canvas_snapshot
            .as_mut()
            .unwrap()
            .observations
            .insert(panel, observation);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn canvas_readout_draws(
        &self,
        frame: &RenderFramePacket,
        rect: [f32; 4],
        clip: [f32; 4],
        scale: f32,
        hints_only: bool,
        budget: &mut crate::ui_canvas::budget::HudBudget,
        target: Option<WaitingTarget>,
    ) -> Vec<SidebarDraw> {
        let observation = self
            .canvas_snapshot
            .as_ref()
            .filter(|snapshot| snapshot.frame == frame.frame && snapshot.preview == self.preview)
            .and_then(|snapshot| snapshot.observations.get(&self.sidebar.active_panel()))
            .and_then(Option::as_ref);
        let blueprint_ready = observation.is_some_and(|view| view.blueprint_ready);
        let hints = self.status(
            frame.frame,
            self.sidebar.uses_blueprint_as_default_focus(),
            blueprint_ready,
            target,
        );
        self.sidebar.canvas_readout(
            observation.map(|view| &view.packet),
            rect,
            clip,
            scale,
            hints_only,
            hints,
            budget,
        )
    }
    /// Commit only after the corresponding frame was actually presented.
    pub fn commit_canvas_presented(&mut self, selection: &BTreeSet<Handle>) {
        let selection = Arc::new(selection.clone());
        let selectable = self
            .sidebar
            .panel_info()
            .into_iter()
            .map(|panel| {
                let available = self.canvas_snapshot.as_ref().is_some_and(|snapshot| {
                    self.panel_selectable(&panel, snapshot.frame, &selection)
                });
                (panel.id, available)
            })
            .collect();
        self.presented_panels = Some(super::panel_availability::PresentedPanels {
            selection: Arc::clone(&selection),
            selectable,
        });
        for state in self.canvas_grids.values_mut() {
            state.presented =
                state
                    .layout
                    .as_ref()
                    .zip(state.context)
                    .map(|(layout, (panel, context))| PresentedGrid {
                        selection: Arc::clone(&selection),
                        hits: layout.presented_grid_hits(),
                        context,
                        panel,
                        follows_active: state.follows_active,
                    });
        }
    }

    pub fn invalidate_canvas_presented(&mut self) {
        self.presented_panels = None;
        for state in self.canvas_grids.values_mut() {
            state.presented = None;
        }
    }

    /// A new canvas configuration may reuse node IDs for different panels.
    pub fn reset_canvas_configuration(&mut self) {
        self.canvas_snapshot = None;
        self.presented_panels = None;
        self.canvas_grids.clear();
    }

    pub fn presented_grid_hit(
        &self,
        id: NodeId,
        point: [f32; 2],
        right: bool,
        selection: &BTreeSet<Handle>,
    ) -> Option<SidebarHit> {
        let presented = self.canvas_grids.get(&id)?.presented.as_ref()?;
        (presented.selection.as_ref() == selection)
            .then(|| presented.hits.hit(point, right))
            .flatten()
    }

    /// Re-evaluate only the presented button and its exact operation before submission.
    #[allow(clippy::too_many_arguments)]
    pub fn fresh_grid_click(
        &mut self,
        id: NodeId,
        point: [f32; 2],
        right: bool,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        expected: SidebarHit,
        shift: bool,
    ) -> Vec<Command> {
        let Some(presented) = self
            .canvas_grids
            .get(&id)
            .and_then(|state| state.presented.as_ref())
        else {
            return Vec::new();
        };
        if presented.selection.as_ref() != selection
            || presented.hits.hit(point, right) != Some(expected)
        {
            return Vec::new();
        }
        if presented.follows_active && self.sidebar.active_panel() != presented.panel {
            return Vec::new();
        }
        let Some(button) = presented.hits.button_at(point) else {
            return Vec::new();
        };
        let Some(action) = (match expected {
            SidebarHit::Button(action) => Some(action),
            _ => None,
        }) else {
            return Vec::new();
        };
        let mut budget = MAX_TACTICAL_CONDITION_WORK;
        let Ok(view) =
            host.sim()
                .observe_ui_button(LOCAL_HOUSE, presented.context, button, &mut budget)
        else {
            return Vec::new();
        };
        let existing_production = matches!(
            action,
            SidebarAction::ProductionHold { .. } | SidebarAction::ProductionCancel { .. }
        ) || (matches!(action, SidebarAction::PreviewBlueprint { .. })
            && self
                .sidebar
                .canvas_button_output(presented.panel, button)
                .is_some());
        if !crate::sidebar::production_visible(view.visible, existing_production)
            || !self.sidebar.panel_contains_button(presented.panel, button)
        {
            return Vec::new();
        }
        let ability = self.sidebar.canvas_button_ability(presented.panel, button);
        let limit = presented.hits.batch_limit_at(point);
        let command = match action {
            SidebarAction::RequestAbility {
                caster,
                ability: requested,
            } if view.visible && view.enabled && ability == Some(requested) => {
                let Some(caster) = EntityId::from_wire(caster.0) else {
                    return Vec::new();
                };
                let mounted = host.sim().owner(caster) == Some(LOCAL_HOUSE)
                    && host.sim().position(caster).is_some()
                    && host
                        .sim()
                        .template(caster)
                        .and_then(|id| host.rules().templates().get(id.0 as usize))
                        .is_some_and(|def| def.abilities.contains(&requested));
                let valid = host
                    .rules()
                    .abilities
                    .get(requested.0 as usize)
                    .is_some_and(|def| {
                        if def.queue_manager.is_some() {
                            host.sim()
                                .observe_production_admission(
                                    LOCAL_HOUSE,
                                    caster,
                                    requested,
                                    &mut budget,
                                )
                                .unwrap_or(false)
                        } else {
                            host.sim()
                                .observe_ability(LOCAL_HOUSE, caster, requested)
                                .is_ok_and(|view| {
                                    view.phase == UiAbilityPhase::Idle
                                        && view.upfront_affordable
                                        && !view.busy
                                        && !view.suspended
                                })
                        }
                    });
                if mounted && valid {
                    self.ability_request(host, caster, requested)
                } else {
                    None
                }
            }
            SidebarAction::ProductionHold { key, order, held } => production_operation(key, order)
                .filter(|&operation| {
                    host.sim()
                        .observe_production_operation(LOCAL_HOUSE, operation)
                        .is_some_and(|view| Some(view.ability) == ability && view.held != held)
                })
                .map(|operation| Command::SetOperationHold {
                    house: LOCAL_HOUSE,
                    operation,
                    held,
                }),
            SidebarAction::ProductionCancel { key, order } => production_operation(key, order)
                .filter(|&operation| {
                    host.sim()
                        .observe_production_operation(LOCAL_HOUSE, operation)
                        .is_some_and(|view| Some(view.ability) == ability && view.held)
                })
                .map(|operation| Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation,
                }),
            SidebarAction::CastHold { caster, cast, held } => EntityId::from_wire(caster.0)
                .filter(|&caster| {
                    ability
                        .and_then(|ability| {
                            host.sim()
                                .observe_ability(LOCAL_HOUSE, caster, ability)
                                .ok()
                        })
                        .is_some_and(|view| {
                            host.sim().position(caster).is_some()
                                && view.cast == Some(CastId(cast))
                                && view.suspended != held
                        })
                })
                .map(|entity| Command::SetOperationHold {
                    house: LOCAL_HOUSE,
                    operation: OperationId::EntityCast {
                        entity,
                        cast: CastId(cast),
                    },
                    held,
                }),
            SidebarAction::CastCancel { caster, cast } => EntityId::from_wire(caster.0)
                .filter(|&caster| {
                    ability
                        .and_then(|ability| {
                            host.sim()
                                .observe_ability(LOCAL_HOUSE, caster, ability)
                                .ok()
                        })
                        .is_some_and(|view| {
                            host.sim().position(caster).is_some()
                                && view.cast == Some(CastId(cast))
                                && view.suspended
                        })
                })
                .map(|entity| Command::CancelOperation {
                    house: LOCAL_HOUSE,
                    operation: OperationId::EntityCast {
                        entity,
                        cast: CastId(cast),
                    },
                }),
            SidebarAction::PreviewBlueprint { entity, ability } => {
                let Some(entity) = EntityId::from_wire(entity.0) else {
                    return Vec::new();
                };
                if host.sim().owner(entity) != Some(LOCAL_HOUSE)
                    || host.sim().is_blueprint_pending(entity) != Some(true)
                {
                    return Vec::new();
                }
                if let Some(output) = self.sidebar.canvas_button_output(presented.panel, button) {
                    if host
                        .sim()
                        .template(entity)
                        .is_none_or(|template| template.0 != output)
                    {
                        return Vec::new();
                    }
                    let Some((placement_button, placement)) =
                        self.sidebar.placement_for(output as usize)
                    else {
                        return Vec::new();
                    };
                    if placement != ability
                        || !host
                            .sim()
                            .observe_ui_button(
                                LOCAL_HOUSE,
                                UiButtonContext::Entity(entity),
                                placement_button,
                                &mut budget,
                            )
                            .is_ok_and(|view| view.visible && view.enabled)
                    {
                        return Vec::new();
                    }
                } else if !view.enabled {
                    return Vec::new();
                }
                if let Some(ability) = ability {
                    let valid = host
                        .sim()
                        .template(entity)
                        .and_then(|id| host.rules().templates().get(id.0 as usize))
                        .is_some_and(|def| def.abilities.contains(&ability))
                        && host
                            .sim()
                            .observe_ability(LOCAL_HOUSE, entity, ability)
                            .is_ok_and(|view| {
                                view.phase == UiAbilityPhase::Idle
                                    && view.upfront_affordable
                                    && !view.busy
                                    && !view.suspended
                            });
                    if !valid {
                        return Vec::new();
                    }
                    self.preview = Some(entity);
                    Some(Command::RequestAbility {
                        house: LOCAL_HOUSE,
                        caster: entity,
                        ability,
                    })
                } else {
                    self.preview = (self.preview != Some(entity)).then_some(entity);
                    None
                }
            }
            _ => None,
        };
        command.map_or_else(Vec::new, |command| {
            Self::batch_command(host, command, shift && !right, limit)
        })
    }
    pub(super) fn invalidate_canvas(&mut self) {
        for state in self.canvas_grids.values_mut() {
            state.layout = None;
            state.scroll_max = None;
            if state.follows_active {
                state.presented = None;
            }
        }
    }
    pub(super) fn reset_active_grid_scrolls(&mut self) {
        for state in self.canvas_grids.values_mut() {
            if state.follows_active {
                state.scroll_rows = 0;
                state.active_panel = None;
            }
        }
    }
    pub fn panel_info(&self) -> Vec<PanelInfo> {
        self.sidebar.panel_info()
    }
    pub fn active_panel(&self) -> UiPanelId {
        self.sidebar.active_panel()
    }
    pub fn set_active_panel(&mut self, id: UiPanelId) -> bool {
        let previous = self.sidebar.active_panel();
        if !self.sidebar.set_active_panel(id) {
            return false;
        }
        if previous != id {
            self.reset_active_grid_scrolls();
            self.layout = None;
            self.preview = None;
            self.cache = None;
            self.invalidate_canvas();
        }
        true
    }

    pub(super) fn observe_canvas_panel(
        &self,
        panel: UiPanelId,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
    ) -> Result<Option<GridObservation>, UiObservationError> {
        let mut owned = selection
            .iter()
            .filter_map(|handle| EntityId::from_wire(handle.0))
            .filter(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE));
        let production = self.sidebar.entity_production_abilities_for(panel);
        let focus = if self.sidebar.uses_blueprint_focus_for(panel) {
            owned
                .find(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
                .or_else(|| {
                    frame
                        .entities
                        .iter()
                        .filter(|entity| entity.house == LOCAL_HOUSE.0 && entity.blueprint_pending)
                        .map(|entity| entity.handle)
                        .min()
                        .and_then(|handle| EntityId::from_wire(handle.0))
                })
        } else {
            let selected = owned.find(|&entity| {
                production.is_empty()
                    || host
                        .sim()
                        .template(entity)
                        .and_then(|template| host.rules().templates().get(template.0 as usize))
                        .is_some_and(|template| {
                            template.abilities.iter().any(|id| production.contains(id))
                        })
            });
            selected.or_else(|| entity_factory_focus(host, frame, &production))
        };
        let mut denied = BTreeMap::new();
        let candidates = panel_casters(
            host,
            frame,
            &self.sidebar.house_abilities_for(panel),
            focus,
            &production,
            &mut denied,
        );
        let mut selected = Vec::new();
        if let Some(id) = focus {
            selected.push(id);
        }
        for &(handle, _) in &candidates {
            if let Some(id) = EntityId::from_wire(handle.0)
                && !selected.contains(&id)
                && selected.len() < MAX_OBSERVED_SELECTION
            {
                selected.push(id);
            }
        }
        let request = self
            .sidebar
            .ui_request_for(panel, LOCAL_HOUSE, &selected, focus)
            .map_err(|_| UiObservationError::InvalidReference)?;
        let packet = match host.ui_snapshot(&request) {
            Ok(packet) => packet,
            Err(UiObservationError::BudgetExceeded) => return Ok(None),
            Err(error) => return Err(error),
        };
        let pending = focus
            .filter(|&id| host.sim().is_blueprint_pending(id) == Some(true))
            .map(|id| vec![Handle(id.to_wire())])
            .unwrap_or_default();
        Ok(Some(GridObservation {
            panel,
            request,
            packet,
            focus,
            candidates,
            denied,
            pending,
            blueprint_ready: frame
                .entities
                .iter()
                .any(|entity| entity.house == LOCAL_HOUSE.0 && entity.blueprint_pending),
        }))
    }

    /// Call after `refresh`; identical panel/context pairs share one observation.
    pub fn refresh_canvas_grids(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        config: &CanvasConfig,
        canvas: &CanvasLayout,
        budget: &mut crate::ui_canvas::budget::HudBudget,
    ) -> Result<(), UiObservationError> {
        let mut snapshot = self
            .canvas_snapshot
            .take()
            .filter(|cached| {
                cached.frame == frame.frame
                    && cached.selection == *selection
                    && cached.preview == self.preview
            })
            .unwrap_or_else(|| CanvasSnapshot {
                frame: frame.frame,
                selection: selection.clone(),
                preview: self.preview,
                observations: BTreeMap::new(),
            });
        self.canvas_grids.retain(|id, _| {
            config
                .node(*id)
                .is_some_and(|node| matches!(&node.widget, Widget::SlotGrid(_)))
        });
        for state in self.canvas_grids.values_mut() {
            state.layout = None;
            state.scroll_max = None;
        }
        let active = self.sidebar.active_panel();
        for placed in &canvas.nodes {
            let Some(node) = config.node(placed.id) else {
                continue;
            };
            let Widget::SlotGrid(grid) = &node.widget else {
                continue;
            };
            budget.enter(node.id);
            let slots_allowed = budget.take(placed.slots.len());
            if slots_allowed == 0 {
                continue;
            }
            let panel = match &grid.panel {
                PanelRef::Active => active,
                PanelRef::Named(panel) => match self.sidebar.panel_id(panel) {
                    Some(id) => id,
                    None => continue,
                },
            };
            if !self.sidebar.has_panel(panel) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) =
                snapshot.observations.entry(panel)
            {
                entry.insert(self.observe_canvas_panel(panel, host, frame, selection)?);
            }
            let Some(observation) = snapshot.observations[&panel].as_ref() else {
                continue;
            };
            let state = self.canvas_grids.entry(placed.id).or_default();
            state.context = Some((panel, observation.request.button_context));
            state.follows_active = matches!(grid.panel, PanelRef::Active);
            if matches!(grid.panel, PanelRef::Active) {
                if state.active_panel.is_some_and(|previous| previous != panel) {
                    state.scroll_rows = 0;
                }
                state.active_panel = Some(panel);
            }
            let mut view = GridView {
                panel,
                observer: LOCAL_HOUSE,
                focus: observation.focus,
                button_context: observation.request.button_context,
                bounds: placed.clip,
                viewport: canvas.viewport,
                slots: &placed.slots[..slots_allowed],
                columns: grid.columns,
                visible_rows: placed.grid.map_or(0, |grid| usize::from(grid.full_rows)),
                scroll_rows: &mut state.scroll_rows,
                house_abilities: &observation.candidates,
                denied: &observation.denied,
                pending_blueprints: &observation.pending,
                background: grid.row_chrome.is_none(),
            };
            state.layout = self.sidebar.layout_grid(&observation.packet, &mut view);
            state.scroll_max = state.layout.as_ref().map(|layout| layout.scroll_max);
        }
        // Observe each gated panel at most once per frame, sharing the same
        // bounded packet used by its grid when it is active.
        for panel in self
            .sidebar
            .panel_info()
            .into_iter()
            .filter(|panel| panel.require_items)
        {
            if snapshot.observations.contains_key(&panel.id) {
                continue;
            }
            if !self.sidebar.panel_has_buttons(panel.id) {
                snapshot.observations.insert(panel.id, None);
                continue;
            }
            if budget.take(1) == 0 {
                break;
            }
            snapshot.observations.insert(
                panel.id,
                self.observe_canvas_panel(panel.id, host, frame, selection)?,
            );
        }
        self.canvas_snapshot = Some(snapshot);
        Ok(())
    }

    fn canvas_current(&self, frame: u64, selection: &BTreeSet<Handle>) -> bool {
        self.canvas_snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.frame == frame && snapshot.selection == *selection)
    }

    pub fn canvas_grid_draws(&self, id: NodeId) -> Option<&[SidebarDraw]> {
        Some(&self.canvas_grids.get(&id)?.layout.as_ref()?.draws)
    }
    pub fn canvas_grid_visuals(
        &self,
        id: NodeId,
        frame: u64,
        selection: &BTreeSet<Handle>,
    ) -> Option<&[GridVisual]> {
        if !self.canvas_current(frame, selection) {
            return None;
        }
        Some(&self.canvas_grids.get(&id)?.layout.as_ref()?.grid_visuals)
    }
    #[cfg(test)]
    pub fn canvas_grid_hit(
        &self,
        id: NodeId,
        point: [f32; 2],
        right: bool,
        frame: u64,
        selection: &BTreeSet<Handle>,
    ) -> Option<SidebarHit> {
        if !self.canvas_current(frame, selection) {
            return None;
        }
        let layout = self.canvas_grids.get(&id)?.layout.as_ref()?;
        if right {
            layout.production_action_at(point).map(SidebarHit::Button)
        } else {
            layout.identity_at(point)
        }
    }
    pub fn canvas_grid_tooltip(
        &self,
        id: NodeId,
        point: [f32; 2],
        frame: u64,
        selection: &BTreeSet<Handle>,
    ) -> Vec<SidebarDraw> {
        if !self.canvas_current(frame, selection) {
            return Vec::new();
        }
        self.canvas_grids
            .get(&id)
            .and_then(|state| state.layout.as_ref())
            .map_or_else(Vec::new, |layout| layout.tooltip(point))
    }
    #[cfg(test)]
    pub fn canvas_grid_click(
        &mut self,
        id: NodeId,
        point: [f32; 2],
        right: bool,
        host: &SessionHost,
        selection: &BTreeSet<Handle>,
        shift: bool,
    ) -> Vec<Command> {
        if !self.canvas_current(host.sim().frame(), selection) {
            return Vec::new();
        }
        let Some(layout) = self
            .canvas_grids
            .get(&id)
            .and_then(|state| state.layout.as_ref())
        else {
            return Vec::new();
        };
        let limit = layout.batch_limit_at(point);
        let action = if right {
            self.sidebar.right_click_grid(layout, point)
        } else {
            self.sidebar.click_grid(layout, point)
        };
        let Some(command) = self.execute_action(action, host) else {
            return Vec::new();
        };
        Self::batch_command(host, command, shift && !right, limit)
    }
    pub fn canvas_grid_can_scroll(&self, id: NodeId, rows: i32) -> bool {
        self.canvas_grids
            .get(&id)
            .and_then(|state| state.scroll_max.map(|max| (state, max)))
            .is_some_and(|(state, max)| {
                if rows < 0 {
                    state.scroll_rows > 0
                } else {
                    rows > 0 && state.scroll_rows < max
                }
            })
    }
    pub fn canvas_grid_scroll(&mut self, id: NodeId, rows: i32) {
        if !self.canvas_grid_can_scroll(id, rows) {
            return;
        }
        if let Some(state) = self.canvas_grids.get_mut(&id) {
            let max = state.scroll_max.unwrap_or(0);
            state.scroll_rows = if rows < 0 {
                state
                    .scroll_rows
                    .saturating_sub(rows.unsigned_abs() as usize)
            } else {
                state.scroll_rows.saturating_add(rows as usize).min(max)
            };
            state.layout = None;
        }
    }
}
