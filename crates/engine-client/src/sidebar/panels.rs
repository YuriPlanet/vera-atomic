// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Panel-scoped read-only observations for independent canvas grids.
use super::{PanelContext, Sidebar, SidebarError, TacticalTab, UiPanelId, config};
use crate::session::ui::UiRequest;
use engine_schema::AbilityId;
use engine_sim::{EntityId, HouseId, UiButtonContext};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PanelInfo {
    pub id: UiPanelId,
    pub name: String,
    pub label: String,
    pub context: PanelContext,
    pub tactical_tab: Option<TacticalTab>,
    pub require_items: bool,
}

impl Sidebar {
    pub fn panel_contains_button(
        &self,
        panel: UiPanelId,
        button: engine_schema::UiButtonId,
    ) -> bool {
        self.panel_index(panel).is_some_and(|panel| {
            self.config
                .buttons
                .iter()
                .any(|entry| entry.panel == panel && entry.rule_button == button)
        })
    }

    pub fn canvas_button_output(
        &self,
        panel: UiPanelId,
        button: engine_schema::UiButtonId,
    ) -> Option<u32> {
        let panel = self.panel_index(panel)?;
        self.config
            .buttons
            .iter()
            .find(|entry| entry.panel == panel && entry.rule_button == button)?
            .output
    }
    pub fn canvas_button_ability(
        &self,
        panel: UiPanelId,
        button: engine_schema::UiButtonId,
    ) -> Option<AbilityId> {
        let panel = self.panel_index(panel)?;
        self.config
            .buttons
            .iter()
            .find(|entry| entry.panel == panel && entry.rule_button == button)?
            .ability()
    }
    pub(super) fn panel_index(&self, id: UiPanelId) -> Option<usize> {
        self.config.panels.iter().position(|panel| panel.id == id)
    }
    pub fn panel_id(&self, name: &str) -> Option<UiPanelId> {
        self.config
            .panels
            .iter()
            .find(|panel| panel.name == name)
            .map(|panel| panel.id)
    }

    /// Whether this sidebar actually contains the configured panel.
    pub fn has_panel(&self, id: UiPanelId) -> bool {
        self.panel_index(id).is_some()
    }
    #[cfg(feature = "window")]
    pub(crate) fn panel_has_buttons(&self, id: UiPanelId) -> bool {
        self.panel_index(id).is_some_and(|index| {
            self.config
                .buttons
                .iter()
                .any(|button| button.panel == index)
        })
    }
    #[cfg(feature = "window")]
    pub(crate) fn panel_ready(&self, id: UiPanelId) -> bool {
        if self.ready.is_empty() {
            return false;
        }
        let Some(index) = self.panel_index(id) else {
            return false;
        };
        self.config
            .buttons
            .iter()
            .filter(|b| b.panel == index && b.output.is_some())
            .filter_map(|b| b.ability())
            .any(|a| self.ready.iter().any(|(ability, _, _)| *ability == a))
    }

    pub fn panel_info(&self) -> Vec<PanelInfo> {
        self.config
            .panels
            .iter()
            .map(|panel| PanelInfo {
                id: panel.id,
                name: panel.name.clone(),
                label: panel.label.clone(),
                context: panel.context,
                tactical_tab: panel.tactical_tab,
                require_items: panel.require_items,
            })
            .collect()
    }
    pub fn active_panel(&self) -> UiPanelId {
        self.config.panels[self.active].id
    }
    /// Switch any authored panel, including ones without a tactical role.
    pub fn set_active_panel(&mut self, id: UiPanelId) -> bool {
        let Some(index) = self.panel_index(id) else {
            return false;
        };
        if self.active != index {
            self.active = index;
            self.scroll_rows = 0;
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    pub fn ui_request_for(
        &self,
        id: UiPanelId,
        observer: HouseId,
        selection: &[EntityId],
        focus: Option<EntityId>,
    ) -> Result<UiRequest, SidebarError> {
        if selection.len() > 256 {
            return Err(config::runtime_error(
                "selection exceeds UI observation limit",
            ));
        }
        if focus.is_some_and(|id| !selection.contains(&id)) {
            return Err(config::runtime_error("focused entity is not selected"));
        }
        let index = self
            .panel_index(id)
            .ok_or_else(|| config::runtime_error("unknown sidebar panel"))?;
        let panel = &self.config.panels[index];
        let button_context = match (panel.context, focus) {
            (PanelContext::Entity, Some(entity)) => UiButtonContext::Entity(entity),
            _ => UiButtonContext::House,
        };
        let buttons = if panel.context == PanelContext::Entity && focus.is_none() {
            Vec::new()
        } else {
            self.config
                .buttons
                .iter()
                .filter(|button| button.panel == index)
                .map(|button| button.rule_button)
                .collect()
        };
        let mut house_managers: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == index)
            .filter_map(|button| button.house_manager())
            .collect();
        house_managers.sort_unstable();
        house_managers.dedup();
        let mut house_counters: Vec<_> = self
            .config
            .resources
            .iter()
            .map(|resource| resource.counter)
            .collect();
        if let Some(meter) = self.config.power_meter {
            house_counters.extend([meter.supply, meter.demand]);
            house_counters.extend(meter.offline);
        }
        house_counters.sort_unstable();
        house_counters.dedup();
        let statuses = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == index)
            .filter_map(|button| button.timer_status)
            .collect();
        Ok(UiRequest {
            observer,
            selection: selection.to_vec(),
            house_counters,
            house_managers,
            button_context,
            buttons,
            statuses,
            condition_budget: 16_384,
            binding_budget: 65_536,
            operation_budget: 16_384,
        })
    }
    pub fn house_abilities_for(&self, id: UiPanelId) -> Vec<AbilityId> {
        let Some(index) = self.panel_index(id) else {
            return Vec::new();
        };
        if self.config.panels[index].context != PanelContext::House {
            return Vec::new();
        }
        let mut result: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == index)
            .filter_map(|button| button.ability())
            .collect();
        result.sort_unstable();
        result.dedup();
        result
    }
    pub fn entity_production_abilities_for(&self, id: UiPanelId) -> Vec<AbilityId> {
        let Some(index) = self.panel_index(id) else {
            return Vec::new();
        };
        if self.config.panels[index].context != PanelContext::Entity {
            return Vec::new();
        }
        let mut result: Vec<_> = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == index && button.manager.is_some())
            .filter_map(|button| button.ability())
            .collect();
        result.sort_unstable();
        result.dedup();
        result
    }
    pub fn uses_blueprint_focus_for(&self, id: UiPanelId) -> bool {
        let Some(index) = self.panel_index(id) else {
            return false;
        };
        let mut buttons = self
            .config
            .buttons
            .iter()
            .filter(|button| button.panel == index);
        buttons.next().is_some_and(|first| {
            matches!(first.action, config::Action::PreviewBlueprint(_))
                && buttons
                    .all(|button| matches!(button.action, config::Action::PreviewBlueprint(_)))
        })
    }
}
