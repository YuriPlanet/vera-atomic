// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Native, presentation-only composable entity state effects.
use crate::ini::{IniError, Section, diagnostic};
use engine_schema::{CounterId, RuleKind, Rules, StatusId, Symbols, TagId};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(feature = "window"), allow(dead_code))]
pub(crate) struct StateStyle {
    pub tag: Option<TagId>,
    pub status: Option<StatusId>,
    pub owner_compare: Option<(CounterId, CounterId, bool)>,
    pub tint: [f32; 3],
    pub brightness: f32,
    pub pulse: Option<(u16, u16)>,
}

pub(super) fn compile(
    source: &str,
    sections: Vec<Section>,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<Vec<Vec<StateStyle>>, IniError> {
    let mut result = vec![Vec::new(); rules.templates().len()];
    for mut entry in sections {
        let section = entry.name.as_str();
        let (template, _name) = section
            .strip_prefix("StateTint:")
            .and_then(|s| s.split_once(':'))
            .filter(|(template, name)| {
                !template.is_empty() && !name.is_empty() && !name.contains(':')
            })
            .ok_or_else(|| {
                diagnostic(
                    source,
                    section,
                    entry.line,
                    "StateTint requires template and name",
                )
            })?;
        let template = symbols
            .template(template)
            .ok_or_else(|| diagnostic(source, section, entry.line, "unknown StateTint template"))?;
        let fields = &mut entry.fields;
        let tag = fields
            .remove("When.Tag")
            .map(|(at, name)| {
                symbols
                    .tag(&name)
                    .ok_or_else(|| diagnostic(source, section, at, "unknown When.Tag"))
            })
            .transpose()?;
        let status = fields
            .remove("When.Status")
            .map(|(at, name)| {
                symbols
                    .iter()
                    .find(|item| item.kind == RuleKind::Status && item.name == name)
                    .map(|item| StatusId(item.id))
                    .ok_or_else(|| diagnostic(source, section, at, "unknown When.Status"))
            })
            .transpose()?;
        let owner_compare = super::building::comparison(
            fields, source, section, entry.line, rules, symbols, "When",
        )?;
        if tag.is_none() && status.is_none() && owner_compare.is_none() {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "StateTint requires a condition",
            ));
        }
        let tint = if let Some((at, text)) = fields.remove("Color") {
            super::effects::rgb_hex(&text)
                .ok_or_else(|| diagnostic(source, section, at, "Color requires RGB hex"))?
                .map(|c| f32::from(c) / 255.0)
        } else {
            [1.0; 3]
        };
        let brightness = if let Some((at, text)) = fields.remove("Brightness") {
            text.parse::<f32>()
                .ok()
                .filter(|n| n.is_finite() && (0.0..=2.0).contains(n))
                .ok_or_else(|| diagnostic(source, section, at, "Brightness must be within 0..2"))?
        } else {
            1.0
        };
        let parse_tick = |item: Option<(usize, String)>,
                          key: &str|
         -> Result<Option<u16>, IniError> {
            item.map(|(at, text)| {
                text.parse::<u16>()
                    .ok()
                    .filter(|n| (1..=600).contains(n))
                    .ok_or_else(|| diagnostic(source, section, at, format!("{key} must be 1..600")))
            })
            .transpose()
        };
        let period = parse_tick(fields.remove("Pulse.Period"), "Pulse.Period")?;
        let on = parse_tick(fields.remove("Pulse.On"), "Pulse.On")?;
        let pulse = match (period, on) {
            (None, None) => None,
            (Some(period), Some(on)) if on < period => Some((period, on)),
            _ => {
                return Err(diagnostic(
                    source,
                    section,
                    entry.line,
                    "Pulse.Period and Pulse.On required; On must be less than Period",
                ));
            }
        };
        if let Some((key, (at, _))) = fields.iter().next() {
            return Err(diagnostic(
                source,
                section,
                *at,
                format!("unknown field {key}"),
            ));
        }
        let styles = &mut result[template.0 as usize];
        if styles.len() >= 16 {
            return Err(diagnostic(
                source,
                section,
                entry.line,
                "maximum 16 state tints per template",
            ));
        }
        styles.push(StateStyle {
            tag,
            status,
            owner_compare,
            tint,
            brightness,
            pulse,
        });
    }
    Ok(result)
}
