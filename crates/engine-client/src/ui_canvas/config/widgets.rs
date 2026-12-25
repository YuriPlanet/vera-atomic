// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{images, values::*};
use crate::ini::{Fields, IniError};
use crate::ui_canvas::*;
use engine_schema::{AbilityId, ConditionId, CounterId, RuleKind, StatusId, Symbols};
use std::collections::BTreeMap;

pub(super) struct Location<'a> {
    pub source: &'a str,
    pub section: &'a str,
    pub line: usize,
}

fn named<T>(
    name: &str,
    kind: RuleKind,
    wrap: impl FnOnce(u32) -> T,
    optional: bool,
    symbols: &Symbols,
    location: Location<'_>,
) -> Result<NamedId<T>, IniError> {
    let Location {
        source,
        section,
        line,
    } = location;
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(fail(source, section, line, "invalid reference name"));
    }
    let id = match reference(symbols, kind, name, source, section, line) {
        Ok(id) => Some(wrap(id)),
        Err(_) if optional => None,
        Err(error) => return Err(error),
    };
    Ok(NamedId {
        name: name.to_owned(),
        id,
    })
}
pub(super) fn condition(
    raw: &str,
    optional: bool,
    symbols: &Symbols,
    source: &str,
    section: &str,
    line: usize,
) -> Result<NamedId<ConditionId>, IniError> {
    let name = raw
        .strip_prefix("Condition(")
        .and_then(|s| s.strip_suffix(')'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| fail(source, section, line, "expected Condition(Name)"))?;
    named(
        name,
        RuleKind::Condition,
        ConditionId,
        optional,
        symbols,
        Location {
            source,
            section,
            line,
        },
    )
}
pub(super) fn status(
    name: &str,
    optional: bool,
    symbols: &Symbols,
    source: &str,
    section: &str,
    line: usize,
) -> Result<NamedId<StatusId>, IniError> {
    named(
        name,
        RuleKind::Status,
        StatusId,
        optional,
        symbols,
        Location {
            source,
            section,
            line,
        },
    )
}
fn counter(
    name: &str,
    optional: bool,
    symbols: &Symbols,
    source: &str,
    section: &str,
    line: usize,
) -> Result<NamedId<CounterId>, IniError> {
    named(
        name,
        RuleKind::Counter,
        CounterId,
        optional,
        symbols,
        Location {
            source,
            section,
            line,
        },
    )
}
fn node_ref(
    name: &str,
    nodes: &BTreeMap<String, NodeId>,
    source: &str,
    section: &str,
    line: usize,
) -> Result<NodeId, IniError> {
    nodes
        .get(name)
        .copied()
        .ok_or_else(|| fail(source, section, line, format!("unknown node {name}")))
}
fn action(
    raw: &str,
    optional: bool,
    nodes: &BTreeMap<String, NodeId>,
    symbols: &Symbols,
    source: &str,
    section: &str,
    line: usize,
) -> Result<Action, IniError> {
    if raw == "Unavailable" {
        return Ok(Action::Unavailable);
    }
    let (kind, args) = raw
        .split_once('(')
        .and_then(|(kind, rest)| Some((kind, rest.strip_suffix(')')?)))
        .ok_or_else(|| fail(source, section, line, "invalid Action"))?;
    let args: Vec<_> = args.split(',').map(str::trim).collect();
    match (kind, args.as_slice()) {
        ("RequestAbility", [name]) if !name.is_empty() => Ok(Action::RequestAbility(named(
            name,
            RuleKind::Ability,
            AbilityId,
            optional,
            symbols,
            Location {
                source,
                section,
                line,
            },
        )?)),
        ("SwitchPanel", [name])
            if !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control) =>
        {
            Ok(Action::SwitchPanel((*name).to_owned()))
        }
        ("ToggleOverlay", [name]) if !name.is_empty() => Ok(Action::ToggleOverlay(node_ref(
            name, nodes, source, section, line,
        )?)),
        ("CommandAction", [name]) if !name.is_empty() && name.len() <= 128 => {
            Ok(Action::CommandAction((*name).to_owned()))
        }
        ("ScrollSlotGrid", [name, delta]) => {
            let delta = delta
                .parse::<i32>()
                .ok()
                .filter(|&n| n != 0 && n.unsigned_abs() <= 1024)
                .ok_or_else(|| fail(source, section, line, "invalid scroll delta"))?;
            Ok(Action::ScrollSlotGrid {
                grid: node_ref(name, nodes, source, section, line)?,
                delta,
            })
        }
        _ => Err(fail(source, section, line, "invalid Action")),
    }
}
fn image(
    fields: &mut Fields,
    images_map: &BTreeMap<String, ImageSpec>,
    source: &str,
    section: &str,
    at: usize,
) -> Result<Option<ImageSpec>, IniError> {
    if fields.contains_key("ImageRef") {
        return images::image_ref(fields, "ImageRef", images_map, source, section);
    }
    if fields.contains_key("Image") || fields.contains_key("FallbackColor") {
        return images::parse(fields, source, section, at).map(Some);
    }
    Ok(None)
}

