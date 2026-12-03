// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::values::fail;
use crate::ini::IniError;
use crate::ui_canvas::{Action, CanvasConfig, Dock, NodeId, NodeKind, RegionRole, Widget};
use std::collections::BTreeMap;

const MAX_DEPTH: usize = 32;

fn visit(
    id: NodeId,
    config: &CanvasConfig,
    marks: &mut [u8],
    longest: &mut [usize],
    depth: usize,
    source: &str,
    locations: &[(String, usize)],
) -> Result<usize, IniError> {
    let index = id.0 as usize;
    let (section, line) = &locations[index];
    if depth > MAX_DEPTH {
        return Err(fail(source, section, *line, "canvas depth limit exceeded"));
    }
    if marks[index] == 1 {
        return Err(fail(source, section, *line, "canvas dependency cycle"));
    }
    if marks[index] == 2 {
        if depth + longest[index] - 1 > MAX_DEPTH {
            return Err(fail(source, section, *line, "canvas depth limit exceeded"));
        }
        return Ok(longest[index]);
    }
    marks[index] = 1;
    let node = &config.nodes[index];
    let mut length = 1;
    for next in node
        .children
        .iter()
        .copied()
        .chain(node.geometry.after_grid)
    {
        length = length.max(1 + visit(next, config, marks, longest, depth + 1, source, locations)?);
    }
    marks[index] = 2;
    longest[index] = length;
    Ok(length)
}

fn target_type(id: NodeId, overlay: bool, config: &CanvasConfig) -> bool {
    match &config.nodes[id.0 as usize].widget {
        Widget::Overlay(_) => overlay,
        Widget::SlotGrid(_) => !overlay,
        _ => false,
    }
}

pub(super) fn run(
    config: &CanvasConfig,
    source: &str,
    locations: &[(String, usize)],
    layout_locations: &BTreeMap<String, usize>,
) -> Result<(), IniError> {
    for (index, node) in config.nodes.iter().enumerate() {
        let (section, line) = &locations[index];
        if let Some(grid) = node.geometry.after_grid {
            if node.geometry.dock != Dock::None {
                return Err(fail(source, section, *line, "AfterGrid cannot use Dock"));
            }
            if !target_type(grid, false, config) {
                return Err(fail(
                    source,
                    section,
                    *line,
                    "AfterGrid must reference SlotGrid",
                ));
            }
        }
        if let Widget::Button(button) = &node.widget {
            let valid = match &button.action {
                Action::ToggleOverlay(id) => target_type(*id, true, config),
                Action::ScrollSlotGrid { grid, .. } => target_type(*grid, false, config),
                _ => true,
            };
            if !valid {
                return Err(fail(
                    source,
                    section,
                    *line,
                    "Action references wrong node type",
                ));
            }
        }
    }
    let mut marks = vec![0u8; config.nodes.len()];
    let mut longest = vec![0usize; config.nodes.len()];
    for index in 0..config.nodes.len() {
        visit(
            NodeId(index as u32),
            config,
            &mut marks,
            &mut longest,
            1,
            source,
            locations,
        )?;
    }
    for (name, layout) in &config.layouts {
        let mut seen = vec![false; config.nodes.len()];
        let mut work = layout.roots.clone();
        while let Some(id) = work.pop() {
            let index = id.0 as usize;
            if seen[index] {
                return Err(fail(
                    source,
                    &format!("UiLayout:{name}"),
                    layout_locations[name],
                    "node has multiple parents or duplicate root",
                ));
            }
            seen[index] = true;
            work.extend(config.nodes[index].children.iter().copied());
        }
        if config
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, node)| seen[*i] && node.kind == NodeKind::Region(RegionRole::Tactical))
            .count()
            > 1
        {
            return Err(fail(
                source,
                &format!("UiLayout:{name}"),
                layout_locations[name],
                "multiple tactical regions",
            ));
        }
        for (index, node) in config.nodes.iter().enumerate().filter(|(i, _)| seen[*i]) {
            let (section, line) = &locations[index];
            let action_target = match &node.widget {
                Widget::Button(button) => match &button.action {
                    Action::ToggleOverlay(id) => Some(*id),
                    Action::ScrollSlotGrid { grid, .. } => Some(*grid),
                    _ => None,
                },
                _ => None,
            };
            if node
                .geometry
                .after_grid
                .into_iter()
                .chain(action_target)
                .any(|id| !seen[id.0 as usize])
            {
                return Err(fail(
                    source,
                    section,
                    *line,
                    format!("referenced node is absent from layout {name}"),
                ));
            }
        }
    }
    Ok(())
}
