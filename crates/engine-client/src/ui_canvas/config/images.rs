// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::values::*;
use crate::ini::{Fields, IniError};
use crate::ui_canvas::{ImageMode, ImageSpec};
use std::collections::BTreeMap;

pub(super) fn accent_source(
    source: &str,
    section: &str,
    line: usize,
    value: &str,
    has_accent: bool,
) -> Result<[u8; 3], IniError> {
    let rgb: [u8; 3] = tuple(value, source, section, line, "AccentFrom")?;
    if !has_accent || (rgb[0] == rgb[1] && rgb[1] == rgb[2]) {
        return Err(fail(
            source,
            section,
            line,
            "AccentFrom requires Accent and a chromatic source",
        ));
    }
    Ok(rgb)
}

pub(super) fn parse(
    fields: &mut Fields,
    source: &str,
    section: &str,
    at: usize,
) -> Result<ImageSpec, IniError> {
    let archive = field(fields, "Archive").map(|(_, value)| value);
    let image_field = field(fields, "Image");
    let palette_field = field(fields, "Palette");
    let image_line = image_field.as_ref().map(|(line, _)| *line);
    let palette_line = palette_field.as_ref().map(|(line, _)| *line);
    let image = image_field.map(|(_, value)| value);
    let palette = palette_field.map(|(_, value)| value);
    if [&archive, &image, &palette]
        .into_iter()
        .flatten()
        .any(|s| s.is_empty() || s.len() > 512)
    {
        return Err(fail(source, section, at, "invalid image source"));
    }
    let embedded = image
        .as_ref()
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".pcx"));
    if embedded && palette.is_some() {
        return Err(fail(
            source,
            section,
            at,
            "PCX images use their embedded palette",
        ));
    }
    if !embedded && image.is_some() != palette.is_some() {
        return Err(fail(
            source,
            section,
            image_line.or(palette_line).unwrap_or(at),
            "Image and Palette must be provided together",
        ));
    }
    if archive
        .as_ref()
        .is_some_and(|s| list(s).len() > 16 || s.split(',').any(|part| part.trim().is_empty()))
    {
        return Err(fail(source, section, at, "invalid Archive list"));
    }
    let frame = integer(fields, source, section, "Frame", 0u32)?;
    if frame > 4095 {
        return Err(fail(source, section, at, "Frame exceeds limit"));
    }
    if embedded && frame != 0 {
        return Err(fail(source, section, at, "PCX images have one frame"));
    }
    let mode = match value(fields, "Mode", "Image").as_str() {
        "Native" => ImageMode::Native,
        "Image" => ImageMode::Image,
        "TileX" => ImageMode::TileX,
        "TileXInset" => ImageMode::TileXInset,
        "TileY" => ImageMode::TileY,
        "NineSlice" => ImageMode::NineSlice,
        "SplitStretchX" => ImageMode::SplitStretchX,
        _ => return Err(fail(source, section, at, "invalid Mode")),
    };
    let insets = if let Some((line, value)) = field(fields, "Insets") {
        tuple(&value, source, section, line, "Insets")?
    } else {
        [0; 4]
    };
    if insets.iter().any(|&v: &u32| v > 4096) {
        return Err(fail(source, section, at, "Insets exceed limit"));
    }
    let fallback_color = field(fields, "FallbackColor")
        .map(|(line, value)| tuple(&value, source, section, line, "FallbackColor"))
        .transpose()?;
    let accent = field(fields, "Accent")
        .map(|(line, value)| tuple(&value, source, section, line, "Accent"))
        .transpose()?;
    let accent_from = field(fields, "AccentFrom")
        .map(|(line, value)| accent_source(source, section, line, &value, accent.is_some()))
        .transpose()?;
    let tint = field(fields, "Tint")
        .map(|(line, value)| tuple(&value, source, section, line, "Tint"))
        .transpose()?;
    if image.is_none() && fallback_color.is_none() {
        return Err(fail(source, section, at, "Image or FallbackColor required"));
    }
    Ok(ImageSpec {
        archive,
        image,
        palette,
        frame,
        mode,
        insets,
        fallback_color,
        accent,
        accent_from,
        tint,
    })
}

pub(super) fn image_ref(
    fields: &mut Fields,
    key: &str,
    images: &BTreeMap<String, ImageSpec>,
    source: &str,
    section: &str,
) -> Result<Option<ImageSpec>, IniError> {
    field(fields, key)
        .map(|(line, name)| {
            images
                .get(&name)
                .cloned()
                .ok_or_else(|| fail(source, section, line, format!("unknown UiImage {name}")))
        })
        .transpose()
}
