// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered, generation-local presentation inputs. The map path uses only
//! its original loose directory and the installed map sources.
use super::{
    CameoSources, RetailSources, Sources, err,
    manifest::{self, Mount, Root},
};
use engine_assets::{
    ArchiveSource, AssetError, DirectorySource, SharedBytes, mix_archive::MixArchive,
};
use engine_map::MapError;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

const ARCHIVE_LIMIT: usize = 1024 * 1024 * 1024;
const INDEX_LIMIT: usize = 512 * 1024;
const CACHE_LIMIT: usize = 256;
type Archive = Arc<MixArchive>;
type Pair = (SharedBytes, SharedBytes);

/// Per-generation diagnostics. Child archives are views, not additional
/// allocations of their parent's physical payload. Excludes the base install.
#[derive(Debug, PartialEq, Eq)]
pub struct ArchiveUsage {
    pub archives: usize,
    pub entries: usize,
    pub bytes: usize,
    pub misses: usize,
    pub cache_hits: usize,
}

#[derive(Clone, Default)]
struct MixCache {
    entries: BTreeMap<String, Option<Archive>>,
    indexes: usize,
    cache_hits: usize,
    bytes: usize,
}

fn invalid(reason: &str) -> AssetError {
    AssetError::InvalidMixHeader {
        reason: reason.into(),
    }
}

fn checked(archive: Option<Archive>, max: usize) -> Result<Option<Archive>, AssetError> {
    if let Some(a) = &archive
        && a.byte_len() > max
    {
        return Err(AssetError::ReadLimitExceeded {
            maximum: max,
            actual: a.byte_len() as u64,
        });
    }
    Ok(archive)
}

impl MixCache {
    fn open(
        &mut self,
        key: String,
        source: &dyn ArchiveSource,
        name: &str,
        max: usize,
        nested: bool,
    ) -> Result<Option<Archive>, AssetError> {
        if let Some(hit) = self.entries.get(&key) {
            self.cache_hits = self.cache_hits.saturating_add(1);
            return checked(hit.clone(), max);
        }
        if self.entries.len() >= CACHE_LIMIT {
            return Err(invalid("too many archive candidates"));
        }
        // A subarchive is a view into already accounted-for storage.
        let limit = if nested {
            max
        } else {
            max.min(ARCHIVE_LIMIT - self.bytes)
        };
        let result = source
            .read(name, limit)?
            .map(MixArchive::from_shared)
            .transpose()?;
        if let Some(archive) = &result {
            if archive.entry_count() > INDEX_LIMIT - self.indexes {
                return Err(invalid("presentation MIX index budget exceeded"));
            }
            if !nested {
                self.bytes += archive.byte_len();
            }
            self.indexes += archive.entry_count();
        }
        let result = result.map(Arc::new);
        self.entries.insert(key, result.clone());
        Ok(result)
    }

    fn mount(&mut self, item: &Mount, source: &dyn ArchiveSource) -> Result<Layer, AssetError> {
        let mut current: Option<Archive> = None;
        let mut key = format!("{:?}", item.root);
        for part in &item.path {
            key.push('/');
            key.push_str(&part.to_ascii_lowercase());
            let layer = current
                .as_deref()
                .map_or(source, |mix| mix as &dyn ArchiveSource);
            let archive = self
                .open(key.clone(), layer, part, ARCHIVE_LIMIT, current.is_some())?
                .ok_or_else(|| AssetError::AssetNotFound { name: part.clone() })?;
            archive.validate_index()?;
            current = Some(archive);
        }
        Ok(Layer {
            name: item.name.clone(),
            key,
            mix: current.ok_or_else(|| invalid("empty MIX path"))?,
        })
    }
}

struct Layer {
    name: String,
    key: String,
    mix: Archive,
}

#[derive(Default)]
pub(super) struct Catalog {
    root: Option<PathBuf>,
    loose: Option<DirectorySource>,
    layers: Vec<Layer>,
    warnings: Vec<String>,
    cache: Mutex<MixCache>,
    cameos: OnceLock<Arc<Vec<Archive>>>,
}

