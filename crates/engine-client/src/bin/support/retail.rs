// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-owned retail archive stack and map loading.
use engine_assets::{ArchiveSource, DirectorySource, SharedBytes, mix_archive::MixArchive};
use engine_map::{MapError, retail::LoadedMap};
use engine_render_proto::terrain_art::TerrainArt;
use std::path::Path;
use std::sync::Arc;

#[path = "retail_art.rs"]
mod art;
#[path = "retail_config.rs"]
mod retail_config;
use retail_config::{ART_ARCHIVES, CHILD_ARCHIVES, OUTER_ARCHIVES, PATCH_ARCHIVES};

struct Sources {
    loose: DirectorySource,
    archives: Vec<MixArchive>,
    art_archives: Vec<MixArchive>,
    outer_count: usize,
}

/// An optional, already-open grid asset stack. Clones share the same archives.
#[derive(Clone)]
pub struct GridSources(Arc<Option<Sources>>);

impl ArchiveSource for GridSources {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        self.0
            .as_ref()
            .as_ref()
            .map_or(Ok(None), |source| source.read(name, max))
    }
}

pub fn open_grid_sources(root: Option<&Path>) -> Result<GridSources, MapError> {
    let Some(root) = root else {
        return Ok(GridSources(Arc::new(None)));
    };
    if !root
        .try_exists()
        .map_err(|e| err("asset directory", "source", e.to_string()))?
    {
        return Ok(GridSources(Arc::new(None)));
    }
    let mut sources = source_stack_inner(root, false)?;
    sources.extend_for_art()?;
    let cameo = sources.cameo_archives()?;
    sources.art_archives.extend(cameo);
    Ok(GridSources(Arc::new(Some(sources))))
}

pub fn open_audio_sources(asset_dir: &Path) -> Result<impl ArchiveSource, MapError> {
    source_stack(asset_dir)
}

pub struct RetailArt {
    pub terrain: TerrainArt,
    pub radar: Vec<[[u8; 3]; 2]>,
    sources: Sources,
}

impl RetailArt {
    pub fn source(&self) -> &impl ArchiveSource {
        &self.sources
    }

    /// Reuse this world's already-open asset stack and append optional language cameos.
    pub fn cameo_source(&self) -> Result<impl ArchiveSource + '_, MapError> {
        Ok(BorrowedCameos {
            base: &self.sources,
            archives: self.sources.cameo_archives()?,
        })
    }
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
        for archive in self.archives.iter().chain(&self.art_archives) {
            if let Some(v) = archive.read(name, max)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }
}

struct BorrowedCameos<'a> {
    base: &'a Sources,
    archives: Vec<MixArchive>,
}
impl ArchiveSource for BorrowedCameos<'_> {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        if let Some(value) = self.base.read(name, max)? {
            return Ok(Some(value));
        }
        for archive in &self.archives {
            if let Some(value) = archive.read(name, max)? {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }
}
impl Sources {
    fn cameo_archives(&self) -> Result<Vec<MixArchive>, MapError> {
        let mut result = Vec::new();
        for (parent_name, child_name) in
            [("langmd.mix", "cameomd.mix"), ("language.mix", "cameo.mix")]
        {
            let parent = self
                .loose
                .read(parent_name, 1024 * 1024 * 1024)
                .map_err(|error| err(parent_name, "source", error.to_string()))?
                .map(|bytes| {
                    MixArchive::from_shared(bytes)
                        .map_err(|error| err(parent_name, "MIX", error.to_string()))
                })
                .transpose()?;
            if let Some(child) = child_archive(&self.loose, parent.as_slice(), child_name)? {
                result.push(child);
            }
            if let Some(parent) = parent {
                result.push(parent);
            }
        }
        Ok(result)
    }

