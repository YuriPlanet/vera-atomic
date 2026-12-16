// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only theater registry and TMP terrain headers.
use crate::{
    MapError,
    native::{Sections, ini, value},
};
use engine_assets::{ArchiveSource, tmp_file::TmpFile};
use std::collections::BTreeMap;

/// One resolved tile family. Never used by the movement or hashing paths.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct TileMaterial {
    pub image: String,
    pub palette: String,
    pub variants: bool,
    pub seed: u32,
    /// Resolved binding in the visual shadow namespace, independent of the family-local seed.
    pub shadow: Option<u32>,
}
impl TileMaterial {
    pub fn valid(&self) -> bool {
        [&self.image, &self.palette].iter().all(|s| {
            valid_prefix(s)
                && s.rsplit_once('.').is_some_and(|(stem, ext)| {
                    !stem.is_empty()
                        && !ext.is_empty()
                        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                })
        })
    }
}
/// Index by anchor only. One object never changes profile inside its footprint.
pub type Biomes = BTreeMap<crate::CellCoord, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubtileHeader {
    pub terrain_type: u8,
    pub ramp_type: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TileFamily {
    Other,
    Cliff,
    Paving,
}
#[derive(Clone, Debug)]
pub struct Theater {
    tiles: Vec<Option<TileMaterial>>,
    pub biomes: Biomes,
    families: Vec<TileFamily>,
    sets: Vec<std::ops::Range<usize>>,
    extension: String,
    legacy: Vec<(i32, i32)>,
}
fn valid_prefix(prefix: &str) -> bool {
    prefix.len() <= 95
        && prefix
            .bytes()
            .all(|b| (b.is_ascii_graphic() || b == b' ') && !matches!(b, b'/' | b'\\' | b':'))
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
        let mut families = Vec::new();
        let mut sets = Vec::new();
        let mut family_sets = Vec::new();
        for (key, family) in [
            ("cliffset", TileFamily::Cliff),
            ("destroyablecliffs", TileFamily::Cliff),
            ("pavetile", TileFamily::Paving),
            ("miscpavetile", TileFamily::Paving),
        ] {
            if let Some(raw) = value(sections, "general", key) {
                let number: i32 = raw.parse().map_err(|_| {
                    MapError::new(source, "General", None, format!("invalid {key}"))
                })?;
                if !(-1..=65535).contains(&number) {
                    return Err(MapError::new(
                        source,
                        "General",
                        None,
                        format!("invalid {key}"),
                    ));
                }
                if number >= 0 {
                    family_sets.push((number as u32, family));
                }
            }
        }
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
            sets.push(tiles.len()..tiles.len() + count);
            let prefix = value(sections, &section, "filename").unwrap_or("");
            if prefix.len() > 63 || !valid_prefix(prefix) {
                return Err(MapError::new(
                    source,
                    &section,
                    None,
                    format!("invalid or oversized tile filename prefix: {prefix:?}"),
                ));
            }

            let mut family = TileFamily::Other;
            for &(set, candidate) in &family_sets {
                if set == ordinal {
                    if family != TileFamily::Other && family != candidate {
                        return Err(MapError::new(
                            source,
                            "General",
                            None,
                            "conflicting terrain families for TileSet",
                        ));
                    }
                    family = candidate;
                }
            }
            for i in 1..=count {
                tiles.push((!prefix.is_empty()).then(|| TileMaterial {
                    image: format!("{prefix}{i:02}.{extension}"),
                    palette: format!("iso{extension}.pal"),
                    variants: true,
                    seed: tiles.len() as u32,
                    shadow: Some(tiles.len() as u32),
                }));
                families.push(family);
            }
        }
        Ok(Self {
            tiles,
            biomes: Default::default(),
            families,
            sets,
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
    /// A converted scene needs only the material names of referenced tiles.
    pub fn material(&self, tile: usize) -> Option<&TileMaterial> {
        self.tiles.get(tile)?.as_ref()
    }
    pub fn from_materials(extension: &str, materials: Vec<TileMaterial>) -> Result<Self, MapError> {
        Self::validate_extension("materials", extension)?;
        if materials.len() > 65535 || materials.iter().any(|m| !m.valid()) {
            return Err(MapError::new(
                "map",
                "materials",
                None,
                "invalid tile reference",
            ));
        }
        Ok(Self {
            tiles: materials.into_iter().map(Some).collect(),
            extension: extension.into(),
            biomes: Default::default(),
            legacy: vec![],
            families: vec![],
            sets: vec![],
        })
    }
    pub fn filename(&self, tile: usize) -> Option<String> {
        Some(self.material(tile)?.image.clone())
    }
    pub(crate) fn tile_family(&self, tile: usize) -> TileFamily {
        self.families
            .get(tile)
            .copied()
            .unwrap_or(TileFamily::Other)
    }
    /// The already-validated current tile range for a numbered TileSet.
    pub fn tile_set(&self, ordinal: usize) -> Option<std::ops::Range<usize>> {
        self.sets.get(ordinal).cloned()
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

#[cfg(test)]
mod tests {
    use super::{Theater, TileFamily};

    #[test]
    fn family_sets_resolve_after_legacy_translation() {
        let ini = b"[General]\nCliffSet=1\nDestroyableCliffs=-1\nPaveTile=0\nMiscPaveTile=2\n[TileSet0000]\nTilesInSet=3\nLastTilesInSet=2\n[TileSet0001]\nTilesInSet=2\n[TileSet0002]\nTilesInSet=1\n";
        let theater = Theater::from_ini("theater", ini, "tem").unwrap();
        assert_eq!(
            theater.tile_family(theater.translate(2).unwrap() as usize),
            TileFamily::Cliff
        );
        assert_eq!(theater.tile_family(1), TileFamily::Paving);
        assert_eq!(theater.tile_family(5), TileFamily::Paving);
        assert!(Theater::from_ini("theater", b"[General]\nCliffSet=nope\n", "tem").is_err());
        assert!(
            Theater::from_ini(
                "theater",
                b"[General]\nCliffSet=0\nPaveTile=0\n[TileSet0000]\nTilesInSet=1\n",
                "tem"
            )
            .is_err()
        );
    }
}
