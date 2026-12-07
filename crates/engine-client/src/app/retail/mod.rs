// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-owned retail archive stack and map loading.
use engine_assets::{ArchiveSource, DirectorySource, SharedBytes, mix_archive::MixArchive};
use engine_map::{MapError, retail::LoadedMap};
use engine_render_proto::terrain_art::TerrainArt;
use std::path::Path;
use std::sync::{Arc, OnceLock};

mod art;
mod config;
mod lighting;
mod terrain_shadows;
use config::{ART_ARCHIVES, CHILD_ARCHIVES, OUTER_ARCHIVES, PATCH_ARCHIVES};
pub use terrain_shadows::TerrainShadows;

struct Sources {
    loose: DirectorySource,
    archives: Vec<MixArchive>,
    art_archives: Vec<MixArchive>,
    outer_count: usize,
}

/// A shared source stack; loose files are still read afresh on each lookup.
#[derive(Clone)]
pub struct RetailSources {
    base: Arc<Sources>,
    cameos: Arc<OnceLock<Arc<Vec<MixArchive>>>>,
}

impl RetailSources {
    fn new(base: Sources) -> Self {
        Self {
            base: Arc::new(base),
            cameos: Arc::new(OnceLock::new()),
        }
    }

    pub fn cameo_source(&self) -> Result<CameoSources, MapError> {
        let archives = if let Some(archives) = self.cameos.get() {
            archives.clone()
        } else {
            let archives = Arc::new(self.base.cameo_archives()?);
            let _ = self.cameos.set(archives.clone());
            self.cameos.get().cloned().unwrap_or(archives)
        };
        Ok(CameoSources {
            base: self.clone(),
            archives,
        })
    }
}

impl ArchiveSource for RetailSources {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        self.base.read(name, max)
    }
}

pub fn open_audio_sources(asset_dir: &Path) -> Result<impl ArchiveSource, MapError> {
    source_stack(asset_dir)
}

pub struct RetailArt {
    pub terrain: TerrainArt,
    pub radar: Vec<[[u8; 3]; 2]>,
    pub lighting: crate::lighting::Lighting,
    pub terrain_shadows: TerrainShadows,
    sources: RetailSources,
}

impl RetailArt {
    pub fn source(&self) -> &impl ArchiveSource {
        &self.sources
    }

    pub fn shared_source(&self) -> RetailSources {
        self.sources.clone()
    }

