// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-owned retail archive stack and map loading.
use engine_assets::{ArchiveSource, DirectorySource, SharedBytes, mix_archive::MixArchive};
use engine_map::{MapError, retail::LoadedMap};
use std::path::Path;

#[path = "retail_config.rs"]
mod retail_config;
use retail_config::{CHILD_ARCHIVES, OUTER_ARCHIVES, PATCH_ARCHIVES};

struct Sources {
    loose: DirectorySource,
    archives: Vec<MixArchive>,
}
impl ArchiveSource for Sources {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        if let Some(v) = self.loose.read(name, max)? {
            return Ok(Some(v));
        }
        for archive in &self.archives {
            if let Some(v) = archive.read(name, max)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }
}
fn err(source: &str, section: &str, msg: impl Into<String>) -> MapError {
    MapError {
        source: source.to_owned(),
        section: section.to_owned(),
        cell: None,
        reason: msg.into(),
    }
}
fn need(source: &impl ArchiveSource, name: &str, max: usize) -> Result<SharedBytes, MapError> {
    source
        .read(name, max)
        .map_err(|e| err(name, "source", e.to_string()))?
        .ok_or_else(|| err(name, "source", "asset not found"))
}
fn source_stack(root: impl AsRef<Path>) -> Result<Sources, MapError> {
    let loose =
        DirectorySource::open(root).map_err(|e| err("asset directory", "source", e.to_string()))?;
    let mut outer = Vec::new();
    for &name in OUTER_ARCHIVES {
        let b = need(&loose, name, 1024 * 1024 * 1024)?;
        outer.push(MixArchive::from_shared(b).map_err(|e| err(name, "MIX", e.to_string()))?);
    }
    let mut archives = Vec::new();
    // The shipped YR patch overrides entries from the base archives; loose
    // files remain first. Other mod archive precedence is outside M1.
    for &name in PATCH_ARCHIVES {
        if let Some(patch) = loose
            .read(name, 1024 * 1024 * 1024)
            .map_err(|e| err(name, "source", e.to_string()))?
        {
            archives
                .push(MixArchive::from_shared(patch).map_err(|e| err(name, "MIX", e.to_string()))?);
        }
    }
    for &name in CHILD_ARCHIVES {
        if let Some(b) = loose
            .read(name, 1024 * 1024 * 1024)
            .map_err(|e| err(name, "source", e.to_string()))?
        {
            archives.push(MixArchive::from_shared(b).map_err(|e| err(name, "MIX", e.to_string()))?);
            continue;
        }
        for outer_mix in &outer {
            if let Some(child) = outer_mix
                .nested_archive_by_id(engine_assets::mix_hash::mix_hash(name))
                .map_err(|e| err(name, "MIX", e.to_string()))?
            {
                archives.push(child);
                break;
            }
        }
    }
    archives.extend(outer);
    Ok(Sources { loose, archives })
}
/// Open a named retail MIX entry and construct its conservative GroundTrack map.
pub fn load_retail_map(
    asset_dir: &Path,
    mix_name: &str,
    entry_name: &str,
) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    let archive_bytes = need(&sources.loose, mix_name, 1024 * 1024 * 1024)?;
    let archive =
        MixArchive::from_shared(archive_bytes).map_err(|e| err(mix_name, "MIX", e.to_string()))?;
    let bytes = need(&archive, entry_name, 16 * 1024 * 1024)?;
    engine_map::retail::project_map(entry_name, &bytes, &sources)
}

/// Project a loose map file using the same asset resolution as MIX entries.
pub fn load_loose_map(asset_dir: &Path, map_path: &Path) -> Result<LoadedMap, MapError> {
    use std::io::Read;
    let source = map_path.to_string_lossy();
    let sources = source_stack(asset_dir)?;
    let file = std::fs::File::open(map_path).map_err(|e| err(&source, "source", e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| err(&source, "source", e.to_string()))?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(err(&source, "source", "map exceeds size limit"));
    }
    engine_map::retail::project_map(&source, &bytes, &sources)
}

#[cfg(test)]
#[path = "retail_tests.rs"]
mod tests;
/// Project the exact map bytes captured at the launch boundary.
pub fn load_map_bytes(asset_dir: &Path, name: &str, bytes: &[u8]) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    engine_map::retail::project_map(name, bytes, &sources)
}
