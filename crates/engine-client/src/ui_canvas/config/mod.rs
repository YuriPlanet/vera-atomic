// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict, bounded parsing for presentation-only INI layouts.
mod display;
mod fonts;
mod geometry;
mod images;
mod rail;
#[cfg(test)]
mod tests;
mod text;
mod validate;
mod values;
mod variants;
mod widgets;

use self::values::*;
use crate::ini::{self, Fields, IniError, Section};
use crate::ui_canvas::*;
use engine_schema::Symbols;
use std::collections::BTreeMap;

const MAX_BYTES: usize = 1024 * 1024;
const MAX_NODES: usize = 1024;
const MAX_IMAGES: usize = 512;
const MAX_LAYOUTS: usize = 64;
const MAX_SECTIONS: usize = MAX_NODES + MAX_IMAGES + MAX_LAYOUTS + 1;
const MAX_EDGES: usize = 4096;

fn name<'a>(section: &'a Section, prefix: &str, source: &str) -> Result<&'a str, IniError> {
    let name = section.name.strip_prefix(prefix).unwrap_or("");
    if name.is_empty()
        || name.len() > 128
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, ',' | '(' | ')'))
    {
        return Err(fail(source, &section.name, section.line, "invalid name"));
    }
    Ok(name)
}
fn node_section(section: &str) -> Option<&str> {
    ["UiRegion:", "UiContainer:", "UiWidget:"]
        .into_iter()
        .find(|prefix| section.starts_with(prefix))
}
fn lookup(
    names: &BTreeMap<String, NodeId>,
    name: &str,
    source: &str,
    section: &str,
    line: usize,
) -> Result<NodeId, IniError> {
    names
        .get(name)
        .copied()
        .ok_or_else(|| fail(source, section, line, format!("unknown node {name}")))
}

