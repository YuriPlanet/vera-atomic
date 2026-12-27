// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve declarative tool references against the staged sidebar on both
//! initial launch and hot reload.
use super::{ConfigFiles, Hotkeys, WindowSidebar, controls, io};

impl ConfigFiles {
    pub fn validate_tools(
        &self,
        hotkeys: &Hotkeys,
        canvas: &crate::ui_canvas::CanvasConfig,
        sidebar: Option<&WindowSidebar>,
    ) -> io::Result<()> {
        use crate::ui_canvas::{Action as UiAction, Widget};
        let check = |tool| {
            sidebar
                .and_then(|s| s.tool(tool))
                .map(|_| ())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Tool.{} requires a PickSelf sidebar button", tool.as_str()),
                    )
                })
        };
        let check_selector = |name| {
            sidebar
                .and_then(|s| s.model().selection_rules().selector(name))
                .map(|_| ())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Select.{} requires a [Selection] predicate", name.as_str()),
                    )
                })
        };
        for name in hotkeys.selectors() {
            check_selector(name)?;
        }
        for (tool, _) in hotkeys.tools() {
            check(tool)?;
        }
        // The built-in fallback is shared with scenarios without a sidebar.
        if self.ui_layout.is_some() {
            for node in &canvas.nodes {
                if let Widget::Button(button) = &node.widget
                    && let UiAction::CommandAction(name) = &button.action
                    && (name.starts_with("Tool.") || name.starts_with("Select."))
                {
                    match controls::action_named(name) {
                        Some(controls::Action::Tool(tool)) => check(tool)?,
                        Some(controls::Action::Select(name)) => check_selector(name)?,
                        _ => {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                format!("Invalid sidebar command {name}"),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
