// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict presentation-only fog styles and optional edge artwork.
use crate::ini::{Fields, IniError, diagnostic};
use engine_schema::{CounterId, Rules, Symbols, TagId};

/// Palette-independent masks can follow a template without replacing its artwork.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AlphaImage {
    pub image: String,
    pub optional: bool,
    pub offset: [i16; 2],
    pub facing_offset: u16,
    pub excluded: Option<TagId>,
    pub power: Option<(CounterId, CounterId, bool)>,
}

pub(super) fn alpha_image(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    rules: &Rules,
    symbols: &Symbols,
) -> Result<AlphaImage, IniError> {
    use crate::ini::{number, required};
    let image = required(fields, source, section, line, "Image")?;
    if !image.to_ascii_lowercase().ends_with(".shp") {
        return Err(diagnostic(
            source,
            section,
            line,
            "AlphaImage requires an indexed .shp mask",
        ));
    }
    let excluded = fields
        .remove("When.NotTag")
        .map(|(at, name)| {
            symbols
                .tag(&name)
                .ok_or_else(|| diagnostic(source, section, at, "unknown When.NotTag"))
        })
        .transpose()?;
    Ok(AlphaImage {
        image: image.to_ascii_lowercase(),
        optional: match fields.remove("Optional") {
            None => false,
            Some((_, v)) if v.eq_ignore_ascii_case("yes") => true,
            Some((_, v)) if v.eq_ignore_ascii_case("no") => false,
            Some((at, _)) => {
                return Err(diagnostic(
                    source,
                    section,
                    at,
                    "Optional requires yes or no",
                ));
            }
        },
        offset: [
            number(fields, source, section, "OffsetX", 0)?,
            number(fields, source, section, "OffsetY", 0)?,
        ],
        facing_offset: number(fields, source, section, "FacingOffset", 0)?,
        excluded,
        power: super::building::comparison(fields, source, section, line, rules, symbols, "When")?,
    })
}

#[derive(Clone, Debug)]
pub struct FogVisual {
    pub shroud_color: [u8; 3],
    pub fog_opacity: f32,
    pub shroud_image: Option<String>,
    pub fog_image: Option<String>,
    pub radar_offline_color: [u8; 3],
    pub(crate) shroud_location: Option<(String, usize)>,
    pub(crate) fog_location: Option<(String, usize)>,
}

impl PartialEq for FogVisual {
    fn eq(&self, other: &Self) -> bool {
        self.shroud_color == other.shroud_color
            && self.fog_opacity == other.fog_opacity
            && self.shroud_image == other.shroud_image
            && self.fog_image == other.fog_image
            && self.radar_offline_color == other.radar_offline_color
    }
}

impl Default for FogVisual {
    fn default() -> Self {
        Self {
            shroud_color: [0; 3],
            fog_opacity: 0.5,
            shroud_image: None,
            fog_image: None,
            radar_offline_color: [16, 24, 32],
            shroud_location: None,
            fog_location: None,
        }
    }
}

impl FogVisual {
    pub(crate) fn asset_error(&self, shroud: bool, issue: IniError) -> IniError {
        let location = if shroud {
            &self.shroud_location
        } else {
            &self.fog_location
        };
        let field = if shroud { "ShroudImage" } else { "FogImage" };
        match location {
            Some((source, line)) => diagnostic(
                source,
                "FogOfWar",
                *line,
                format!("{field}={}: {}", issue.source, issue.message),
            ),
            None => issue,
        }
    }
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<FogVisual, IniError> {
    let mut fog = FogVisual::default();
    fog.shroud_color =
        super::effects::color(fields, source, section, "ShroudColor", fog.shroud_color)?;
    fog.radar_offline_color = super::effects::color(
        fields,
        source,
        section,
        "RadarOfflineColor",
        fog.radar_offline_color,
    )?;
    if let Some((line, value)) = fields.remove("FogOpacity") {
        fog.fog_opacity = value
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && (0.0..=1.0).contains(n))
            .ok_or_else(|| {
                diagnostic(source, section, line, "FogOpacity must be between 0 and 1")
            })?;
    }
    for (key, image, location) in [
        (
            "ShroudImage",
            &mut fog.shroud_image,
            &mut fog.shroud_location,
        ),
        ("FogImage", &mut fog.fog_image, &mut fog.fog_location),
    ] {
        if let Some((line, value)) = fields.remove(key) {
            if value.is_empty() {
                return Err(diagnostic(
                    source,
                    section,
                    line,
                    format!("{key} cannot be empty"),
                ));
            }
            if !value
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("shp"))
            {
                return Err(diagnostic(
                    source,
                    section,
                    line,
                    format!("{key} requires a .shp asset"),
                ));
            }
            *image = Some(value);
            *location = Some((source.to_owned(), line));
        }
    }
    Ok(fog)
}