impl CanvasConfig {
    pub fn compile(source: &str, text: &str, symbols: &Symbols) -> Result<Self, IniError> {
        if text.len() > MAX_BYTES {
            return Err(fail(source, "", 0, "canvas INI exceeds size limit"));
        }
        let sections = variants::expand(
            source,
            ini::sections(source, text, MAX_SECTIONS)?,
            text.len(),
        )?;
        let mut names = BTreeMap::new();
        let mut count = 0usize;
        for section in &sections {
            if let Some(prefix) = node_section(&section.name) {
                let name = name(section, prefix, source)?.to_owned();
                if names.insert(name, NodeId(count as u32)).is_some() {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "duplicate node name",
                    ));
                }
                count += 1;
                if count > MAX_NODES {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "node limit exceeded",
                    ));
                }
            }
        }
        let mut images_map = BTreeMap::new();
        for section in &sections {
            if section.name.starts_with("UiImage:") {
                let name = name(section, "UiImage:", source)?.to_owned();
                let mut fields = section.fields.clone();
                let image = images::parse(&mut fields, source, &section.name, section.line)?;
                finish(fields, source, &section.name)?;
                images_map.insert(name, image);
                if images_map.len() > MAX_IMAGES {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "image limit exceeded",
                    ));
                }
            }
        }
        let mut layouts = BTreeMap::new();
        let mut layout_locations = BTreeMap::new();
        let mut nodes = Vec::with_capacity(count);
        let mut locations = Vec::with_capacity(count);
        let mut node_locations = Vec::with_capacity(count);
        let mut after_grid_lines = Vec::with_capacity(count);
        let mut selection = None;
        let mut comms = LocalComms::default();
        let mut display = DisplayPreferences::default();
        let mut fonts = FontStyles::default();
        let mut match_end = None;
        let mut flags = BTreeMap::new();
        let mut world_height = 720;
        let mut edges = 0usize;
        for section in sections {
            let mut fields = section.fields.clone();
            if section.name == "UiLayouts" {
                let at = section.line;
                let key = section.name.as_str();
                display = display.parse(source, key, &mut fields)?;
                fonts = fonts::parse(&mut fields, source, key)?;
                match_end = display::parse_outcome(&mut fields, &images_map, source, key, at)?;
                world_height = display::world_height(&mut fields, source, key, at)?;
                comms = LocalComms {
                    chat: boolean(&mut fields, source, key, "LocalChat", false)?,
                    beacon_limit: integer(&mut fields, source, key, "BeaconLimit", 0u8)?,
                    replace_oldest: boolean(
                        &mut fields,
                        source,
                        key,
                        "ReplaceOldestBeacon",
                        false,
                    )?,
                    beacon: images::image_ref(
                        &mut fields,
                        "BeaconImage",
                        &images_map,
                        source,
                        key,
                    )?,
                    radar_beacon: images::image_ref(
                        &mut fields,
                        "RadarBeaconImage",
                        &images_map,
                        source,
                        key,
                    )?,
                };
                if comms.beacon_limit > 16
                    || (comms.beacon_limit == 0
                        && (comms.replace_oldest
                            || comms.beacon.is_some()
                            || comms.radar_beacon.is_some()))
                {
                    return Err(fail(
                        source,
                        key,
                        at,
                        "BeaconLimit must be in 1..=16 when beacon options are configured",
                    ));
                }
                let scale_mode = match value(&mut fields, "ScaleMode", "Fit").as_str() {
                    "Integer" => ScaleMode::Integer,
                    "Fit" => ScaleMode::Fit,
                    "Fixed" => ScaleMode::Fixed,
                    _ => {
                        return Err(fail(
                            source,
                            &section.name,
                            section.line,
                            "invalid ScaleMode",
                        ));
                    }
                };
                let fixed_scale_percent =
                    integer(&mut fields, source, &section.name, "FixedScale", 100u16)?;
                if !(10..=1000).contains(&fixed_scale_percent) {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "invalid FixedScale",
                    ));
                }
                let integer_min_viewport = field(&mut fields, "IntegerMinViewport")
                    .map(|(line, raw)| {
                        let size: [u32; 2] =
                            tuple(&raw, source, &section.name, line, "IntegerMinViewport")?;
                        if scale_mode != ScaleMode::Integer
                            || size.iter().any(|&v| !(1..=65_535).contains(&v))
                        {
                            return Err(fail(
                                source,
                                &section.name,
                                line,
                                "invalid IntegerMinViewport",
                            ));
                        }
                        Ok(size)
                    })
                    .transpose()?;
                let default_layout = field(&mut fields, "Default");
                let mut faction_members = BTreeMap::new();
                let mut side_layouts = BTreeMap::new();
                for (key, (line, layout)) in fields {
                    if let Some(raw) = key.strip_prefix("Flag.") {
                        let side = raw
                            .parse::<u32>()
                            .ok()
                            .filter(|_| raw.bytes().all(|b| b.is_ascii_digit()))
                            .ok_or_else(|| {
                                fail(source, &section.name, line, "expected Flag.<side>")
                            })?;
                        let flag = images_map.get(&layout).ok_or_else(|| {
                            fail(
                                source,
                                &section.name,
                                line,
                                format!("unknown flag image {layout}"),
                            )
                        })?;
                        if flags.insert(side, flag.clone()).is_some() {
                            return Err(fail(
                                source,
                                &section.name,
                                line,
                                "duplicate flag for side",
                            ));
                        }
                        continue;
                    }
                    if let Some(group) = key.strip_prefix("Faction.") {
                        if group.is_empty() {
                            return Err(fail(
                                source,
                                &section.name,
                                line,
                                "expected Faction.<layout>",
                            ));
                        }
                        for raw in layout.split(',').map(str::trim) {
                            let Some(id) = raw
                                .parse::<u32>()
                                .ok()
                                .filter(|_| raw.bytes().all(|x| x.is_ascii_digit()))
                            else {
                                return Err(fail(
                                    source,
                                    &section.name,
                                    line,
                                    format!("invalid subfaction index {raw}"),
                                ));
                            };
                            if faction_members
                                .insert(id, (line, group.to_owned()))
                                .is_some()
                            {
                                return Err(fail(
                                    source,
                                    &section.name,
                                    line,
                                    format!("duplicate faction membership for {id}"),
                                ));
                            }
                        }
                        continue;
                    }
                    let side = key.strip_prefix("Side").and_then(|suffix| {
                        (!suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_digit()))
                            .then(|| suffix.parse::<u32>().ok())
                            .flatten()
                    });
                    let Some(side) = side else {
                        return Err(fail(
                            source,
                            &section.name,
                            line,
                            format!("unknown field {key}"),
                        ));
                    };
                    if side_layouts.insert(side, (line, layout)).is_some() {
                        return Err(fail(
                            source,
                            &section.name,
                            line,
                            format!("duplicate side index {side}"),
                        ));
                    }
                }
                selection = Some((
                    scale_mode,
                    fixed_scale_percent,
                    integer_min_viewport,
                    side_layouts,
                    faction_members,
                    default_layout,
                ));
            } else if section.name.starts_with("UiLayout:") {
                let name = name(&section, "UiLayout:", source)?.to_owned();
                let (line, roots) =
                    needed(&mut fields, source, &section.name, section.line, "Roots")?;
                let roots = list(&roots)
                    .into_iter()
                    .map(|item| lookup(&names, &item, source, &section.name, line))
                    .collect::<Result<Vec<_>, _>>()?;
                if roots.is_empty() {
                    return Err(fail(source, &section.name, line, "Roots must not be empty"));
                }
                let width = integer(&mut fields, source, &section.name, "Width", 800u32)?;
                let height = integer(&mut fields, source, &section.name, "Height", 600u32)?;
                if !(1..=65_535).contains(&width) || !(1..=65_535).contains(&height) {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "invalid layout size",
                    ));
                }
                let mut color = |key: &str| {
                    field(&mut fields, key)
                        .map(|(line, raw)| tuple(&raw, source, &section.name, line, key))
                        .transpose()
                };
                let accent = color("DialogAccent")?;
                let highlight = color("DialogHighlight")?;
                let mut dialog = DialogTheme {
                    accent,
                    highlight,
                    panel: images::image_ref(
                        &mut fields,
                        "DialogPanel",
                        &images_map,
                        source,
                        &section.name,
                    )?,
                    button: images::image_ref(
                        &mut fields,
                        "DialogButton",
                        &images_map,
                        source,
                        &section.name,
                    )?,
                };
                if let Some(button) = &mut dialog.button {
                    button.accent = button.accent.or(accent);
                }
                finish(fields, source, &section.name)?;
                layout_locations.insert(name.clone(), section.line);
                layouts.insert(
                    name,
                    Layout {
                        dialog,
                        roots,
                        base_size: [width, height],
                    },
                );
                if layouts.len() > MAX_LAYOUTS {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "layout limit exceeded",
                    ));
                }
            } else if let Some(prefix) = node_section(&section.name) {
                let node_name = name(&section, prefix, source)?.to_owned();
                let id = names[&node_name];
                let optional = boolean(&mut fields, source, &section.name, "Optional", false)?;
                let mut geometry =
                    geometry::parse(&mut fields, source, &section.name, section.line)?;
                let after_grid = field(&mut fields, "AfterGrid");
                after_grid_lines.push(after_grid.as_ref().map_or(section.line, |(line, _)| *line));
                geometry.after_grid = after_grid
                    .map(|(line, value)| lookup(&names, &value, source, &section.name, line))
                    .transpose()?;
                let children = field(&mut fields, "Children")
                    .map(|(line, value)| {
                        list(&value)
                            .into_iter()
                            .map(|item| lookup(&names, &item, source, &section.name, line))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .transpose()?
                    .unwrap_or_default();
                edges += children.len() + usize::from(geometry.after_grid.is_some());
                if edges > MAX_EDGES {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "edge limit exceeded",
                    ));
                }
                let visible_when = field(&mut fields, "VisibleWhen")
                    .map(|(line, raw)| {
                        widgets::condition(&raw, optional, symbols, source, &section.name, line)
                    })
                    .transpose()?;
                let timer_status = field(&mut fields, "TimerStatus")
                    .map(|(line, raw)| {
                        widgets::status(&raw, optional, symbols, source, &section.name, line)
                    })
                    .transpose()?;
                let (kind, widget) = match prefix {
                    "UiRegion:" => {
                        let role = match value(&mut fields, "Type", "Generic").as_str() {
                            "Generic" => RegionRole::Generic,
                            "Tactical" => RegionRole::Tactical,
                            _ => {
                                return Err(fail(
                                    source,
                                    &section.name,
                                    section.line,
                                    "invalid region Type",
                                ));
                            }
                        };
                        (NodeKind::Region(role), Widget::Container)
                    }
                    "UiContainer:" => (NodeKind::Container, Widget::Container),
                    _ => {
                        let (_, kind) =
                            needed(&mut fields, source, &section.name, section.line, "Type")?;
                        (
                            NodeKind::Widget,
                            widgets::parse(
                                &kind,
                                &mut fields,
                                &images_map,
                                &names,
                                symbols,
                                optional,
                                widgets::Location {
                                    source,
                                    section: &section.name,
                                    line: section.line,
                                },
                            )?,
                        )
                    }
                };
                if !children.is_empty()
                    && !matches!(&widget, Widget::Container | Widget::Overlay(_))
                {
                    return Err(fail(
                        source,
                        &section.name,
                        section.line,
                        "only containers and overlays may have Children",
                    ));
                }
                let meter = matches!(&widget,Widget::CounterBar(b) if b.segment_style.is_some());
                let transition_ticks = if matches!(&widget, Widget::Minimap(_)) {
                    integer(&mut fields, source, &section.name, "TransitionTicks", 0u16)?
                } else {
                    0
                };
                let pulse_ticks = if meter || matches!(&widget, Widget::Button(_)) {
                    integer(&mut fields, source, &section.name, "PulseTicks", 0u16)?
                } else {
                    0
                };
                let mut online_frame = None;
                if let Widget::Minimap(map) = &widget
                    && transition_ticks > 0
                {
                    let end = integer(&mut fields, source, &section.name, "OnlineFrame", 0u16)?;
                    if map
                        .mask
                        .as_ref()
                        .is_none_or(|mask| u32::from(end) <= mask.frame)
                    {
                        return Err(fail(
                            source,
                            &section.name,
                            section.line,
                            "Minimap transition requires Mask and a higher OnlineFrame",
                        ));
                    }
                    online_frame = Some(end);
                }
                finish(fields, source, &section.name)?;
                nodes.push(Node {
                    transition_ticks,
                    pulse_ticks,
                    online_frame,
                    id,
                    name: node_name,
                    kind,
                    geometry,
                    children,
                    visible_when,
                    timer_status,
                    optional,
                    widget,
                });
                locations.push((section.name.clone(), section.line));
                node_locations.push(NodeLocation {
                    section: section.name.clone(),
                    line: section.line,
                    fields: section
                        .fields
                        .iter()
                        .map(|(key, (line, _))| (key.clone(), *line))
                        .collect(),
                });
            } else if !section.name.starts_with("UiImage:") {
                return Err(fail(
                    source,
                    &section.name,
                    section.line,
                    "unknown canvas section",
                ));
            }
        }
        let (
            scale_mode,
            fixed_scale_percent,
            integer_min_viewport,
            side_layouts,
            mut faction_members,
            default_layout,
        ) = selection.ok_or_else(|| fail(source, "UiLayouts", 0, "missing UiLayouts"))?;
        for (line, layout) in side_layouts
            .values()
            .chain(faction_members.values())
            .chain(default_layout.iter())
        {
            if !layouts.contains_key(layout) {
                return Err(fail(
                    source,
                    "UiLayouts",
                    *line,
                    format!("unknown layout {layout}"),
                ));
            }
        }
        if default_layout.is_none() && side_layouts.is_empty() {
            return Err(fail(source, "UiLayouts", 0, "no layout selected"));
        }
        faction_members.extend(side_layouts);
        let side_layouts = faction_members
            .into_iter()
            .map(|(side, (_, name))| (side, name))
            .collect();
        let default_layout = default_layout.map(|(_, name)| name);
        let result = CanvasConfig {
            match_end,
            flags,
            fonts,
            display,
            world_height,
            comms,
            source: source.to_owned(),
            node_locations,
            nodes,
            images: images_map,
            layouts,
            side_layouts,
            default_layout,
            scale_mode,
            fixed_scale_percent,
            integer_min_viewport,
        };
        validate::run(
            &result,
            source,
            &locations,
            &after_grid_lines,
            &layout_locations,
        )?;
        Ok(result)
    }
}
