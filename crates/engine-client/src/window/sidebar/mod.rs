// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
use std::path::Path;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    io,
};

use crate::{
    session::SessionHost,
    sidebar::{
        Sidebar, SidebarAction, SidebarConfig, SidebarError, SidebarLayout, TacticalAbility,
        TacticalTab,
    },
    sidebar_render::PreviewCell,
    terrain::TerrainIndex,
};
use engine_map::CellCoord;
use engine_render_proto::{Handle, RenderFramePacket, ui::QueueKey};
#[cfg(test)]
use engine_schema::CastInput;
use engine_schema::{AbilityId, Rules, Symbols};
use engine_sim::{
    AbilityTarget, CastId, Command, EntityId, HouseId, OperationId, ProductionOrderId,
    UiAbilityPhase, UiButtonContext, UiObservationError,
};

fn production_operation(key: QueueKey, order: u64) -> Option<OperationId> {
    let order = ProductionOrderId(order);
    Some(match key {
        QueueKey::Entity { entity, .. } => OperationId::EntityProduction {
            entity: EntityId::from_wire(entity.0)?,
            order,
        },
        QueueKey::House { manager } => OperationId::HouseProduction {
            manager: engine_schema::QueueManagerId(manager),
            order,
        },
    })
}

pub const LOCAL_HOUSE: HouseId = HouseId(0);
pub(super) const MAX_LAYOUT_BYTES: usize = 1024 * 1024;
const MAX_OBSERVED_SELECTION: usize = 256;
const MAX_PRODUCTION_ADMISSION_WORK: usize = 16_384;
pub(in crate::window) const MAX_TACTICAL_CONDITION_WORK: usize = 16_384;

mod actions;
mod canvas;
mod casters;
mod panel_availability;
pub(super) mod rail;
mod target;
#[cfg(test)]
use casters::house_casters;
use casters::{entity_factory_focus, panel_casters};
pub use target::WaitingTarget;
pub(crate) use target::{Feedback, target_outcome};
pub(super) use target::{has_target_input, waiting_target_live};

pub struct WindowSidebar {
    sidebar: Sidebar,
    minimap_enabled: bool,
    pub layout: Option<SidebarLayout>,
    pub preview: Option<EntityId>,
    feedback: Option<(u64, Feedback)>,
    cache: Option<SidebarCache>,
    canvas_grids: BTreeMap<crate::ui_canvas::NodeId, canvas::GridState>,
    canvas_snapshot: Option<canvas::CanvasSnapshot>,
    rail: rail::RailControls,
    presented_panels: Option<panel_availability::PresentedPanels>,
}

struct SidebarCache {
    frame: u64,
    viewport: [u32; 2],
    selection: BTreeSet<Handle>,
    preview: Option<EntityId>,
    feedback: Option<(u64, Feedback)>,
}

impl WindowSidebar {
    fn ready_blueprints(
        &self,
        host: &SessionHost,
        frame: &RenderFramePacket,
    ) -> Vec<(AbilityId, Handle, Option<AbilityId>)> {
        let mut pending_by_template = BTreeMap::<u32, Vec<Handle>>::new();
        for entity in &frame.entities {
            if entity.identity.controlled_by(LOCAL_HOUSE.0) && entity.blueprint_pending {
                pending_by_template
                    .entry(entity.template_id)
                    .or_default()
                    .push(entity.handle);
            }
        }
        for entities in pending_by_template.values_mut() {
            entities.sort_unstable();
        }
        let mut ready = Vec::new();
        let mut placement_budget = MAX_TACTICAL_CONDITION_WORK;
        for (ability, template) in self.sidebar.production_outputs() {
            let Some((button, placement)) = self.sidebar.placement_for(template as usize) else {
                continue;
            };
            for &entity in pending_by_template.get(&template).into_iter().flatten() {
                let Some(id) = EntityId::from_wire(entity.0) else {
                    continue;
                };
                let allowed = host
                    .sim()
                    .observe_ui_button(
                        LOCAL_HOUSE,
                        UiButtonContext::Entity(id),
                        button,
                        &mut placement_budget,
                    )
                    .is_ok_and(|view| view.visible && view.enabled);
                let idle = placement.is_none_or(|placement| {
                    host.sim()
                        .observe_ability_admission(
                            LOCAL_HOUSE,
                            id,
                            placement,
                            &mut placement_budget,
                        )
                        .unwrap_or(false)
                });
                if allowed && idle {
                    ready.push((ability, entity, placement));
                    break;
                }
            }
        }
        ready
    }
    pub fn hud_layout(&self, screen: [u32; 2]) -> crate::sidebar::hud_layout::HudLayout {
        crate::sidebar::hud_layout::HudLayout::new(
            screen,
            self.sidebar.width(screen) as u32,
            self.minimap_enabled,
            true,
        )
    }
    pub(super) fn product_labels(&self) -> impl Iterator<Item = (u32, &str)> {
        self.sidebar.product_labels()
    }

