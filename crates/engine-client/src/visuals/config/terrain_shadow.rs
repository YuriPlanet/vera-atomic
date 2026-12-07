// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Strict Atomic-authored mappings from imported tile indices to shadow art.
use crate::ini::{self, IniError, diagnostic as error};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(crate) struct TerrainShadowDef {
    pub image: String,
    pub frame: u16,
    pub offset: [i32; 2],
    pub source: String,
    pub section: String,
    pub image_line: usize,
    pub frame_line: usize,
}

impl PartialEq for TerrainShadowDef {
    fn eq(&self, other: &Self) -> bool {
        self.image == other.image && self.frame == other.frame && self.offset == other.offset
    }
}
impl Eq for TerrainShadowDef {}

pub(super) fn compile(
    source: &str,
    sections: Vec<ini::Section>,
) -> Result<BTreeMap<u32, TerrainShadowDef>, IniError> {
    let mut result = BTreeMap::new();
    for mut section in sections {
        let name = section
            .name
            .strip_prefix("TerrainShadow:")
            .unwrap_or_default();
        if name.is_empty() || name.contains(':') {
            return Err(error(
                source,
                &section.name,
                section.line,
                "TerrainShadow requires a name",
            ));
        }
        let mut field = |key: &str| {
            section.fields.remove(key).ok_or_else(|| {
                error(
                    source,
                    &section.name,
                    section.line,
                    format!("missing {key}"),
                )
            })
        };
        let (tile_line, tile) = field("TileIndex")?;
        let tile: u32 = tile
            .parse()
            .ok()
            .filter(|value| *value < 65535)
            .ok_or_else(|| {
                error(
                    source,
                    &section.name,
                    tile_line,
                    "TileIndex must be 0..65534",
                )
            })?;
        let (image_line, image) = field("Image")?;
        if image.is_empty()
            || image.len() > 255
            || !image.to_ascii_lowercase().ends_with(".shp")
            || !image
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b'\\' | b':'))
        {
            return Err(error(
                source,
                &section.name,
                image_line,
                "Image requires an SHP asset name",
            ));
        }
        let (frame_line, frame) = field("Frame")?;
        let frame: u16 = frame
            .parse()
            .map_err(|_| error(source, &section.name, frame_line, "Frame must be 0..65535"))?;
        let (offset_line, offset) = field("Offset")?;
        let offset: [i32; 2] = offset
            .split_once(',')
            .and_then(|(x, y)| Some([x.trim().parse().ok()?, y.trim().parse().ok()?]))
            .filter(|offset: &[i32; 2]| offset.iter().all(|value| value.unsigned_abs() <= 8192))
            .ok_or_else(|| {
                error(
                    source,
                    &section.name,
                    offset_line,
                    "Offset requires two integers in -8192..8192",
                )
            })?;
        if let Some((key, (line, _))) = section.fields.into_iter().next() {
            return Err(error(
                source,
                &section.name,
                line,
                format!("unknown field {key}"),
            ));
        }
        if result
            .insert(
                tile,
                TerrainShadowDef {
                    image,
                    frame,
                    offset,
                    source: source.into(),
                    section: section.name.clone(),
                    image_line,
                    frame_line,
                },
            )
            .is_some()
        {
            return Err(error(
                source,
                &section.name,
                tile_line,
                format!("duplicate TileIndex {tile}"),
            ));
        }
    }
    Ok(result)
}
