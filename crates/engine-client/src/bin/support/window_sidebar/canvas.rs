// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canvas grids reuse the same observer-bound sidebar operations as the legacy view.
use super::*;
use engine_client::{
    session::ui::UiRequest,
    sidebar::{GridView, GridVisual, PanelInfo, SidebarDraw, SidebarHit},
    ui_canvas::{CanvasConfig, NodeId, PanelRef, Widget, layout::CanvasLayout},
};
use engine_render_proto::ui::UiBindingPacket;
use engine_schema::UiPanelId;

pub(super) struct GridObservation {
    pub panel: UiPanelId,
    pub request: UiRequest,
    pub packet: UiBindingPacket,
    pub focus: Option<EntityId>,
    pub candidates: Vec<(Handle, u32)>,
    pub pending: Vec<Handle>,
}

#[derive(Default)]
pub(super) struct GridState {
    scroll_rows: usize,
    layout: Option<SidebarLayout>,
}

impl WindowSidebar {
    pub(super) fn invalidate_canvas(&mut self) {
        self.active_observation = None;
        self.canvas_snapshot = None;
        for state in self.canvas_grids.values_mut() {
            state.layout = None;
        }
    }
    pub fn request_canvas_ability(
        &mut self,
        host: &SessionHost,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Command> {
        self.ability_request(host, caster, ability)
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
            self.layout = None;
            self.preview = None;
            self.cache = None;
            self.invalidate_canvas();
        }
        true
    }

    fn observe_canvas_panel(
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
        let mut candidates = house_casters(host, frame, &self.sidebar.house_abilities_for(panel));
        if let Some((caster, ability)) = self.tracked
            && candidates.iter().any(|(_, id)| *id == ability.0)
            && host.sim().position(caster).is_some()
        {
            candidates.retain(|(_, id)| *id != ability.0);
            candidates.push((Handle(caster.to_wire()), ability.0));
        }
        let mut selected = Vec::new();
        for id in focus.into_iter().chain(self.tracked.map(|(id, _)| id)) {
            if !selected.contains(&id) {
                selected.push(id);
            }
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
            pending,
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
    ) -> Result<(), UiObservationError> {
        self.canvas_snapshot = None;
        self.canvas_grids.retain(|id, _| {
            config
                .node(*id)
                .is_some_and(|node| matches!(&node.widget, Widget::SlotGrid(_)))
        });
        for state in self.canvas_grids.values_mut() {
            state.layout = None;
        }
        let active = self.sidebar.active_panel();
        let panel_ids: BTreeSet<_> = self
            .sidebar
            .panel_info()
            .into_iter()
            .map(|info| info.id)
            .collect();
        let mut observations = BTreeMap::<UiPanelId, GridObservation>::new();
        if let Some(observation) = self.active_observation.take()
            && observation.packet.frame == frame.frame
        {
            observations.insert(observation.panel, observation);
        }
        for placed in &canvas.nodes {
            let Some(node) = config.node(placed.id) else {
                continue;
            };
            let Widget::SlotGrid(grid) = &node.widget else {
                continue;
            };
            let panel = match &grid.panel {
                PanelRef::Active => active,
                PanelRef::Named(panel) => match panel.id {
                    Some(id) => id,
                    None => continue,
                },
            };
            if !panel_ids.contains(&panel) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = observations.entry(panel) {
                let Some(observation) = self.observe_canvas_panel(panel, host, frame, selection)?
                else {
                    continue;
                };
                entry.insert(observation);
            }
            let observation = &observations[&panel];
            let state = self.canvas_grids.entry(placed.id).or_default();
            let mut view = GridView {
                panel,
                observer: LOCAL_HOUSE,
                focus: observation.focus,
                button_context: observation.request.button_context,
                bounds: placed.clip,
                viewport: canvas.viewport,
                slots: &placed.slots,
                columns: grid.columns,
                visible_rows: placed.grid.map_or(0, |grid| usize::from(grid.full_rows)),
                scroll_rows: &mut state.scroll_rows,
                house_abilities: &observation.candidates,
                pending_blueprints: &observation.pending,
                background: grid.row_chrome.is_none(),
            };
            state.layout = self.sidebar.layout_grid(&observation.packet, &mut view);
        }
        self.active_observation = observations.remove(&active);
        self.canvas_snapshot = Some((frame.frame, selection.clone()));
        Ok(())
    }

    fn canvas_current(&self, frame: u64, selection: &BTreeSet<Handle>) -> bool {
        self.canvas_snapshot
            .as_ref()
            .is_some_and(|(actual, selected)| *actual == frame && selected == selection)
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
        let limit = layout.batch_limit_at(point).min(5);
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
    pub fn canvas_grid_scroll(&mut self, id: NodeId, rows: i32) {
        if let Some(state) = self.canvas_grids.get_mut(&id) {
            state.scroll_rows = if rows < 0 {
                state
                    .scroll_rows
                    .saturating_sub(rows.unsigned_abs() as usize)
            } else {
                state.scroll_rows.saturating_add(rows as usize)
            };
            state.layout = None;
        }
    }
}