    pub fn font_path(&self) -> Option<&std::path::Path> {
        self.sidebar.font_path()
    }
    pub fn has_cameos(&self) -> bool {
        self.sidebar.has_cameos()
    }

    pub fn load_cameos(&mut self, source: &impl engine_assets::ArchiveSource) {
        self.sidebar.load_cameos(source);
        self.layout = None;
        self.cache = None;
    }
    #[cfg(test)]
    pub fn load(path: &Path, host: &SessionHost) -> Result<Self, Box<dyn Error>> {
        let text = crate::ini::read_bundle(path, MAX_LAYOUT_BYTES)?;
        Ok(Self::compile(
            &path.to_string_lossy(),
            &text,
            host.rules(),
            host.symbols(),
            None,
        )?)
    }

    #[cfg(test)]
    pub fn compile(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        previous: Option<&Self>,
    ) -> Result<Self, SidebarError> {
        Self::compile_with_strings(
            source,
            text,
            rules,
            symbols,
            previous,
            &crate::sidebar::StringTable::default(),
        )
    }

    pub fn compile_with_strings(
        source: &str,
        text: &str,
        rules: &Rules,
        symbols: &Symbols,
        previous: Option<&Self>,
        strings: &crate::sidebar::StringTable,
    ) -> Result<Self, SidebarError> {
        let config = SidebarConfig::compile_with_strings(source, text, rules, symbols, strings)?;
        let sidebar = match previous {
            Some(previous) => previous.sidebar.reconfigured(config),
            None => Sidebar::new(config),
        };
        Ok(Self {
            sidebar,
            minimap_enabled: previous.is_some_and(|state| state.minimap_enabled),
            layout: None,
            preview: previous.and_then(|state| state.preview),
            feedback: previous.and_then(|state| state.feedback),
            cache: None,
            canvas_grids: BTreeMap::new(),
            canvas_snapshot: None,
            rail: rail::RailControls::default(),
            presented_panels: None,
        })
    }

