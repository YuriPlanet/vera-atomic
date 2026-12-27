// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Named, shared visual-only decal stages.
use super::{ShpDepthMode, VisualDef, resources};
use crate::ini::{Fields, IniError, diagnostic, required};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClipMark {
    pub art: String,
    pub frame: u32,
    pub max_height: Option<u16>,
    pub land: engine_schema::LandTypeMask,
    pub style: super::effects::SmudgeStyle,
}

pub(super) fn clip(
    source: &str,
    section: &mut crate::ini::Section,
    frames: u32,
    directional: bool,
) -> Result<Option<ClipMark>, IniError> {
    let fields = &mut section.fields;
    let name = &section.name;
    if !fields.keys().any(|k| k.starts_with("Smudge.")) {
        return Ok(None);
    }
    let art = required(fields, source, name, section.line, "Smudge.Art")?;
    let Some((at, text)) = fields.remove("Smudge.AtFrame") else {
        return Err(diagnostic(
            source,
            name,
            section.line,
            "missing Smudge.AtFrame",
        ));
    };
    let Some(frame) = text
        .parse::<u32>()
        .ok()
        .filter(|&n| n < frames && !directional)
    else {
        return Err(diagnostic(
            source,
            name,
            at,
            "Smudge.AtFrame requires a source frame in a non-directional clip",
        ));
    };
    let land = fields
        .remove("Smudge.Land")
        .map(|(line, text)| {
            text.parse()
                .map_err(|s: String| diagnostic(source, name, line, s))
        })
        .transpose()?
        .unwrap_or_default();
    let max_height = fields
        .contains_key("Smudge.MaxHeight")
        .then(|| {
            super::effects::bounded(fields, source, name, "Smudge.MaxHeight", 1u16, 1..=u16::MAX)
        })
        .transpose()?;
    let style = super::effects::smudge_style(fields, source, name)?;
    Ok(Some(ClipMark {
        art: art.to_ascii_lowercase(),
        frame,
        land,
        max_height,
        style,
    }))
}

pub(super) fn require_clip_art(
    source: &str,
    config: &mut super::VisualConfig,
) -> Result<(), IniError> {
    for clip in &config.animations.clips {
        let Some(mark) = &clip.smudge else { continue };
        let Some(range) = config.smudge_catalog.get(&mark.art) else {
            return Err(diagnostic(
                source,
                &format!("Animation:{}", clip.name),
                0,
                format!("unknown Smudge.Art {}", mark.art),
            ));
        };
        for def in &mut config.smudge_art[range.clone()] {
            def.optional = false;
        }
    }
    Ok(())
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    name: &str,
) -> Result<Vec<VisualDef>, IniError> {
    let images = required(fields, source, section, line, "Images")?;
    let names: Vec<_> = images.split(',').map(str::trim).collect();
    if names.is_empty() || names.len() > 16 || names.iter().any(|name| name.is_empty()) {
        return Err(diagnostic(
            source,
            section,
            line,
            "Images requires 1 to 16 nonempty asset names",
        ));
    }
    let palette = fields
        .remove("Palette")
        .ok_or_else(|| diagnostic(source, section, line, "missing Palette"))?;
    let anchor = fields.remove("Anchor");
    if let Some((key, (at, _))) = fields.iter().next() {
        return Err(diagnostic(
            source,
            section,
            *at,
            format!("unknown field {key}"),
        ));
    }
    names
        .into_iter()
        .map(|image| {
            let mut stage = Fields::new();
            stage.insert("Image".into(), (line, image.to_owned()));
            stage.insert("Palette".into(), palette.clone());
            if let Some(anchor) = &anchor {
                stage.insert("Anchor".into(), anchor.clone());
            }
            let mut def = resources::compile(&mut stage, source, section, line, name)?;
            def.optional = true;
            def.depth_mode = ShpDepthMode::Ground;
            Ok(def)
        })
        .collect()
}
