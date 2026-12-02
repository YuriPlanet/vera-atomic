// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only theater registry and TMP terrain headers.
use crate::{
    MapError,
    native::{Sections, ini, value},
};
use engine_assets::{ArchiveSource, tmp_file::TmpFile};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubtileHeader {
    pub terrain_type: u8,
    pub ramp_type: u8,
}
#[derive(Clone, Debug)]
pub struct Theater {
    tiles: Vec<Option<(Arc<str>, usize)>>,
    extension: String,
    legacy: Vec<(i32, i32)>,
}
impl Theater {
    /// Parse numbered TileSet sections and their legacy index translation.
    pub fn from_ini(source: &str, bytes: &[u8], extension: &str) -> Result<Self, MapError> {
        Self::validate_extension(source, extension)?;
        let sections = ini(bytes, source)?;
        Self::from_sections(source, &sections, extension)
    }

    fn validate_extension(source: &str, extension: &str) -> Result<(), MapError> {
        if extension.is_empty()
            || extension.len() > 8
            || !extension.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(MapError::new(
                source,
                "Theater",
                None,
                "invalid TMP extension",
            ));
        }
        Ok(())
    }

    pub(crate) fn from_sections(
        source: &str,
        sections: &Sections,
        extension: &str,
    ) -> Result<Self, MapError> {
        Self::validate_extension(source, extension)?;
        let mut tiles = Vec::new();
        let mut legacy = Vec::new();
        let mut cursor = 0i32;
        for ordinal in 0..=65535u32 {
            let section = format!("tileset{ordinal:04}");
            let Some(count) = value(sections, &section, "tilesinset") else {
                break;
            };
            let count: i32 = count
                .parse()
                .map_err(|_| MapError::new(source, &section, None, "invalid TilesInSet"))?;
            if count == -1 {
                break;
            }
            let previous: i32 = value(sections, &section, "lasttilesinset")
                .unwrap_or("-1")
                .parse()
                .map_err(|_| MapError::new(source, &section, None, "invalid LastTilesInSet"))?;
            if previous != -1 && previous != count {
                let boundary = cursor.checked_add(previous).ok_or_else(|| {
                    MapError::new(source, &section, None, "legacy index overflow")
                })?;
                let delta = count.checked_sub(previous).ok_or_else(|| {
                    MapError::new(source, &section, None, "legacy index overflow")
                })?;
                legacy.push((boundary, delta));
                cursor = boundary;
            } else {
                cursor = cursor.checked_add(count).ok_or_else(|| {
                    MapError::new(source, &section, None, "legacy index overflow")
                })?;
            }
            let count = usize::try_from(count).unwrap_or(0);
            if tiles.len().saturating_add(count) > 65535 {
                return Err(MapError::new(source, &section, None, "too many tiles"));
            }
            let prefix = value(sections, &section, "filename").unwrap_or("");
            if prefix.len() > 63
                || !prefix.bytes().all(|b| {
                    (b.is_ascii_graphic() || b == b' ') && !matches!(b, b'/' | b'\\' | b':')
                })
            {
                return Err(MapError::new(
                    source,
                    &section,
                    None,
                    format!("invalid or oversized tile filename prefix: {prefix:?}"),
                ));
            }
            let prefix: Arc<str> = Arc::from(prefix);
            for i in 1..=count {
                tiles.push((!prefix.is_empty()).then(|| (prefix.clone(), i)));
            }
        }
        Ok(Self {
            tiles,
            legacy,
            extension: extension.to_owned(),
        })
    }
    /// Translate a map tile index using the theater's LastTilesInSet table.
    pub fn translate(&self, raw: i32) -> Result<i32, MapError> {
        if raw == 65535 {
            return Ok(raw);
        }
        let mut translated = raw;
        for &(boundary, delta) in &self.legacy {
            if boundary > raw {
                break;
            }
            translated = translated.checked_add(delta).ok_or_else(|| {
                MapError::new("theater", "TileSet", None, "translated tile overflow")
            })?;
        }
        Ok(translated)
    }
    pub fn filename(&self, tile: usize) -> Option<String> {
        self.tiles
            .get(tile)?
            .as_ref()
            .map(|(prefix, i)| format!("{prefix}{i:02}.{}", self.extension))
    }
    /// The validated theater suffix shared by TMP filenames and ISO palettes.
    pub fn extension(&self) -> &str {
        &self.extension
    }
    pub fn len(&self) -> usize {
        self.tiles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
    /// Resolve one TMP file and read just its per-subtile terrain headers.
    pub fn read_subtiles(
        &self,
        source: &impl ArchiveSource,
        tile: usize,
    ) -> Result<Vec<Option<SubtileHeader>>, MapError> {
        let name = self.filename(tile).ok_or_else(|| {
            MapError::new(
                "theater",
                "TileSet",
                None,
                format!("no filename for tile {tile}"),
            )
        })?;
        let bytes = source
            .read(&name, 16 * 1024 * 1024)
            .map_err(|e| MapError::new(&name, "TMP", None, e.to_string()))?
            .ok_or_else(|| MapError::new(&name, "TMP", None, "asset not found"))?;
        let rows = TmpFile::terrain_headers_from_bytes(&bytes)
            .map_err(|e| MapError::new(&name, "TMP", None, e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|row| {
                row.map(|(terrain_type, ramp_type)| SubtileHeader {
                    terrain_type,
                    ramp_type,
                })
            })
            .collect())
    }
}