    fn extend_for_art(&mut self) -> Result<(), MapError> {
        let outer = &self.archives[self.archives.len() - self.outer_count..];
        let mut extra = Vec::new();
        for &name in ART_ARCHIVES {
            if let Some(archive) = child_archive(&self.loose, outer, name)? {
                extra.push(archive);
            }
        }
        self.art_archives = extra;
        Ok(())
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

fn child_archive(
    loose: &DirectorySource,
    outer: &[MixArchive],
    name: &str,
) -> Result<Option<MixArchive>, MapError> {
    if let Some(bytes) = loose
        .read(name, 1024 * 1024 * 1024)
        .map_err(|error| err(name, "source", error.to_string()))?
    {
        return MixArchive::from_shared(bytes)
            .map(Some)
            .map_err(|error| err(name, "MIX", error.to_string()));
    }
    let id = engine_assets::mix_hash::mix_hash(name);
    for package in outer {
        if let Some(child) = package
            .nested_archive_by_id(id)
            .map_err(|error| err(name, "MIX", error.to_string()))?
        {
            return Ok(Some(child));
        }
    }
    Ok(None)
}
fn source_stack(root: impl AsRef<Path>) -> Result<Sources, MapError> {
    source_stack_inner(root, true)
}

fn source_stack_inner(root: impl AsRef<Path>, require_outer: bool) -> Result<Sources, MapError> {
    let loose =
        DirectorySource::open(root).map_err(|e| err("asset directory", "source", e.to_string()))?;
    let mut outer = Vec::new();
    for &name in OUTER_ARCHIVES {
        let bytes = if require_outer {
            Some(need(&loose, name, 1024 * 1024 * 1024)?)
        } else {
            loose
                .read(name, 1024 * 1024 * 1024)
                .map_err(|e| err(name, "source", e.to_string()))?
        };
        if let Some(bytes) = bytes {
            outer
                .push(MixArchive::from_shared(bytes).map_err(|e| err(name, "MIX", e.to_string()))?);
        }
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
        if let Some(child) = child_archive(&loose, &outer, name)? {
            archives.push(child);
        }
    }
    let outer_count = outer.len();
    archives.extend(outer);
    Ok(Sources {
        loose,
        archives,
        art_archives: Vec::new(),
        outer_count,
    })
}
/// Open a named retail MIX entry and construct its conservative GroundTrack map.
pub fn load_retail_map(
    asset_dir: &Path,
    mix_name: &str,
    entry_name: &str,
) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    project_retail_entry(&sources, mix_name, entry_name)
}

pub fn load_retail_map_with_art(
    asset_dir: &Path,
    mix_name: &str,
    entry_name: &str,
) -> Result<(LoadedMap, RetailArt), MapError> {
    let sources = source_stack(asset_dir)?;
    let imported = project_retail_entry(&sources, mix_name, entry_name)?;
    attach_art(imported, sources)
}

/// Project explicitly selected retail objects as dynamic scenario occupants.
pub fn load_retail_scene_map(
    asset_dir: &Path,
    mix_name: &str,
    entry_name: &str,
    options: &engine_map::retail::ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    project_retail_entry_with_options(&sources, mix_name, entry_name, options)
}

pub fn load_retail_scene_map_with_art(
    asset_dir: &Path,
    mix_name: &str,
    entry_name: &str,
    options: &engine_map::retail::ProjectionOptions,
) -> Result<(LoadedMap, RetailArt), MapError> {
    let sources = source_stack(asset_dir)?;
    let imported = project_retail_entry_with_options(&sources, mix_name, entry_name, options)?;
    attach_art(imported, sources)
}
/// Open the normal mod/loose asset stack followed by verified retail cameo packs.
pub fn open_cameo_sources(asset_dir: &Path) -> Result<impl ArchiveSource + use<>, MapError> {
    let mut sources = source_stack(asset_dir)?;
    sources.extend_for_art()?;
    let cameo = sources.cameo_archives()?;
    sources.art_archives.extend(cameo);
    Ok(sources)
}
/// Reopen read-only sprite sources without decoding a second map or terrain atlas.
pub fn open_visual_sources(asset_dir: &Path) -> Result<impl ArchiveSource + use<>, MapError> {
    let mut sources = source_stack(asset_dir)?;
    sources.extend_for_art()?;
    Ok(sources)
}

fn attach_art(
    imported: LoadedMap,
    mut sources: Sources,
) -> Result<(LoadedMap, RetailArt), MapError> {
    sources.extend_for_art()?;
    let (terrain, radar) = art::decode_terrain_with_radar(&imported, &sources)?;
    Ok((
        imported,
        RetailArt {
            terrain,
            radar,
            sources,
        },
    ))
}

fn project_retail_entry(
    sources: &Sources,
    mix_name: &str,
    entry_name: &str,
) -> Result<LoadedMap, MapError> {
    project_retail_entry_with_options(
        sources,
        mix_name,
        entry_name,
        &engine_map::retail::ProjectionOptions::default(),
    )
}

fn project_retail_entry_with_options(
    sources: &Sources,
    mix_name: &str,
    entry_name: &str,
    options: &engine_map::retail::ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    let archive_bytes = need(&sources.loose, mix_name, 1024 * 1024 * 1024)?;
    let archive =
        MixArchive::from_shared(archive_bytes).map_err(|e| err(mix_name, "MIX", e.to_string()))?;
    let bytes = need(&archive, entry_name, 16 * 1024 * 1024)?;
    engine_map::retail::project_map_with_options(entry_name, &bytes, sources, options)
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

pub fn load_map_bytes_with_art(
    asset_dir: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<(LoadedMap, RetailArt), MapError> {
    let sources = source_stack(asset_dir)?;
    let imported = engine_map::retail::project_map(name, bytes, &sources)?;
    attach_art(imported, sources)
}
