// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate canvas references that require actual rules and sidebar membership.
use super::{Action, BarValue, CanvasConfig, Node, PanelRef, TextValue, Widget};
use crate::ini::{IniError, diagnostic};
use crate::sidebar::PanelInfo;
use engine_schema::{CounterId, Rules, Scope};

impl CanvasConfig {
    pub fn validate_sidebar(
        &self,
        rules: &Rules,
        sidebar: Option<&crate::sidebar::Sidebar>,
    ) -> Result<(), IniError> {
        let panels = sidebar.map(|s| s.panel_info());
        self.validate_context(rules, panels.as_deref())?;
        for node in &self.nodes {
            let Widget::SlotGrid(grid) = &node.widget else {
                continue;
            };
            let (Some(rail), PanelRef::Named(name), Some(sidebar)) =
                (&grid.rail, &grid.panel, sidebar)
            else {
                continue;
            };
            let Some(panel) = sidebar.panel_id(name) else {
                continue;
            };
            for (button, entry) in &rail.entries {
                let ability = sidebar
                    .canvas_button_ability(panel, *button)
                    .and_then(|id| rules.abilities.get(id.0 as usize))
                    .ok_or_else(|| {
                        self.context_error(
                            node,
                            "Rail.Button",
                            "the specified panel must contain that ability button",
                        )
                    })?;
                if let Some(ordinal) = entry.timer
                    && ability
                        .observable_reset(&rules.cast_steps, ordinal)
                        .is_none()
                {
                    return Err(self.context_error(
                        node,
                        "Rail.Button",
                        "the ability has no matching owner/caster reset clock",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn validate_context(
        &self,
        rules: &Rules,
        sidebar_panels: Option<&[PanelInfo]>,
    ) -> Result<(), IniError> {
        for node in &self.nodes {
            let counter = |id: Option<CounterId>, key: &str| -> Result<(), IniError> {
                if id.is_some_and(|id| {
                    rules
                        .counters()
                        .get(id.0 as usize)
                        .is_none_or(|counter| counter.scope != Scope::House)
                }) {
                    return Err(self.context_error(node, key, "counter must use House scope"));
                }
                Ok(())
            };
            let panel = |name: &str, key: &str| -> Result<(), IniError> {
                if !node.optional
                    && sidebar_panels
                        .is_none_or(|panels| !panels.iter().any(|panel| panel.name == name))
                {
                    return Err(self.context_error(
                        node,
                        key,
                        "panel is not available in the loaded sidebar",
                    ));
                }
                Ok(())
            };
            match &node.widget {
                Widget::CounterText(text) => {
                    if let TextValue::Counter(id) = &text.value {
                        counter(id.id, "Value")?;
                    }
                    if let Some(offline) = &text.offline {
                        counter(offline.flag.id, "OfflineCounter")?;
                    }
                    if let Some(id) = &text.compare {
                        counter(id.id, "Compare")?;
                    }
                }
                Widget::CounterBar(bar) => match &bar.value {
                    BarValue::SupplyDemand {
                        supply,
                        demand,
                        offline,
                    } => {
                        if let Some(flag) = offline {
                            counter(flag.id, "OfflineCounter")?;
                        }
                        counter(supply.id, "Supply")?;
                        counter(demand.id, "Demand")?;
                    }
                    BarValue::CounterMax { counter: id, .. } => counter(id.id, "Counter")?,
                },
                Widget::SidebarReadout(readout) if sidebar_panels.is_none() => {
                    for (id, key) in [
                        (&readout.money, "FallbackMoney"),
                        (&readout.supply, "FallbackSupply"),
                        (&readout.demand, "FallbackDemand"),
                    ] {
                        if let Some(id) = id {
                            counter(id.id, key)?;
                        }
                    }
                }
                Widget::SlotGrid(grid) => {
                    if let PanelRef::Named(id) = &grid.panel {
                        panel(id, "Panel")?;
                    }
                }
                Widget::Button(button) => {
                    if button.dispatch_count.is_some()
                        && let Action::RequestAbility(reference) = &button.action
                        && let Some(id) = reference.id
                        && rules
                            .abilities
                            .get(id.0 as usize)
                            .is_none_or(|ability| ability.activation.dispatch.is_none())
                    {
                        return Err(self.context_error(
                            node,
                            "DispatchCount",
                            "ability must declare Dispatch",
                        ));
                    }
                    if let Action::SwitchPanel(id) = &button.action {
                        panel(id, "Action")?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn context_error(&self, node: &Node, key: &str, message: &str) -> IniError {
        let location = self.location(node.id);
        diagnostic(
            &self.source,
            location.map_or("", |location| location.section.as_str()),
            location.map_or(0, |location| {
                location.fields.get(key).copied().unwrap_or(location.line)
            }),
            message,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;

    #[test]
    fn fallback_counter_scope_only_matters_without_sidebar() {
        let compiled = compile_ini(
            "rules.ini",
            "[Counter:Money]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n",
        )
        .unwrap();
        let text = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Readout\n[UiWidget:Readout]\nType=SidebarReadout\nFallbackMoney=Money\nW=100\nH=50\n";
        let config = CanvasConfig::compile("fallback.ini", text, &compiled.symbols).unwrap();
        assert!(config.validate_context(&compiled.rules, Some(&[])).is_ok());
        let error = config.validate_context(&compiled.rules, None).unwrap_err();
        assert_eq!(error.source, "fallback.ini");
        assert_eq!(error.section, "UiWidget:Readout");
        assert_eq!(error.line, 7);
    }

    #[test]
    fn named_panel_requires_loaded_membership_and_reports_field() {
        let compiled = compile_ini("rules.ini", "").unwrap();
        let text = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Grid\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Known\nCellSize=20,20\nW=40\nH=40\n";
        let config = CanvasConfig::compile("panel.ini", text, &compiled.symbols).unwrap();
        let error = config
            .validate_context(&compiled.rules, Some(&[]))
            .unwrap_err();
        assert_eq!(error.section, "UiWidget:Grid");
        assert_eq!(error.line, 7);
        let Widget::SlotGrid(grid) = &config.nodes[0].widget else {
            panic!("expected grid")
        };
        let PanelRef::Named(panel) = &grid.panel else {
            panic!("expected named panel")
        };
        assert!(
            config
                .validate_context(
                    &compiled.rules,
                    Some(&[PanelInfo {
                        id: crate::sidebar::UiPanelId(0),
                        name: panel.clone(),
                        label: String::new(),
                        context: crate::sidebar::PanelContext::House,
                        tactical_tab: None,
                        require_items: false,
                    }])
                )
                .is_ok()
        );
    }
}
