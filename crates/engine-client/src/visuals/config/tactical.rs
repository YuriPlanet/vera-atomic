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
pub(crate) struct TacticalStyle {
    pub cheer: Option<Gesture>,
    pub(crate) removals: crate::presentation::RemovalFilter,
    pub public_clocks: BTreeMap<u32, String>,
    pub receipts: BTreeMap<u32, (u32, Vec<u32>)>,
    pub combine: u64,
    pub lifetime: u64,
    pub positive: [u8; 3],
    pub negative: [u8; 3],
    pub rings: BTreeMap<u32, RangeStyle>,
    pub radar_events: Vec<u32>,
    pub pulse_ticks: u64,
    pub suppress_ticks: u64,
    pub radius: u16,
    pub pulse_color: [u8; 3],
    pub spin: u16,
    pub placement: Option<super::OverlayArt>,
    pub click_ms: u64,
    pub click_start: u8,
    pub click_end: u8,
    pub width: u8,
    pub endpoint: u8,
    pub line_ticks: u64,
    pub link_ticks: u64,
    pub link_color: [u8; 3],
    pub moves: [u8; 3],
    pub attacks: [u8; 3],
    pub groups: bool,
    pub group_x: i16,
    pub group_y: i16,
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
        for name in self.names.values_mut() {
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
    let mut style = TacticalStyle {
        link_ticks: bounded(&mut fields, source, section, "LinkTicks", 0, 0..=3600)?,
        link_color: color(&mut fields, source, section, "LinkColor", [255; 3])?,
        cheer,
        public_clocks: BTreeMap::new(),
        receipts: BTreeMap::new(),
        rings: BTreeMap::new(),
        combine: bounded(&mut fields, source, section, "AmountInterval", 18, 1..=3600)?,
        lifetime: bounded(&mut fields, source, section, "AmountTicks", 75, 1..=3600)?,
        positive: color(&mut fields, source, section, "AmountCredit", [0, 255, 0])?,
        negative: color(&mut fields, source, section, "AmountDebit", [255, 0, 0])?,
        removals: crate::presentation::RemovalFilter::parse(&mut fields, source, section, symbols)?,
        pulse_ticks: bounded(&mut fields, source, section, "RadarVisible", 200, 1..=3600)?,
        suppress_ticks: bounded(&mut fields, source, section, "RadarSuppress", 400, 0..=3600)?,
        radius: bounded(&mut fields, source, section, "RadarDistance", 8, 0..=256)?,
        pulse_color: color(&mut fields, source, section, "RadarColor", [255, 40, 10])?,
        spin: bounded(
            &mut fields,
            source,
            section,
            "RadarRotationMilli",
            50,
            0..=1000,
        )?,
        placement: match (fields.remove("PlaceImage"), fields.remove("PlacePalette")) {
            (None, None) => None,
            (Some((_, image)), Some((_, palette))) => Some(super::OverlayArt { image, palette }),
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
        tip_border: color(&mut fields, source, section, "TipBorder", [209, 173, 77])?,
        tip_text: color(&mut fields, source, section, "TipText", [255, 240, 145])?,
        group_color: color(&mut fields, source, section, "GroupColor", [240, 248, 64])?,
        group_fill: color(&mut fields, source, section, "GroupFill", [0; 3])?,
        radar_events: Vec::new(),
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
            "RadarEvent" => {
                for name in value.split(',').map(str::trim) {
                    let template = resolve(name, RuleKind::Entity)?;
                    if style.radar_events.len() >= 16 {
                        return Err(err("RadarEvent accepts at most 16 templates"));
                    }
                    if !style.radar_events.contains(&template) {
                        style.radar_events.push(template);
                    }
                }
            }
            _ => {
                let template = key
                    .strip_prefix("Name.")
                    .and_then(|name| symbols.template(name))
                    .ok_or_else(|| err("unknown option or entity template"))?;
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
                style.names.insert(template.0, name);
            }
        }
    }
    Ok(style)
}