    /// Reuse this world's already-open asset stack and append optional language cameos.
    pub fn cameo_source(&self) -> Result<CameoSources, MapError> {
        self.sources.cameo_source()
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

pub struct CameoSources {
    base: RetailSources,
    archives: Arc<Vec<MixArchive>>,
}
impl ArchiveSource for CameoSources {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        if let Some(value) = self.base.read(name, max)? {
            return Ok(Some(value));
        }
        for archive in self.archives.iter() {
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
    let loose =
        DirectorySource::open(root).map_err(|e| err("asset directory", "source", e.to_string()))?;
    let mut outer = Vec::new();
    for &name in OUTER_ARCHIVES {
        let bytes = need(&loose, name, 1024 * 1024 * 1024)?;
        outer.push(MixArchive::from_shared(bytes).map_err(|e| err(name, "MIX", e.to_string()))?);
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
    let bytes = retail_entry_bytes(&sources, mix_name, entry_name)?;
    let imported = engine_map::retail::project_map(entry_name, &bytes, &sources)?;
    let (map, mut art) = attach_art(imported, sources)?;
    art.lighting =
        lighting::from_map(&bytes).map_err(|e| err(entry_name, "Lighting", e.to_string()))?;
    Ok((map, art))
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
    let bytes = retail_entry_bytes(&sources, mix_name, entry_name)?;
    let imported =
        engine_map::retail::project_map_with_options(entry_name, &bytes, &sources, options)?;
    let (map, mut art) = attach_art(imported, sources)?;
    art.lighting =
        lighting::from_map(&bytes).map_err(|e| err(entry_name, "Lighting", e.to_string()))?;
    Ok((map, art))
}
/// Open the normal mod/loose asset stack followed by verified retail cameo packs.
pub fn open_cameo_sources(asset_dir: &Path) -> Result<CameoSources, MapError> {
    open_visual_sources(asset_dir)?.cameo_source()
}
/// Reopen read-only sprite sources without decoding a second map or terrain atlas.
pub fn open_visual_sources(asset_dir: &Path) -> Result<RetailSources, MapError> {
    let mut sources = source_stack(asset_dir)?;
    sources.extend_for_art()?;
    Ok(RetailSources::new(sources))
}

fn attach_art(
    imported: LoadedMap,
    mut sources: Sources,
) -> Result<(LoadedMap, RetailArt), MapError> {
    sources.extend_for_art()?;
    let (terrain, radar) = art::decode_terrain_with_radar(&imported, &sources)?;
    let terrain_shadows = terrain_shadows::load(&imported, &sources)?;
    Ok((
        imported,
        RetailArt {
            terrain,
            radar,
            lighting: crate::lighting::Lighting::default(),
            terrain_shadows,
            sources: RetailSources::new(sources),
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
    let bytes = retail_entry_bytes(sources, mix_name, entry_name)?;
    engine_map::retail::project_map_with_options(entry_name, &bytes, sources, options)
}

fn retail_entry_bytes(
    sources: &Sources,
    mix_name: &str,
    entry_name: &str,
) -> Result<SharedBytes, MapError> {
    let archive_bytes = need(&sources.loose, mix_name, 1024 * 1024 * 1024)?;
    let archive =
        MixArchive::from_shared(archive_bytes).map_err(|e| err(mix_name, "MIX", e.to_string()))?;
    need(&archive, entry_name, 16 * 1024 * 1024)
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
    let (map, mut art) = attach_art(imported, sources)?;
    art.lighting = lighting::from_map(bytes).map_err(|e| err(name, "Lighting", e.to_string()))?;
    Ok((map, art))
}

/// Load a loose scenario with its sparse playable ground materialized.
pub fn load_scenario_bytes(
    asset_dir: &Path,
    name: &str,
    bytes: &[u8],
    options: &engine_map::retail::ProjectionOptions,
) -> Result<LoadedMap, MapError> {
    let sources = source_stack(asset_dir)?;
    engine_map::retail::project_scenario_map(name, bytes, &ScenarioSources(&sources), options)
}

pub fn load_scenario_bytes_with_art(
    asset_dir: &Path,
    name: &str,
    bytes: &[u8],
    options: &engine_map::retail::ProjectionOptions,
) -> Result<(LoadedMap, RetailArt), MapError> {
    let sources = source_stack(asset_dir)?;
    let imported =
        engine_map::retail::project_scenario_map(name, bytes, &ScenarioSources(&sources), options)?;
    let (map, mut art) = attach_art(imported, sources)?;
    art.lighting = lighting::from_map(bytes).map_err(|e| err(name, "Lighting", e.to_string()))?;
    Ok((map, art))
}

// The shipped NEWURBAN registry contains `TilesInSet=o` in set 105. The
// reference registry reader treats that invalid integer as the -1 terminator.
// Limit this repair to this exact field and scenario load; other errors stay errors.
struct ScenarioSources<'a>(&'a Sources);
impl ArchiveSource for ScenarioSources<'_> {
    fn read(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, engine_assets::AssetError> {
        let Some(bytes) = self.0.read(name, max)? else {
            return Ok(None);
        };
        if !name.eq_ignore_ascii_case("urbannmd.ini") {
            return Ok(Some(bytes));
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut in_set = false;
        let mut changed = false;
        let mut fixed = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let code = line.split(';').next().unwrap_or("").trim();
            if code.starts_with('[') && code.ends_with(']') {
                in_set = code.eq_ignore_ascii_case("[TileSet0105]");
            }
            let repair = in_set
                && code.split_once('=').is_some_and(|(key, value)| {
                    key.trim().eq_ignore_ascii_case("TilesInSet") && value.trim() == "o"
                });
            if repair {
                fixed.push_str("TilesInSet=-1\n");
                changed = true;
            } else {
                fixed.push_str(line);
            }
        }
        if changed {
            Ok(Some(SharedBytes::from(Arc::<[u8]>::from(
                fixed.into_bytes(),
            ))))
        } else {
            Ok(Some(bytes))
        }
    }
}
