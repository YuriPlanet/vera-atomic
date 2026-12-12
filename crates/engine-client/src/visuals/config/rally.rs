// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored factory rally line and endpoint appearance, in projected world pixels.
use super::effects;
use crate::ini::{Fields, IniError, diagnostic};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RallyStyle {
    /// None uses the observer's house color, with `fallback_color` as a fallback.
    pub color: Option<[u8; 3]>,
    pub fallback_color: [u8; 3],
    pub outline_color: [u8; 3],
    pub dash_length: u16,
    pub gap_length: u16,
    pub line_width: u8,
    pub outline_width: u8,
    pub flag_height: u8,
    pub flag_width: u8,
    pub pole_width: u8,
    pub phase_step: u8,
}

pub(crate) fn parse(source: &str, mut fields: Fields) -> Result<RallyStyle, IniError> {
    let section = "RallyLine";
    let color = match fields.remove("Color") {
        None => None,
        Some((_, value)) if value == "House" => None,
        Some((at, value)) => Some(effects::rgb_hex(&value).ok_or_else(|| {
            diagnostic(
                source,
                section,
                at,
                "Color requires House or an RGB hex color",
            )
        })?),
    };
    let style = RallyStyle {
        color,
        fallback_color: effects::color(
            &mut fields,
            source,
            section,
            "FallbackColor",
            [255, 208, 38],
        )?,
        outline_color: effects::color(&mut fields, source, section, "OutlineColor", [0, 0, 0])?,
        dash_length: effects::bounded(&mut fields, source, section, "DashLength", 5, 1..=128)?,
        gap_length: effects::bounded(&mut fields, source, section, "GapLength", 3, 1..=128)?,
        line_width: effects::bounded(&mut fields, source, section, "LineWidth", 2, 1..=16)?,
        outline_width: effects::bounded(&mut fields, source, section, "OutlineWidth", 1, 0..=8)?,
        flag_height: effects::bounded(&mut fields, source, section, "FlagHeight", 12, 1..=128)?,
        flag_width: effects::bounded(&mut fields, source, section, "FlagWidth", 8, 1..=128)?,
        pole_width: effects::bounded(&mut fields, source, section, "PoleWidth", 2, 1..=16)?,
        phase_step: effects::bounded(&mut fields, source, section, "PhaseStep", 1, 0..=128)?,
    };
    if let Some((key, (at, _))) = fields.iter().next() {
        return Err(diagnostic(
            source,
            section,
            *at,
            format!("unknown field {key}"),
        ));
    }
    Ok(style)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn style_accepts_authored_values_and_rejects_invalid_fields() {
        let section = crate::ini::sections("test", "[RallyLine]\nColor=#123456\nDashLength=9\n", 1)
            .unwrap()
            .remove(0);
        let style = parse("test", section.fields).unwrap();
        assert_eq!(style.color, Some([18, 52, 86]));
        assert_eq!(style.dash_length, 9);
        for text in ["GapLength=0", "Color=no", "FlagWidth=200", "Typo=1"] {
            let section = crate::ini::sections("test", &format!("[RallyLine]\n{text}"), 1)
                .unwrap()
                .remove(0);
            assert!(parse("test", section.fields).is_err());
        }
    }
}