fn loose(root: &Path) -> Result<Option<DirectorySource>, AssetError> {
    let path = root.join("assets");
    match std::fs::symlink_metadata(&path) {
        Ok(_) => DirectorySource::open(path).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl Sources {
    fn layers(&self) -> impl Iterator<Item = &dyn ArchiveSource> {
        std::iter::once(&self.loose as &dyn ArchiveSource).chain(
            self.archives
                .iter()
                .chain(&self.art_archives)
                .map(|m| m as &dyn ArchiveSource),
        )
    }
}

fn pair_in<'a>(
    layers: impl Iterator<Item = &'a dyn ArchiveSource>,
    first: (&str, usize),
    second: (&str, usize),
) -> Result<Option<Pair>, AssetError> {
    for layer in layers {
        if let Some(pair) = layer.read_pair(first, second)? {
            return Ok(Some(pair));
        }
    }
    Ok(None)
}

impl RetailSources {
    /// For scene conversion and dependency checks only. Never interpret a
    /// presentation manifest or search a user-supplied archive here.
    pub fn mount_map_assets(&mut self, root: &Path) -> Result<(), AssetError> {
        self.catalog = Arc::new(Catalog {
            loose: loose(root)?,
            ..Default::default()
        });
        Ok(())
    }

    /// Publish only a fully validated presentation generation.
    pub fn mount_pack(&mut self, root: &Path) -> Result<(), AssetError> {
        let mut next = Catalog {
            root: Some(root.to_owned()),
            loose: loose(root)?,
            ..Default::default()
        };
        let manifest = manifest::read(root)?;
        let mut cache = MixCache::default();
        // During a reload an author may have added an optional file.
        let refreshed = (self.catalog.root.is_some()
            && manifest.iter().any(|m| m.root == Root::Install))
        .then(|| DirectorySource::open(&self.base.root))
        .transpose()?;
        for item in manifest {
            let source = match item.root {
                Root::Pack => next.loose.as_ref(),
                Root::Install => Some(refreshed.as_ref().unwrap_or(&self.base.loose)),
            };
            // Only retain storage belonging to accepted mounts. A corrupt
            // optional child must not spend the budget of a later required layer.
            let mut staged = cache.clone();
            let result = source
                .ok_or_else(|| AssetError::AssetNotFound {
                    name: "assets/".into(),
                })
                .and_then(|source| staged.mount(&item, source));
            match result {
                Ok(layer) => {
                    next.layers.push(layer);
                    cache = staged;
                }
                Err(e) => {
                    let detail = format!(
                        "assets.ini:{} [Mix:{}] {:?}/{}: {e}",
                        item.line,
                        item.name,
                        item.root,
                        item.path.join("/")
                    );
                    if item.required {
                        return Err(std::io::Error::other(detail).into());
                    }
                    let warning = format!("{detail}; skipped optional source");
                    eprintln!("{warning}");
                    next.warnings.push(warning);
                }
            }
        }
        next.cache = Mutex::new(cache);
        self.catalog = Arc::new(next);
        Ok(())
    }

    pub fn archive_usage(&self) -> ArchiveUsage {
        let cache = self.catalog.cache.lock().unwrap_or_else(|e| e.into_inner());
        let archives = cache.entries.values().flatten().count();
        ArchiveUsage {
            archives,
            entries: cache.indexes,
            bytes: cache.bytes,
            misses: cache.entries.len() - archives,
            cache_hits: cache.cache_hits,
        }
    }

    pub fn mount_warnings(&self) -> &[String] {
        &self.catalog.warnings
    }

    /// Preparing a new view never invalidates the active one on failure.
    #[cfg(feature = "window")]
    pub(crate) fn refreshed(&self) -> Result<Self, AssetError> {
        let mut next = self.clone();
        if let Some(root) = self.catalog.root.as_ref()
            && self.has_overrides()
        {
            next.mount_pack(root)?;
        }
        Ok(next)
    }

    #[cfg(feature = "window")]
    pub(crate) fn has_overrides(&self) -> bool {
        if self.catalog.loose.is_some()
            || !self.catalog.layers.is_empty()
            || !self.catalog.warnings.is_empty()
        {
            return true;
        }
        // Also invalidate a miss when a previously absent source appears.
        self.catalog.root.as_ref().is_some_and(|root| {
            ["assets", "assets.ini"].iter().any(|name| {
                !matches!(std::fs::symlink_metadata(root.join(name)), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            })
        })
    }

    fn layers(&self) -> impl Iterator<Item = (&str, &dyn ArchiveSource)> {
        self.catalog
            .loose
            .iter()
            .map(|d| ("assets/", d as &dyn ArchiveSource))
            .chain(self.catalog.layers.iter().map(|layer| {
                (
                    layer.name.as_str(),
                    layer.mix.as_ref() as &dyn ArchiveSource,
                )
            }))
            .chain(std::iter::once((
                "installation",
                &*self.base as &dyn ArchiveSource,
            )))
    }

    /// Describe the actual winning layer without recording a local path.
    pub fn read_with_origin(
        &self,
        name: &str,
        max: usize,
    ) -> Result<Option<(&str, SharedBytes)>, AssetError> {
        for (origin, layer) in self.layers() {
            if let Some(bytes) = layer.read(name, max)? {
                return Ok(Some((origin, bytes)));
            }
        }
        Ok(None)
    }

    pub fn cameo_source(&self) -> Result<CameoSources, MapError> {
        let cache = &self.catalog.cameos;
        if cache.get().is_none() {
            let mut extras = Vec::new();
            for (parent, child) in [("langmd.mix", "cameomd.mix"), ("language.mix", "cameo.mix")] {
                let language = self
                    .open_mix(parent, ARCHIVE_LIMIT)
                    .map_err(|e| err(parent, "MIX", e.to_string()))?;
                let cameos = self
                    .open_mix(child, ARCHIVE_LIMIT)
                    .and_then(|value| match (value, &language) {
                        (None, Some(layer)) => self.inner_mix(parent, layer, child, ARCHIVE_LIMIT),
                        (found, _) => Ok(found),
                    })
                    .map_err(|e| err(child, "MIX", e.to_string()))?;
                extras.extend(cameos);
                extras.extend(language);
            }
            let _ = cache.set(Arc::new(extras));
        }
        Ok(CameoSources {
            base: self.clone(),
            archives: cache.get().expect("initialized").clone(),
        })
    }

    fn inner_mix(
        &self,
        parent: &str,
        source: &MixArchive,
        name: &str,
        max: usize,
    ) -> Result<Option<Archive>, AssetError> {
        self.catalog
            .cache
            .lock()
            .map_err(|_| invalid("archive cache unavailable"))?
            .open(
                format!("nested/{parent}/{name}").to_ascii_lowercase(),
                source,
                name,
                max,
                true,
            )
    }
}

impl ArchiveSource for RetailSources {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        Ok(self.read_with_origin(name, max)?.map(|(_, bytes)| bytes))
    }

    fn read_pair(&self, a: (&str, usize), b: (&str, usize)) -> Result<Option<Pair>, AssetError> {
        pair_in(self.layers().map(|(_, layer)| layer), a, b)
    }

    fn open_mix(&self, name: &str, max: usize) -> Result<Option<Archive>, AssetError> {
        if let Some(id) = name.strip_prefix('@') {
            return checked(
                self.catalog
                    .layers
                    .iter()
                    .find(|l| l.name.eq_ignore_ascii_case(id))
                    .map(|l| l.mix.clone()),
                max,
            );
        }
        engine_assets::archive_source::validate_name(name)?;
        let member = name.to_ascii_lowercase();
        let mut cache = self
            .catalog
            .cache
            .lock()
            .map_err(|_| invalid("archive cache unavailable"))?;
        if let Some(loose) = &self.catalog.loose
            && loose.contains(name)
        {
            return cache.open(format!("Pack/{member}"), loose, name, max, false);
        }
        for layer in &self.catalog.layers {
            if layer
                .mix
                .contains_id(engine_assets::mix_hash::mix_hash(name))
            {
                return cache.open(
                    format!("{}/{member}", layer.key),
                    layer.mix.as_ref(),
                    name,
                    max,
                    true,
                );
            }
        }
        cache.open(
            format!("Install/{member}"),
            self.base.as_ref(),
            name,
            max,
            false,
        )
    }

    fn open_child_mix(
        &self,
        parent: &str,
        member: &str,
        max: usize,
    ) -> Result<Option<Archive>, AssetError> {
        let Some(archive) = self.open_mix(parent, max)? else {
            return Ok(None);
        };
        self.inner_mix(parent, archive.as_ref(), member, max)
    }
}

impl ArchiveSource for CameoSources {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        if let Some(bytes) = self.base.read(name, max)? {
            return Ok(Some(bytes));
        }
        for mix in self.archives.iter() {
            if let Some(bytes) = mix.read(name, max)? {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    fn read_pair(&self, a: (&str, usize), b: (&str, usize)) -> Result<Option<Pair>, AssetError> {
        if let Some(pair) = self.base.read_pair(a, b)? {
            return Ok(Some(pair));
        }
        pair_in(
            self.archives
                .iter()
                .map(|m| m.as_ref() as &dyn ArchiveSource),
            a,
            b,
        )
    }

    fn open_mix(&self, name: &str, max: usize) -> Result<Option<Archive>, AssetError> {
        if let Some(found) = self.base.open_mix(name, max)? {
            return Ok(Some(found));
        }
        if !name.starts_with('@') {
            for (idx, mix) in self.archives.iter().enumerate() {
                if let Some(inner) = self
                    .base
                    .inner_mix(&format!("cameo{idx}"), mix, name, max)?
                {
                    return Ok(Some(inner));
                }
            }
        }
        Ok(None)
    }
}

impl ArchiveSource for Sources {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        for layer in self.layers() {
            if let Some(bytes) = layer.read(name, max)? {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }
    fn read_pair(&self, a: (&str, usize), b: (&str, usize)) -> Result<Option<Pair>, AssetError> {
        pair_in(self.layers(), a, b)
    }
}
