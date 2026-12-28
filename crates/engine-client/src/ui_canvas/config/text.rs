// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    values::*,
    widgets::{Location, counter},
};
use crate::{
    ini::{Fields, IniError},
    ui_canvas::*,
};
use engine_schema::{RuleKind, Symbols};

pub(super) fn parse(
    fields: &mut Fields,
    symbols: &Symbols,
    optional: bool,
    location: Location<'_>,
) -> Result<Widget, IniError> {
    let Location {
        source,
        section,
        line: at,
    } = location;
    let (line, raw) = needed(fields, source, section, at, "Value")?;
    let text_value = if raw == "MatchTime" {
        TextValue::MatchTime
    } else if let Some(names) = raw
        .strip_prefix("RouteActivity(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let mut tags = Vec::new();
        for name in names.split(',').map(str::trim) {
            let tag = engine_schema::TagId(reference(
                symbols,
                RuleKind::Tag,
                name,
                source,
                section,
                line,
            )?);
            if tags.len() >= engine_sim::Sim::MAX_ROUTE_ACTIVITY_TAGS || tags.contains(&tag) {
                return Err(fail(
                    source,
                    section,
                    line,
                    "RouteActivity requires 1..16 distinct tags",
                ));
            }
            tags.push(tag);
        }
        TextValue::RouteActivity(tags)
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
    if format.len() > 256 || !(format.contains("{value}") || format.contains("{other-value}")) {
        return Err(fail(
            source,
            section,
            at,
            "Format must contain {value} or {other-value}",
        ));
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
    let routes = matches!(text_value, TextValue::RouteActivity(_));
    if routes && compare.is_some() {
        return Err(fail(
            source,
            section,
            at,
            "RouteActivity already supplies the total",
        ));
    }
    let pair = routes || compare.is_some();
    if (format.contains("{other}") || format.contains("{other-value}")) && !pair {
        return Err(fail(
            source,
            section,
            at,
            "Format {other} or {other-value} requires a second value",
        ));
    }
    if matches!(text_value, TextValue::MatchTime) && format.contains("{other-value}") {
        return Err(fail(
            source,
            section,
            at,
            "Format {other-value} requires numeric counters",
        ));
    }
    let preference = field(fields, "Preference")
        .map(|(line, name)| match name.as_str() {
            "RouteActivity" => Ok(UserReadout::RouteActivity),
            "PowerBalance" => Ok(UserReadout::PowerBalance),
            _ => Err(fail(source, section, line, "invalid readout Preference")),
        })
        .transpose()?;
    let color_key = |fields: &mut Fields, key: &str| {
        let (line, raw) = needed(fields, source, section, at, key)?;
        tuple(&raw, source, section, line, key)
    };
    let bands = if let Some((line, raw)) = field(fields, "Ratio") {
        let bad = || {
            fail(
                source,
                section,
                line,
                "Ratio requires two values and ordered AtMost or Above percent thresholds",
            )
        };
        let parts = raw.split(',').map(str::trim).collect::<Vec<_>>();
        let [test, warn, critical] = parts.as_slice() else {
            return Err(bad());
        };
        let pct = |s: &str| {
            s.strip_suffix('%')
                .and_then(|v| v.parse::<u16>().ok())
                .ok_or_else(bad)
        };
        let warning = pct(warn)?;
        let critical = pct(critical)?;
        if !pair || matches!(text_value, TextValue::MatchTime) {
            return Err(bad());
        }
        let test = match *test {
            "AtMost" if warning > critical => RatioTest::AtMost,
            "Above" if warning < critical => RatioTest::Above,
            _ => return Err(bad()),
        };
        Some(TextBands {
            test,
            warning,
            critical,
            warning_color: color_key(fields, "WarningColor")?,
            critical_color: color_key(fields, "CriticalColor")?,
            zero_color: field(fields, "ZeroColor")
                .map(|(n, s)| tuple(&s, source, section, n, "ZeroColor"))
                .transpose()?,
        })
    } else {
        None
    };
    let offline = if let Some((n, raw)) = field(fields, "OfflineCounter") {
        let flag = counter(&raw, optional, symbols, source, section, n)?;
        let (at, text) = needed(fields, source, section, n, "OfflineText")?;
        if text.is_empty() || text.len() > 128 {
            return Err(fail(source, section, at, "invalid OfflineText"));
        }
        Some(OfflineText {
            flag,
            text,
            color: color_key(fields, "OfflineColor")?,
        })
    } else {
        None
    };
    let color = field(fields, "Color")
        .map(|(line, raw)| tuple(&raw, source, section, line, "Color"))
        .transpose()?;
    let below_color = field(fields, "BelowColor")
        .map(|(line, raw)| tuple(&raw, source, section, line, "BelowColor"))
        .transpose()?;
    if below_color.is_some()
        && (bands.is_some() || compare.is_none() || !matches!(text_value, TextValue::Counter(_)))
    {
        return Err(fail(
            source,
            section,
            at,
            "BelowColor requires two counters and no Ratio",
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
    let font = match value(fields, "FontRole", "Body").as_str() {
        "Body" => FontRole::Body,
        "Funds" => FontRole::Funds,
        "Countdown" => FontRole::Countdown,
        "Shortcut" => FontRole::Shortcut,
        "Group" => FontRole::Group,
        _ => return Err(fail(source, section, at, "invalid FontRole")),
    };
    Ok(Widget::CounterText(CounterText {
        font,
        fit_width: boolean(fields, source, section, "FitWidth", false)?,
        preference,
        bands,
        offline,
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
    }))
}
