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
        for (tool, _) in hotkeys.tools() {
            check(tool)?;
        }
        // The built-in fallback is shared with scenarios without a sidebar.
        if self.ui_layout.is_some() {
            for node in &canvas.nodes {
                if let Widget::Button(button) = &node.widget
                    && let UiAction::CommandAction(name) = &button.action
                    && name.starts_with("Tool.")
                {
                    let Some(controls::Action::Tool(tool)) = controls::action_named(name) else {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("Invalid tool command {name}"),
                        ));
                    };
                    check(tool)?;
                }
            }
        }
        Ok(())
    }
}
