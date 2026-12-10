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
    for next in node.children.iter().copied() {
        length = length.max(1 + visit(next, config, marks, longest, depth + 1, source, locations)?);
    }
    marks[index] = 2;
    longest[index] = length;
    Ok(length)
}

fn placement_visit(
    id: NodeId,
    config: &CanvasConfig,
    parents: &[Option<NodeId>],
    marks: &mut [u8],
    stack: &mut Vec<NodeId>,
    source: &str,
    lines: (&[(String, usize)], &[usize]),
) -> Result<(), IniError> {
    let (locations, after_grid_lines) = lines;
    let index = id.0 as usize;
    if marks[index] == 2 {
        return Ok(());
    }
    if marks[index] == 1 {
        let start = stack.iter().position(|node| *node == id).unwrap_or(0);
        let cycle = &stack[start..];
        let culprit = cycle
            .iter()
            .copied()
            .find(|node| {
                config.nodes[node.0 as usize]
                    .geometry
                    .after_grid
                    .is_some_and(|target| cycle.contains(&target))
            })
            .unwrap_or(id);
        let names = cycle
            .iter()
            .map(|node| {
                let i = node.0 as usize;
                let line = if config.nodes[i].geometry.after_grid.is_some() {
                    after_grid_lines[i]
                } else {
                    locations[i].1
                };
                format!("{}:{}", config.nodes[i].name, line)
            })
            .collect::<Vec<_>>()
            .join(" -> ");
        return Err(fail(
            source,
            &locations[culprit.0 as usize].0,
            after_grid_lines[culprit.0 as usize],
            format!("placement dependency cycle: {names}"),
        ));
    }
    if stack.len() >= MAX_DEPTH {
        return Err(fail(
            source,
            &locations[index].0,
            locations[index].1,
            "canvas depth limit exceeded",
        ));
    }
    marks[index] = 1;
    stack.push(id);
    for prerequisite in parents[index]
        .into_iter()
        .chain(config.nodes[index].geometry.after_grid)
    {
        placement_visit(prerequisite, config, parents, marks, stack, source, lines)?;
    }
    stack.pop();
    marks[index] = 2;
    Ok(())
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
    after_grid_lines: &[usize],
    layout_locations: &BTreeMap<String, usize>,
) -> Result<(), IniError> {
    for (index, node) in config.nodes.iter().enumerate() {
        let (section, line) = &locations[index];
        if node.geometry.after_grid_reserve.is_some() && node.geometry.after_grid.is_none() {
            return Err(fail(
                source,
                section,
                *line,
                "AfterGridReserve requires AfterGrid",
            ));
        }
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
        if let Widget::CounterBar(bar) = &node.widget
            && bar
                .end_at_grid
                .is_some_and(|grid| !target_type(grid, false, config))
        {
            return Err(fail(
                source,
                section,
                *line,
                "EndAtGrid must reference SlotGrid",
            ));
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
        let mut parents = vec![None; config.nodes.len()];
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
            for child in &config.nodes[index].children {
                parents[child.0 as usize] = Some(id);
                work.push(*child);
            }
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
                Widget::CounterBar(bar) => bar.end_at_grid,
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
        let mut placement_marks = vec![0; config.nodes.len()];
        for (index, _) in config.nodes.iter().enumerate().filter(|(i, _)| seen[*i]) {
            placement_visit(
                NodeId(index as u32),
                config,
                &parents,
                &mut placement_marks,
                &mut Vec::new(),
                source,
                (locations, after_grid_lines),
            )?;
        }
    }
    Ok(())
}