pub(super) fn parse(
    kind: &str,
    fields: &mut Fields,
    images_map: &BTreeMap<String, ImageSpec>,
    nodes: &BTreeMap<String, NodeId>,
    symbols: &Symbols,
    optional: bool,
    location: Location<'_>,
) -> Result<Widget, IniError> {
    let Location {
        source,
        section,
        line: at,
    } = location;
    Ok(match kind {
        "Image" => Widget::Image(
            image(fields, images_map, source, section, at)?
                .ok_or_else(|| fail(source, section, at, "ImageRef or image fields required"))?,
        ),
        "Button" => {
            let (line, raw) = needed(fields, source, section, at, "Action")?;
            let action = action(&raw, optional, nodes, symbols, source, section, line)?;
            let image = image(fields, images_map, source, section, at)?;
            let frame = |fields: &mut Fields, key| -> Result<Option<u32>, IniError> {
                field(fields, key)
                    .map(|(line, value)| {
                        value
                            .parse::<u32>()
                            .ok()
                            .filter(|&n| n <= 4095)
                            .ok_or_else(|| fail(source, section, line, format!("invalid {key}")))
                    })
                    .transpose()
            };
            let label_mode = match value(fields, "LabelMode", "Always").as_str() {
                "Always" => LabelMode::Always,
                "Fallback" => LabelMode::Fallback,
                _ => return Err(fail(source, section, at, "invalid LabelMode")),
            };
            let dispatch_count = match fields.remove("DispatchCount") {
                None => None,
                Some((line, key)) => Some(match (&action, key.as_str()) {
                    (Action::RequestAbility(_), "Ready") => DispatchCount::Ready,
                    (Action::RequestAbility(_), "Estimated") => DispatchCount::Estimated,
                    _ => {
                        return Err(fail(
                            source,
                            section,
                            line,
                            "DispatchCount requires RequestAbility and Ready or Estimated",
                        ));
                    }
                }),
            };
            Widget::Button(Button {
                dispatch_count,
                action,
                image,
                hover_frame: frame(fields, "HoverFrame")?,
                pressed_frame: frame(fields, "PressedFrame")?,
                disabled_frame: frame(fields, "DisabledFrame")?,
                label: value(fields, "Label", ""),
                label_mode,
            })
        }
        "SlotGrid" => {
            let (line, panel) = needed(fields, source, section, at, "Panel")?;
            let panel = if panel == "Active" {
                PanelRef::Active
            } else if panel.is_empty() || panel.len() > 128 || panel.chars().any(char::is_control) {
                return Err(fail(source, section, line, "invalid panel name"));
            } else {
                PanelRef::Named(panel)
            };
            let origin = if let Some((line, raw)) = field(fields, "Origin") {
                tuple(&raw, source, section, line, "Origin")?
            } else {
                [0; 2]
            };
            let (line, raw) = needed(fields, source, section, at, "CellSize")?;
            let cell_size: [u32; 2] = tuple(&raw, source, section, line, "CellSize")?;
            let columns = integer(fields, source, section, "Columns", 2u16)?;
            let pitch = [
                integer(fields, source, section, "PitchX", cell_size[0])?,
                integer(fields, source, section, "PitchY", cell_size[1])?,
            ];
            let max_slots = integer(fields, source, section, "MaxSlots", 256u16)?;
            if origin.iter().any(|n: &i32| n.unsigned_abs() > 65_535)
                || cell_size.iter().any(|&n| n == 0 || n > 4096)
                || pitch.iter().any(|&n| n == 0 || n > 4096)
                || !(1..=256).contains(&columns)
                || !(1..=1024).contains(&max_slots)
            {
                return Err(fail(
                    source,
                    section,
                    at,
                    "invalid SlotGrid geometry or capacity",
                ));
            }
            Widget::SlotGrid(Box::new(SlotGrid {
                panel,
                origin,
                cell_size,
                columns,
                pitch,
                max_slots,
                accent_color: field(fields, "AccentColor")
                    .map(|(line, raw)| tuple(&raw, source, section, line, "AccentColor"))
                    .transpose()?
                    .unwrap_or([255; 4]),
                clock_overlay: images::image_ref(
                    fields,
                    "ClockOverlay",
                    images_map,
                    source,
                    section,
                )?,
                disabled_overlay: images::image_ref(
                    fields,
                    "DisabledOverlay",
                    images_map,
                    source,
                    section,
                )?,
                hold_badge: images::image_ref(fields, "HoldBadge", images_map, source, section)?,
                row_chrome: images::image_ref(fields, "RowChrome", images_map, source, section)?,
            }))
        }
        "CounterText" => {
            let (line, raw) = needed(fields, source, section, at, "Value")?;
            let text_value = if raw == "MatchTime" {
                TextValue::MatchTime
            } else {
                let name = raw
                    .strip_prefix("Counter(")
                    .and_then(|s| s.strip_suffix(')'))
                    .unwrap_or(&raw);
                TextValue::Counter(counter(name, optional, symbols, source, section, line)?)
            };
            let align = match value(fields, "Align", "Left").as_str() {
                "Left" => TextAlign::Left,
                "Center" => TextAlign::Center,
                "Right" => TextAlign::Right,
                _ => return Err(fail(source, section, at, "invalid Align")),
            };
            let format = value(fields, "Format", "{value}");
            if format.len() > 256 || !format.contains("{value}") {
                return Err(fail(source, section, at, "Format must contain {value}"));
            }
            let compare = field(fields, "Compare")
                .map(|(line, raw)| {
                    let name = raw
                        .strip_prefix("Counter(")
                        .and_then(|s| s.strip_suffix(')'))
                        .unwrap_or(&raw);
                    counter(name, optional, symbols, source, section, line)
                })
                .transpose()?;
            if format.contains("{other}") && compare.is_none() {
                return Err(fail(source, section, at, "Format {other} requires Compare"));
            }
            let color = field(fields, "Color")
                .map(|(line, raw)| tuple(&raw, source, section, line, "Color"))
                .transpose()?;
            let below_color = field(fields, "BelowColor")
                .map(|(line, raw)| tuple(&raw, source, section, line, "BelowColor"))
                .transpose()?;
            if below_color.is_some()
                && (compare.is_none() || !matches!(text_value, TextValue::Counter(_)))
            {
                return Err(fail(
                    source,
                    section,
                    at,
                    "BelowColor requires two counters",
                ));
            }
            let scale_percent = integer(fields, source, section, "TextScale", 100u16)?;
            if !(25..=400).contains(&scale_percent) {
                return Err(fail(source, section, at, "TextScale must be 25..=400"));
            }
            let valign = match value(fields, "VAlign", "Top").as_str() {
                "Top" => TextVAlign::Top,
                "Center" => TextVAlign::Center,
                "Bottom" => TextVAlign::Bottom,
                _ => return Err(fail(source, section, at, "invalid VAlign")),
            };
            Widget::CounterText(CounterText {
                ticker: matches!(text_value, TextValue::Counter(_))
                    && boolean(fields, source, section, "CreditTicker", false)?,
                value: text_value,
                compare,
                align,
                format,
                color,
                below_color,
                scale_percent,
                valign,
            })
        }
        "CounterBar" => {
            let supply = field(fields, "Supply");
            let demand = field(fields, "Demand");
            let number = field(fields, "Counter");
            let max = field(fields, "Max");
            let bar_value = match (supply, demand, number, max) {
                (Some((a, supply)), Some((b, demand)), None, None) => BarValue::SupplyDemand {
                    supply: counter(&supply, optional, symbols, source, section, a)?,
                    demand: counter(&demand, optional, symbols, source, section, b)?,
                    offline: field(fields, "OfflineCounter")
                        .map(|(line, name)| counter(&name, false, symbols, source, section, line))
                        .transpose()?,
                },
                (None, None, Some((line, number)), Some((at, max))) => {
                    let max = max
                        .parse::<u32>()
                        .ok()
                        .filter(|&v| v > 0)
                        .ok_or_else(|| fail(source, section, at, "invalid Max"))?;
                    BarValue::CounterMax {
                        counter: counter(&number, optional, symbols, source, section, line)?,
                        max,
                    }
                }
                _ => {
                    return Err(fail(
                        source,
                        section,
                        at,
                        "CounterBar requires Supply/Demand or Counter/Max",
                    ));
                }
            };
            let orientation = match value(fields, "Orientation", "Horizontal").as_str() {
                "Horizontal" => Orientation::Horizontal,
                "Vertical" => Orientation::Vertical,
                _ => return Err(fail(source, section, at, "invalid Orientation")),
            };
            let segments = integer(fields, source, section, "Segments", 1u16)?;
            let tile_height = integer(fields, source, section, "TileHeight", 3u32)?;
            if !(1..=1024).contains(&segments) || !(1..=4096).contains(&tile_height) {
                return Err(fail(source, section, at, "invalid segments or TileHeight"));
            }
            let end_at_grid = field(fields, "EndAtGrid")
                .map(|(line, name)| super::lookup(nodes, &name, source, section, line))
                .transpose()?;
            let frames = ["TrackFrame", "SupplyFrame", "ReserveFrame", "DemandFrame"].map(|key| {
                field(fields, key)
                    .map(|(line, value)| {
                        value
                            .parse::<u32>()
                            .ok()
                            .filter(|value| *value <= 4095)
                            .ok_or_else(|| fail(source, section, line, format!("invalid {key}")))
                    })
                    .transpose()
            });
            let [track, supply_frame, reserve_frame, demand_frame] = frames;
            let frames = [track?, supply_frame?, reserve_frame?, demand_frame?];
            let segment_style = match frames {
                [None, None, None, None] => None,
                [Some(track), Some(supply), Some(reserve_frame), Some(demand)]
                    if matches!(bar_value, BarValue::SupplyDemand { .. }) =>
                {
                    let art_height = integer(fields, source, section, "ArtHeight", tile_height)?;
                    let scale_max = integer(fields, source, section, "ScaleMax", 1000u32)?;
                    let reserve = integer(fields, source, section, "Reserve", 100u32)?;
                    if art_height == 0 || art_height > tile_height || scale_max == 0 {
                        return Err(fail(
                            source,
                            section,
                            at,
                            "invalid segment dimensions or scale",
                        ));
                    }
                    let flash_frame = integer(fields, source, section, "FlashFrame", track)?;
                    let flash_steps = integer(fields, source, section, "FlashSteps", 0u8)?;
                    if flash_frame > 4095 || flash_steps > 64 {
                        return Err(fail(source, section, at, "invalid segment flash"));
                    }
                    Some(SegmentStyle {
                        flash_frame,
                        flash_steps,
                        frames: [track, supply, reserve_frame, demand],
                        art_height,
                        scale_max,
                        reserve,
                    })
                }
                _ => {
                    return Err(fail(
                        source,
                        section,
                        at,
                        "segment frames require all four frames and Supply/Demand",
                    ));
                }
            };
            if end_at_grid.is_some() && segment_style.is_none() {
                return Err(fail(
                    source,
                    section,
                    at,
                    "EndAtGrid requires segment frames",
                ));
            }
            if segment_style.is_some() && segments != 1 {
                return Err(fail(
                    source,
                    section,
                    at,
                    "segment artwork uses TileHeight instead of Segments",
                ));
            }
            let image = images::image_ref(fields, "ImageRef", images_map, source, section)?;
            if segment_style.is_some() && (image.is_none() || orientation != Orientation::Vertical)
            {
                return Err(fail(
                    source,
                    section,
                    at,
                    "segment frames require a vertical bar and ImageRef",
                ));
            }
            Widget::CounterBar(CounterBar {
                value: bar_value,
                orientation,
                segments,
                tile_height,
                image,
                end_at_grid,
                segment_style,
            })
        }
        "Minimap" => {
            let content_insets = field(fields, "ContentInsets")
                .map(|(line, raw)| tuple(&raw, source, section, line, "ContentInsets"))
                .transpose()?
                .unwrap_or([0u32; 4]);
            if content_insets.iter().any(|&value| value > 4096) {
                return Err(fail(source, section, at, "ContentInsets exceeds limit"));
            }
            Widget::Minimap(Minimap {
                disabled_when: field(fields, "DisabledWhen")
                    .map(|(line, raw)| condition(&raw, optional, symbols, source, section, line))
                    .transpose()?,
                mask: images::image_ref(fields, "Mask", images_map, source, section)?,
                content_insets,
            })
        }
        "Overlay" => Widget::Overlay(Overlay {
            modal: boolean(fields, source, section, "Modal", false)?,
            close_on_escape: boolean(fields, source, section, "Escape", true)?,
            initially_open: boolean(fields, source, section, "InitiallyOpen", false)?,
        }),
        "Slider" => {
            let target = match value(fields, "Target", "").as_str() {
                "FxVolume" => SliderTarget::Fx,
                "EvaVolume" => SliderTarget::Eva,
                "ScoreVolume" => SliderTarget::Score,
                _ => return Err(fail(source, section, at, "invalid Slider Target")),
            };
            let min = integer(fields, source, section, "Min", 0u8)?;
            let max = integer(fields, source, section, "Max", 100u8)?;
            let step = integer(fields, source, section, "Step", 5u8)?;
            if max > 100 || min >= max || step == 0 || step > max - min {
                return Err(fail(source, section, at, "invalid Slider range"));
            }
            Widget::Slider(Slider {
                target,
                label: value(fields, "Label", ""),
                min,
                max,
                step,
            })
        }
        "SidebarReadout" => {
            let hints_only = boolean(fields, source, section, "HintsOnly", false)?;
            let mut optional_counter = |key| -> Result<Option<NamedId<CounterId>>, IniError> {
                field(fields, key)
                    .map(|(line, name)| counter(&name, optional, symbols, source, section, line))
                    .transpose()
            };
            Widget::SidebarReadout(SidebarReadout {
                hints_only,
                money: optional_counter("FallbackMoney")?,
                supply: optional_counter("FallbackSupply")?,
                demand: optional_counter("FallbackDemand")?,
            })
        }
        "PanelTabs" => {
            let orientation = match value(fields, "Orientation", "Horizontal").as_str() {
                "Horizontal" => Orientation::Horizontal,
                "Vertical" => Orientation::Vertical,
                _ => return Err(fail(source, section, at, "invalid Orientation")),
            };
            let gap = integer(fields, source, section, "TabGap", 2u32)?;
            if gap > 4096 {
                return Err(fail(source, section, at, "TabGap exceeds limit"));
            }
            Widget::PanelTabs(PanelTabs { orientation, gap })
        }
        _ => {
            return Err(fail(
                source,
                section,
                at,
                format!("unsupported widget Type {kind}"),
            ));
        }
    })
}