    pub(super) fn text<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.sidebar.text(key, fallback)
    }

    #[cfg(test)]
    pub fn refresh(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
        self.refresh_inner(host, frame, selection, viewport, true)
    }

    pub fn refresh_canvas(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
    ) -> Result<(), Box<dyn Error>> {
        self.refresh_inner(host, frame, selection, viewport, false)
    }

    fn refresh_inner(
        &mut self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        selection: &BTreeSet<Handle>,
        viewport: [u32; 2],
        legacy_layout: bool,
    ) -> Result<(), Box<dyn Error>> {
        if legacy_layout && self.minimap_enabled {
            let top = self
                .hud_layout(viewport)
                .radar_outer
                .map_or(0.0, |area| area[3] + 4.0);
            self.sidebar.set_top_inset(top);
        }
        let canvas_observation_current = !legacy_layout
            && self.canvas_observation_cached(frame.frame, selection, self.sidebar.active_panel());
        if canvas_observation_current
            || (legacy_layout
                && self.layout.is_some()
                && self.cache.as_ref().is_some_and(|cache| {
                    cache.frame == frame.frame
                        && cache.viewport == viewport
                        && cache.selection == *selection
                        && cache.preview == self.preview
                        && cache.feedback == self.feedback
                }))
        {
            return Ok(());
        }
        let mut owned_selection = selection
            .iter()
            .filter_map(|entity| EntityId::from_wire(entity.0))
            .filter(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE));
        let ready_blueprint = frame
            .entities
            .iter()
            .filter(|entity| {
                entity.identity.controlled_by(LOCAL_HOUSE.0) && entity.blueprint_pending
            })
            .map(|entity| entity.handle)
            .min()
            .and_then(|handle| EntityId::from_wire(handle.0));
        let blueprint_page = self.sidebar.uses_blueprint_as_default_focus();
        let production_abilities = self.sidebar.entity_production_abilities();
        let focus = if blueprint_page {
            owned_selection
                .find(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
                .or(ready_blueprint)
        } else {
            let suitable = owned_selection.find(|&entity| {
                production_abilities.is_empty()
                    || host
                        .sim()
                        .template(entity)
                        .and_then(|template| host.rules().templates().get(template.0 as usize))
                        .is_some_and(|template| {
                            template
                                .abilities
                                .iter()
                                .any(|id| production_abilities.contains(id))
                        })
            });
            suitable.or_else(|| entity_factory_focus(host, frame, &production_abilities))
        };
        self.preview = self.preview.filter(|&id| {
            host.sim().is_blueprint_pending(id) == Some(true)
                && host.sim().owner(id) == Some(LOCAL_HOUSE)
        });
        let ready = self.ready_blueprints(host, frame);
        self.sidebar.set_ready_blueprints(ready);
        let mut denied = std::collections::BTreeMap::new();
        let candidates = panel_casters(
            host,
            frame,
            &self.sidebar.house_abilities(),
            self.sidebar
                .selection_rules()
                .preferred_producer
                .as_ref()
                .map(|p| p.0),
            focus,
            &production_abilities,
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
        let request = self.sidebar.ui_request(LOCAL_HOUSE, &selected, focus)?;
        let packet = match host.ui_snapshot(&request).and_then(|packet| {
            if legacy_layout {
                let mut budget = MAX_TACTICAL_CONDITION_WORK;
                self.sidebar.refresh_quotes(host, &packet, &mut budget)?;
            }
            Ok(packet)
        }) {
            Ok(packet) => packet,
            Err(UiObservationError::BudgetExceeded) => {
                if legacy_layout {
                    self.set_unavailable(host, viewport);
                }
                self.cache_canvas_observation(
                    frame.frame,
                    selection,
                    self.sidebar.active_panel(),
                    None,
                );
                self.cache_refresh(frame.frame, viewport, selection);
                return Ok(());
            }
            Err(error) => {
                return Err(io::Error::other(format!("sidebar observation: {error:?}")).into());
            }
        };
        let pending = focus
            .filter(|&entity| host.sim().is_blueprint_pending(entity) == Some(true))
            .map(|entity| Handle(entity.to_wire()));
        if legacy_layout {
            let status = self.status(frame.frame, blueprint_page, ready_blueprint.is_some(), None);
            self.layout = Some(self.sidebar.layout_with_hints(
                &packet,
                viewport,
                &candidates,
                pending.as_slice(),
                &denied,
                status,
            ));
        }
        let observation = canvas::GridObservation {
            panel: self.sidebar.active_panel(),
            request,
            packet,
            focus,
            candidates,
            denied,
            pending: pending.as_slice().to_vec(),
            blueprint_ready: ready_blueprint.is_some(),
        };
        self.cache_canvas_observation(frame.frame, selection, observation.panel, Some(observation));
        self.cache_refresh(frame.frame, viewport, selection);
        Ok(())
    }

    fn cache_refresh(&mut self, frame: u64, viewport: [u32; 2], selection: &BTreeSet<Handle>) {
        self.cache = Some(SidebarCache {
            frame,
            viewport,
            selection: selection.clone(),
            preview: self.preview,
            feedback: self.feedback,
        });
    }

    #[cfg(test)]
    pub fn contains(&self, viewport: [u32; 2], point: [f32; 2]) -> bool {
        self.sidebar.contains(viewport, point)
    }

    pub fn enable_minimap(&mut self) {
        self.minimap_enabled = true;
        self.layout = None;
    }

    fn set_unavailable(&mut self, host: &SessionHost, viewport: [u32; 2]) {
        self.layout = Some(
            self.sidebar
                .unavailable_layout(viewport, host.sim().frame()),
        );
    }

    pub(crate) fn has_tool_target(
        &self,
        host: &SessionHost,
        frame: &RenderFramePacket,
        role: TacticalAbility,
    ) -> bool {
        self.preview.is_none()
            && frame.entities.iter().any(|e| {
                e.identity.controlled_by(LOCAL_HOUSE.0)
                    && !e.blueprint_pending
                    && self
                        .sidebar
                        .mounted_tactical_bindings(e.template_id as usize, role)
                        .next()
                        .is_some()
                    && EntityId::from_wire(e.handle.0)
                        .is_some_and(|id| self.can_tactical_ability(host, id, role))
            })
    }

    pub(crate) fn tool(&self, name: crate::sidebar::ToolName) -> Option<(AbilityId, &str)> {
        self.sidebar.tool(name)
    }

    pub(crate) fn panel_id(&self, name: &str) -> Option<crate::sidebar::UiPanelId> {
        self.sidebar.panel_id(name)
    }

    /// Select a configured tactical page. Unknown roles leave the page unchanged.
    pub fn select_tactical_tab(&mut self, tab: TacticalTab) -> bool {
        let previous = self.sidebar.active_panel();
        if !self.sidebar.select_tactical_tab(tab) {
            return false;
        }
        self.layout = None;
        self.preview = None;
        if self.sidebar.active_panel() != previous {
            self.reset_active_grid_scrolls();
            self.cache = None;
            self.invalidate_canvas();
        }
        true
    }

    /// Resolve an entity-specific action using the same rule observations as the sidebar.
    /// Ambiguous simultaneously available mappings fail closed.
    pub fn tactical_ability(
        &mut self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> Option<Command> {
        let ability = self.available_tactical_ability(host, entity, role)?;
        self.ability_request(host, entity, ability)
    }

    pub(crate) fn mounts_tactical_ability(
        &self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> bool {
        host.sim().owner(entity) == Some(LOCAL_HOUSE)
            && host.sim().template(entity).is_some_and(|id| {
                self.sidebar
                    .mounted_tactical_bindings(id.0 as usize, role)
                    .next()
                    .is_some()
            })
    }

    pub fn can_tactical_ability(
        &self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> bool {
        self.available_tactical_ability(host, entity, role)
            .is_some()
    }

    pub(crate) fn available_tactical_ability(
        &self,
        host: &SessionHost,
        entity: EntityId,
        role: TacticalAbility,
    ) -> Option<AbilityId> {
        if host.sim().owner(entity) != Some(LOCAL_HOUSE) || host.sim().position(entity).is_none() {
            return None;
        }
        let template = host.sim().template(entity)?;

        let mut condition_budget = MAX_TACTICAL_CONDITION_WORK;
        let mut production_budget = MAX_PRODUCTION_ADMISSION_WORK;
        let mut found = None;
        for (button, ability) in self
            .sidebar
            .mounted_tactical_bindings(template.0 as usize, role)
        {
            let view = host
                .sim()
                .observe_ui_button(
                    LOCAL_HOUSE,
                    UiButtonContext::Entity(entity),
                    button,
                    &mut condition_budget,
                )
                .ok()?;
            if !view.visible || !view.enabled {
                continue;
            }
            let ready = host
                .sim()
                .observe_ability_admission(LOCAL_HOUSE, entity, ability, &mut production_budget)
                .ok()?;
            if ready {
                if found.is_some_and(|existing| existing != ability) {
                    return None;
                }
                found = Some(ability);
            }
        }
        found
    }

    pub fn footprint(
        &self,
        host: &SessionHost,
        terrain: &TerrainIndex,
        anchor: Option<(i32, i32)>,
    ) -> Vec<PreviewCell> {
        let preview = self.preview.zip(anchor).and_then(|(entity, (x, y))| {
            host.sim()
                .preview_blueprint_at(LOCAL_HOUSE, entity, CellCoord { x, y })
                .ok()
        });
        let Some(preview) = preview else {
            return Vec::new();
        };
        preview
            .cells
            .into_iter()
            .map(|cell| PreviewCell {
                x: cell.cell.x,
                y: cell.cell.y,
                height: terrain.height(cell.cell.x, cell.cell.y),
                valid: cell.available,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
