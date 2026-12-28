// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Command confirmation and observer-local HUD text. No runtime rule lookup.
use super::effects::{bounded, color};
use crate::ini::{Fields, IniError, diagnostic};
use engine_schema::Symbols;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gesture {
    pub slot: engine_schema::UiSlotId,
    pub interval: u64,
    pub ticks_by_rate: Option<[u16; 6]>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WarningClip {
    pub art: super::OverlayArt,
    pub start: u16,
    pub frames: u16,
    pub ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SignalLine {
    pub dash: u16,
    pub gap: u16,
    pub step_ms: u16,
    pub pulse_ms: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TacticalStyle {
    pub signal_line: Option<SignalLine>,
    pub impact_warning: Option<WarningClip>,
    pub cheer: Option<Gesture>,
    pub(crate) removals: crate::presentation::RemovalFilter,
    pub clock_percent: bool,
    pub public_clocks: BTreeMap<u32, String>,
    pub receipts: BTreeMap<u32, (u32, Vec<u32>)>,
    pub combine: u64,
    pub lifetime: u64,
    pub positive: [u8; 3],
    pub negative: [u8; 3],
    pub selection_flash_ticks: u16,
    pub inspect_ranges: bool,
    pub range_disabled: Option<engine_schema::TagId>,
    pub rings: BTreeMap<u32, RangeStyle>,
    pub radar_events: Vec<u32>,
    pub collector_templates: Vec<u32>,
    pub base_suppress_ticks: u64,
    pub detection_radius: u16,
    pub detection_color: Option<[u8; 3]>,
    pub site_color: Option<[u8; 3]>,
    pub locate_events: Vec<u32>,
    pub pulse_ticks: u64,
    pub suppress_ticks: u64,
    pub combat_alert_interval: u64,
    pub radius: u16,
    pub pulse_color: [u8; 3],
    pub spin: u16,
    /// [grid alone, grid under a visible blueprint].
    pub placement: Option<[super::OverlayArt; 2]>,
    pub preview_opacity: u8,
    pub preview_last_build: bool,
    pub click_ms: u64,
    pub click_start: u8,
    pub click_end: u8,
    pub width: u8,
    pub endpoint: u8,
    pub line_ticks: u64,
    pub link_ticks: u64,
    pub link_color: [u8; 3],
    pub link_height: i16,
    pub link_remap: bool,
    pub link_lift: u16,
    pub link_segments: u8,
    pub link_flow: bool,
    pub moves: [u8; 3],
    pub attacks: [u8; 3],
    pub groups: bool,
    pub group_x: i16,
    pub group_y: i16,
    pub tip_opacity: u8,
    pub tip_blur: u16,
    pub tip_width: u16,
    pub tip_border: [u8; 3],
    pub tip_fill: [u8; 3],
    pub tip_text: [u8; 3],
    pub tip_scale: u16,
    pub tip_x: i16,
    pub tip_y: i16,
    pub group_color: [u8; 3],
    pub group_fill: [u8; 3],
    pub delay_ms: u64,
    pub duration_ms: u64,
    pub names: BTreeMap<u32, Name>,
    captures: BTreeMap<u32, Name>,
    notices: BTreeMap<(u32, Option<u32>), Name>,
    pub locate_notices: BTreeMap<u32, (u16, u64)>,
    pub limit: usize,
    pub message_ms: u64,
    pub ready: Option<String>,
    pub placed: Option<String>,
    pub lost: Option<String>,
    pub rejected: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Name {
    key: Option<String>,
    text: String,
}

#[cfg(feature = "window")]
impl TacticalStyle {
    pub fn capture_message(&self, template: u32) -> Option<&str> {
        self.captures.get(&template).map(|name| name.text.as_str())
    }

    pub fn notice_message(&self, tag: u32, template: u32) -> Option<&str> {
        self.notices
            .get(&(tag, Some(template)))
            .or_else(|| self.notices.get(&(tag, None)))
            .map(|name| name.text.as_str())
    }

    pub fn has_captures(&self) -> bool {
        !self.captures.is_empty()
    }

    pub fn label(&self, template: u32) -> Option<&str> {
        self.names.get(&template).map(|name| name.text.as_str())
    }

    pub(crate) fn inherit_products<'a>(&mut self, labels: impl Iterator<Item = (u32, &'a str)>) {
        for (id, label) in labels {
            self.names.entry(id).or_insert_with(|| Name {
                key: None,
                text: label.chars().take(111).collect(),
            });
        }
    }

    pub(crate) fn localize(&mut self, strings: &crate::sidebar::StringTable) {
        for name in self
            .names
            .values_mut()
            .chain(self.captures.values_mut())
            .chain(self.notices.values_mut())
        {
            if let Some(key) = name.key.take() {
                name.text = strings.text(&key, &name.text).to_owned();
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RangeStyle {
    pub radius: f32,
    pub sweep: bool,
    pub trigger: u8,
}

pub(super) fn parse(
    source: &str,
    mut fields: Fields,
    symbols: &Symbols,
    rules: &engine_schema::Rules,
) -> Result<TacticalStyle, IniError> {
    let section = "TacticalFeedback";
    let delays = super::animations::frame_delays(&mut fields, source, section, "CheerTicksByRate")?;
    let cheer = match fields.remove("Cheer") {
        None if delays.is_none() => None,
        None => {
            return Err(diagnostic(
                source,
                section,
                0,
                "CheerTicksByRate requires Cheer",
            ));
        }
        Some((line, value)) => {
            let err = || {
                diagnostic(
                    source,
                    section,
                    line,
                    "Cheer requires UiSlot,interval (1..=36000 ticks)",
                )
            };
            let (name, delay) = value.split_once(',').ok_or_else(err)?;
            let slot = symbols
                .iter()
                .find(|s| s.kind == engine_schema::RuleKind::UiSlot && s.name == name.trim())
                .ok_or_else(err)?;
            let interval = delay
                .trim()
                .parse()
                .ok()
                .filter(|v| (1..=36000).contains(v))
                .ok_or_else(err)?;
            Some(Gesture {
                slot: engine_schema::UiSlotId(slot.id),
                interval,
                ticks_by_rate: delays,
            })
        }
    };
    let suppress_ticks = bounded(&mut fields, source, section, "RadarSuppress", 400, 0..=3600)?;
    let radius = bounded(&mut fields, source, section, "RadarDistance", 8, 0..=256)?;
    let mut style = TacticalStyle {
        signal_line: None,
        impact_warning: None,
        link_ticks: bounded(&mut fields, source, section, "LinkTicks", 0, 0..=3600)?,
        link_color: color(&mut fields, source, section, "LinkColor", [255; 3])?,
        link_height: bounded(&mut fields, source, section, "LinkHeight", 0, -4096..=4096)?,
        link_remap: super::effects::flag(&mut fields, source, section, "LinkRemap")?,
        link_lift: bounded(&mut fields, source, section, "LinkLift", 0, 0..=4096)?,
        link_segments: bounded(&mut fields, source, section, "LinkSegments", 1, 1..=64)?,
        link_flow: super::effects::flag(&mut fields, source, section, "LinkFlow")?,
        cheer,
        clock_percent: match fields.remove("ClockFormat") {
            None => false,
            Some((_, v)) if v == "Time" => false,
            Some((_, v)) if v == "Percent" => true,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "ClockFormat expects Time or Percent",
                ));
            }
        },
        public_clocks: BTreeMap::new(),
        receipts: BTreeMap::new(),
        selection_flash_ticks: bounded(
            &mut fields,
            source,
            section,
            "SelectionFlashTicks",
            0,
            0..=600,
        )?,
        inspect_ranges: match fields.remove("RangeVisibility") {
            None => false,
            Some((_, v)) if v == "Owner" => false,
            Some((_, v)) if v == "All" => true,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "RangeVisibility expects Owner or All",
                ));
            }
        },
        range_disabled: fields
            .remove("RangeDisabledTag")
            .map(|(at, name)| {
                symbols
                    .tag(&name)
                    .ok_or_else(|| diagnostic(source, section, at, "unknown RangeDisabledTag"))
            })
            .transpose()?,
        rings: BTreeMap::new(),
        combine: bounded(&mut fields, source, section, "AmountInterval", 18, 1..=3600)?,
        lifetime: bounded(&mut fields, source, section, "AmountTicks", 75, 1..=3600)?,
        positive: color(&mut fields, source, section, "AmountCredit", [0, 255, 0])?,
        negative: color(&mut fields, source, section, "AmountDebit", [255, 0, 0])?,
        removals: crate::presentation::RemovalFilter::parse(&mut fields, source, section, symbols)?,
        pulse_ticks: bounded(&mut fields, source, section, "RadarVisible", 200, 1..=3600)?,
        combat_alert_interval: bounded(
            &mut fields,
            source,
            section,
            "OffscreenHitInterval",
            0,
            0..=3600,
        )?,
        suppress_ticks,
        radius,
        base_suppress_ticks: bounded(
            &mut fields,
            source,
            section,
            "BaseAlertSuppress",
            suppress_ticks,
            0..=3600,
        )?,
        detection_radius: bounded(
            &mut fields,
            source,
            section,
            "RadarDetectionDistance",
            radius,
            0..=256,
        )?,
        detection_color: fields
            .contains_key("RadarDetectionColor")
            .then(|| color(&mut fields, source, section, "RadarDetectionColor", [0; 3]))
            .transpose()?,
        site_color: fields
            .contains_key("RadarSiteColor")
            .then(|| color(&mut fields, source, section, "RadarSiteColor", [0; 3]))
            .transpose()?,
        collector_templates: Vec::new(),
        pulse_color: color(&mut fields, source, section, "RadarColor", [255, 40, 10])?,
        spin: bounded(
            &mut fields,
            source,
            section,
            "RadarRotationMilli",
            50,
            0..=1000,
        )?,
        preview_opacity: bounded(&mut fields, source, section, "PreviewOpacity", 50, 0..=100)?,
        preview_last_build: match fields.remove("PreviewFrame") {
            None => false,
            Some((_, v)) if v == "Idle" => false,
            Some((_, v)) if v == "LastBuild" => true,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "PreviewFrame expects Idle or LastBuild",
                ));
            }
        },
        placement: match (fields.remove("PlaceImage"), fields.remove("PlacePalette")) {
            (None, None) => None,
            (Some((_, image)), Some((_, palette))) => {
                let normal = bounded(
                    &mut fields,
                    source,
                    section,
                    "PlaceOpacity",
                    100u16,
                    0..=100,
                )?;
                let preview = bounded(
                    &mut fields,
                    source,
                    section,
                    "PlaceWithPreviewOpacity",
                    normal,
                    0..=100,
                )?;
                Some([normal, preview].map(|p| super::OverlayArt {
                    image: image.to_ascii_lowercase(),
                    palette: palette.to_ascii_lowercase(),
                    opacity: ((255 * p + 50) / 100) as u8,
                }))
            }
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    0,
                    "PlaceImage requires PlacePalette",
                ));
            }
        },
        click_ms: bounded(
            &mut fields,
            source,
            section,
            "ClickDurationMs",
            500,
            0..=10000,
        )?,
        click_start: bounded(&mut fields, source, section, "ClickStart", 22, 1..=128)?,
        click_end: bounded(&mut fields, source, section, "ClickEnd", 7, 1..=128)?,
        width: bounded(&mut fields, source, section, "LineWidth", 1, 1..=16)?,
        endpoint: bounded(&mut fields, source, section, "EndpointSize", 3, 1..=32)?,
        line_ticks: bounded(&mut fields, source, section, "TargetLineTicks", 25, 0..=900)?,
        moves: color(&mut fields, source, section, "MoveColor", [0, 255, 0])?,
        attacks: color(&mut fields, source, section, "AttackColor", [255, 0, 0])?,
        groups: match fields.remove("GroupNumbers") {
            None => true,
            Some((_, v)) if v == "yes" => true,
            Some((_, v)) if v == "no" => false,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "GroupNumbers requires yes or no",
                ));
            }
        },
        group_x: bounded(&mut fields, source, section, "GroupX", -14, -512..=512)?,
        group_y: bounded(&mut fields, source, section, "GroupY", -26, -512..=512)?,
        tip_x: bounded(&mut fields, source, section, "TipX", 12, -512..=512)?,
        tip_y: bounded(&mut fields, source, section, "TipY", 22, -512..=512)?,
        tip_scale: bounded(&mut fields, source, section, "TipScale", 150, 50..=400)?,
        tip_fill: color(&mut fields, source, section, "TipFill", [3, 3, 2])?,
        tip_opacity: bounded(&mut fields, source, section, "TipOpacity", 100, 0..=100)?,
        tip_blur: bounded(
            &mut fields,
            source,
            section,
            "TipBlurHundredths",
            0,
            0..=200,
        )?,
        tip_width: bounded(&mut fields, source, section, "TipMaxWidth", 0, 0..=4096)?,
        tip_border: color(&mut fields, source, section, "TipBorder", [209, 173, 77])?,
        tip_text: color(&mut fields, source, section, "TipText", [255, 240, 145])?,
        group_color: color(&mut fields, source, section, "GroupColor", [240, 248, 64])?,
        group_fill: color(&mut fields, source, section, "GroupFill", [0; 3])?,
        radar_events: Vec::new(),
        locate_events: Vec::new(),
        delay_ms: bounded(
            &mut fields,
            source,
            section,
            "HoverDelayMs",
            1000,
            0..=60_000,
        )?,
        duration_ms: bounded(
            &mut fields,
            source,
            section,
            "HoverDurationMs",
            10000,
            0..=60_000,
        )?,
        names: BTreeMap::new(),
        captures: BTreeMap::new(),
        notices: BTreeMap::new(),
        locate_notices: BTreeMap::new(),
        limit: bounded(&mut fields, source, section, "MessageLines", 6, 1..=14)?,
        message_ms: bounded(
            &mut fields,
            source,
            section,
            "MessageDurationMs",
            8640,
            1..=60_000,
        )?,
        ready: None,
        placed: None,
        lost: None,
        rejected: None,
    };
    if style.link_segments < 2 && (style.link_lift > 0 || style.link_flow) {
        return Err(diagnostic(
            source,
            section,
            0,
            "LinkLift and LinkFlow require at least two link segments",
        ));
    }
    for (key, (line, value)) in fields {
        let err = |message: &str| diagnostic(source, section, line, format!("{key}: {message}"));
        if value.is_empty() || value.chars().any(char::is_control) || value.chars().count() > 111 {
            return Err(err("expected a single line of 1..111 characters"));
        }
        let resolve = |name: &str, kind| {
            symbols
                .iter()
                .find(|s| s.kind == kind && s.name == name)
                .map(|s| s.id)
                .ok_or_else(|| err("unresolved rule symbol"))
        };
        use engine_schema::RuleKind;
        match key.as_str() {
            "IntentLine" => {
                let bad = || {
                    err("IntentLine requires dash,gap (1..=128 px),step_ms,pulse_ms (1..=60000 ms)")
                };
                let parts: Vec<_> = value.split(',').map(str::trim).collect();
                let [dash, gap, step, pulse] = parts.as_slice() else {
                    return Err(bad());
                };
                let read = |n: &str, max: u16| {
                    n.parse::<u16>()
                        .ok()
                        .filter(|v| (1..=max).contains(v))
                        .ok_or_else(bad)
                };
                style.signal_line = Some(SignalLine {
                    dash: read(dash, 128)?,
                    gap: read(gap, 128)?,
                    step_ms: read(step, 60000)?,
                    pulse_ms: read(pulse, 60000)?,
                });
            }
            "ImpactWarning" => {
                let bad = || {
                    err(
                        "ImpactWarning requires image,palette,start,frames (1..=256),ticks (1..=36000)",
                    )
                };
                let parts: Vec<_> = value.split(',').map(str::trim).collect();
                let [image, palette, start, frames, ticks] = parts.as_slice() else {
                    return Err(bad());
                };
                let start = start.parse::<u16>().map_err(|_| bad())?;
                let frames = frames
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=256).contains(n))
                    .ok_or_else(bad)?;
                let ticks = ticks
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=36000).contains(n))
                    .ok_or_else(bad)?;
                if image.is_empty() || palette.is_empty() || start.checked_add(frames - 1).is_none()
                {
                    return Err(bad());
                }
                style.impact_warning = Some(WarningClip {
                    art: super::OverlayArt {
                        image: image.to_ascii_lowercase(),
                        palette: palette.to_ascii_lowercase(),
                        opacity: 255,
                    },
                    start,
                    frames,
                    ticks,
                });
            }
            _ if key.starts_with("Clock.") => {
                let id = resolve(&key[6..], RuleKind::UiBinding)?;
                if !matches!(
                    rules.ui_bindings.get(id as usize).and_then(|b| b.source),
                    Some(engine_schema::SourceOp::PublicTimer(..))
                ) || style.public_clocks.len() >= 16
                {
                    return Err(err("Clock requires a public timer binding (maximum 16)"));
                }
                style.public_clocks.insert(id, value.to_string());
            }
            _ if key.starts_with("Amount.") => {
                let template = resolve(&key[7..], RuleKind::Entity)?;
                let (counter, origin) = value
                    .split_once(',')
                    .ok_or_else(|| err("expected Counter,Route or Counter,Pulse"))?;
                let events = match origin {
                    "Route" => vec![
                        rules.templates()[template as usize]
                            .route_cycle
                            .as_ref()
                            .and_then(|r| r.signal)
                            .ok_or_else(|| err("missing route signal"))?
                            .0,
                    ],
                    "Pulse" => rules
                        .statuses
                        .iter()
                        .filter_map(|s| s.pulse.map(|e| e.0))
                        .collect(),
                    _ => return Err(err("expected Route or Pulse")),
                };
                if events.is_empty() {
                    return Err(err("missing pulse events"));
                }
                style
                    .receipts
                    .insert(template, (resolve(counter, RuleKind::Counter)?, events));
            }
            _ if key.starts_with("Range.") => {
                let template = resolve(&key[6..], RuleKind::Entity)?;
                let mut opts = value.split(',').map(str::trim);
                let src = opts.next().unwrap_or_default();
                let radius = if let Some(name) = src.strip_prefix("Area:") {
                    rules.search_areas[resolve(name, RuleKind::SearchArea)? as usize].radius as f32
                        / crate::Q32 as f32
                } else if let Some(name) = src.strip_prefix("Ability:") {
                    let id = rules.abilities[resolve(name, RuleKind::Ability)? as usize]
                        .search_area
                        .ok_or_else(|| err("ability has no search area"))?;
                    rules.search_areas[id.0 as usize].radius as f32 / crate::Q32 as f32
                } else {
                    src.parse::<f32>()
                        .map_err(|_| err("expected positive radius"))?
                };
                if !(radius > 0. && radius <= 512.) {
                    return Err(err("radius must be in (0,512]"));
                }
                let sweep = match opts.next() {
                    Some("Sweep") => true,
                    Some("Pulse") => false,
                    _ => return Err(err("expected Sweep or Pulse")),
                };
                let mut trigger = 0;
                for mode in opts {
                    let bit = match mode {
                        "Select" => 1,
                        "Place" => 2,
                        "Aim" => 4,
                        _ => return Err(err("expected Select, Place or Aim")),
                    };
                    if trigger & bit != 0 {
                        return Err(err("repeated range trigger"));
                    }
                    trigger |= bit;
                }
                if trigger == 0 {
                    return Err(err("range requires at least one trigger"));
                }
                style.rings.insert(
                    template,
                    RangeStyle {
                        radius,
                        sweep,
                        trigger,
                    },
                );
            }
            "Message.Ready" => style.ready = Some(value),
            "Message.Placed" => style.placed = Some(value),
            "Message.Lost" => style.lost = Some(value),
            "Message.Rejected" => style.rejected = Some(value),
            "RadarEvent" | "LocateEvent" | "CollectorAlerts" => {
                let events = match key.as_str() {
                    "RadarEvent" => &mut style.radar_events,
                    "LocateEvent" => &mut style.locate_events,
                    _ => &mut style.collector_templates,
                };
                for name in value.split(',').map(str::trim) {
                    let template = resolve(name, RuleKind::Entity)?;
                    if events.len() >= 16 || events.contains(&template) {
                        return Err(err("expected at most 16 distinct event templates"));
                    }
                    events.push(template);
                }
            }
            location if location.starts_with("LocateNotice.") => {
                let tag = resolve(&location["LocateNotice.".len()..], RuleKind::Tag)?;
                let bad = || err("expected suppression radius and duration in ticks");
                let (radius, duration) = value.split_once(',').ok_or_else(bad)?;
                let radius = radius.trim().parse::<u16>().map_err(|_| bad())?;
                let duration = duration.trim().parse::<u16>().map_err(|_| bad())?;
                style
                    .locate_notices
                    .insert(tag, (radius, u64::from(duration)));
            }
            _ => {
                let name = if let Some((key, fallback)) = value.split_once('|') {
                    if key.is_empty()
                        || key.chars().any(char::is_whitespace)
                        || fallback.trim().is_empty()
                        || fallback.contains('|')
                    {
                        return Err(err("expected literal text or StringKey|fallback"));
                    }
                    Name {
                        key: Some(key.to_owned()),
                        text: fallback.trim().to_owned(),
                    }
                } else {
                    Name {
                        key: None,
                        text: value,
                    }
                };
                if let Some(label) = key.strip_prefix("Message.Notice.") {
                    let (tag, template) = label
                        .split_once('.')
                        .map_or((label, None), |(t, n)| (t, Some(n)));
                    let tag = resolve(tag, RuleKind::Tag)?;
                    let template = template.map(|s| resolve(s, RuleKind::Entity)).transpose()?;
                    style.notices.insert((tag, template), name);
                } else {
                    let (entries, symbol) =
                        if let Some(name) = key.strip_prefix("Message.OwnershipGained.") {
                            (&mut style.captures, Some(name))
                        } else {
                            (&mut style.names, key.strip_prefix("Name."))
                        };
                    let template = symbol
                        .and_then(|name| symbols.template(name))
                        .ok_or_else(|| err("unknown option or entity template"))?;
                    entries.insert(template.0, name);
                }
            }
        }
    }
    Ok(style)
}
