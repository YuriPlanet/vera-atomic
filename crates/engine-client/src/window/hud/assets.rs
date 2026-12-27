// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Borrowed application archive source used only while preparing the HUD.
use crate::ui_canvas::assets::CanvasAssetSource;
use crate::ui_canvas::{CanvasConfig, assets::CanvasAssets};
use engine_assets::{ArchiveSource, AssetError, SharedBytes, mix_archive::MixArchive};
use std::{cell::RefCell, collections::BTreeMap};
use std::{path::Path, sync::Arc};

const MAX_ARCHIVE_BYTES: usize = 1024 * 1024 * 1024;

pub(super) struct Sources<'a> {
    local: Option<&'a dyn ArchiveSource>,
    base: Option<&'a dyn ArchiveSource>,
    archives: RefCell<BTreeMap<String, Option<Arc<MixArchive>>>>,
}

impl<'a> Sources<'a> {
    pub fn new(local: Option<&'a dyn ArchiveSource>, base: Option<&'a dyn ArchiveSource>) -> Self {
        Self {
            local,
            base,
            archives: RefCell::new(BTreeMap::new()),
        }
    }

    fn read_base(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        if let Some(bytes) = self
            .local
            .map_or(Ok(None), |source| source.read(name, max))?
        {
            return Ok(Some(bytes));
        }
        self.base.map_or(Ok(None), |base| base.read(name, max))
    }

    fn read_archive(
        &self,
        archive: &str,
        name: &str,
        max: usize,
    ) -> Result<Option<SharedBytes>, AssetError> {
        let key = archive.to_ascii_lowercase();
        if !self.archives.borrow().contains_key(&key) {
            let local = self.local.filter(|_| !archive.starts_with('@'));
            let mut parsed = None;
            for source in [local, self.base].into_iter().flatten() {
                parsed = source.open_mix(archive, MAX_ARCHIVE_BYTES)?;
                if parsed.is_some() {
                    break;
                }
            }
            self.archives.borrow_mut().insert(key.clone(), parsed);
        }
        self.archives
            .borrow()
            .get(&key)
            .and_then(Option::as_ref)
            .map_or(Ok(None), |archive| archive.read(name, max))
    }
}

impl CanvasAssetSource for Sources<'_> {
    fn read(
        &self,
        archives: Option<&str>,
        name: &str,
        max_bytes: usize,
    ) -> Result<Option<SharedBytes>, AssetError> {
        if let Some(archives) = archives {
            for archive in archives
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                if let Ok(Some(bytes)) = self.read_archive(archive, name, max_bytes) {
                    return Ok(Some(bytes));
                }
            }
            Ok(None)
        } else {
            self.read_base(name, max_bytes)
        }
    }
}

/// Decode a candidate generation while its optional sources are borrowed.
pub(crate) fn preload(
    config: &CanvasConfig,
    layout_path: Option<&Path>,
    base: Option<&dyn ArchiveSource>,
) -> CanvasAssets {
    if !CanvasAssets::needs_assets(config) {
        return CanvasAssets::default();
    }
    let local = layout_path
        .and_then(Path::parent)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| layout_path.map(|_| Path::new(".")))
        .and_then(|path| engine_assets::DirectorySource::open(path).ok());
    let source = Sources::new(
        local.as_ref().map(|value| value as &dyn ArchiveSource),
        base,
    );
    CanvasAssets::preload(config, &source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct BrokenFirst(RefCell<Vec<String>>);
    impl ArchiveSource for BrokenFirst {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            self.0.borrow_mut().push(name.to_owned());
            Ok((name == "first.mix").then(|| SharedBytes::from(Arc::<[u8]>::from(vec![1, 2]))))
        }
    }
    #[test]
    fn missing_or_broken_archive_continues_in_declared_order() {
        let base = BrokenFirst(RefCell::new(Vec::new()));
        let sources = Sources::new(None, Some(&base));
        assert!(
            CanvasAssetSource::read(&sources, Some("first.mix,second.mix"), "image.shp", 32)
                .unwrap()
                .is_none()
        );
        assert_eq!(&*base.0.borrow(), &["first.mix", "second.mix"]);
    }

    #[test]
    fn hud_named_archive_is_scoped_falls_back_only_inside_the_list() {
        use crate::app::retail::{
            fixtures::{TempDir, empty_install, mix},
            open_visual_sources,
        };
        let install = empty_install();
        let pack = TempDir::new();
        std::fs::create_dir(pack.0.join("assets")).unwrap();
        pack.put(
            "assets.ini",
            b"[Mix:One]\nFile=first.mix\n[Mix:Two]\nFile=second.mix",
        );
        pack.put("assets/first.mix", &mix(&[("image.shp", b"one")]));
        pack.put("assets/second.mix", &mix(&[("image.shp", b"two")]));
        pack.put("image.shp", b"local");
        pack.put("@Two", &mix(&[("image.shp", b"unwanted")]));
        let mut base = open_visual_sources(&install.0).unwrap();
        base.mount_pack(&pack.0).unwrap();
        let local = engine_assets::DirectorySource::open(&pack.0).unwrap();
        let icons = base.cameo_source().unwrap();
        let source = Sources::new(Some(&local), Some(&icons));
        let read = |scope| {
            source
                .read(scope, "image.shp", 32)
                .unwrap()
                .map(|v| v.to_vec())
        };
        assert_eq!(read(None).unwrap(), b"local");
        assert_eq!(read(Some("@missing, @TWO, @one")).unwrap(), b"two");
        assert_eq!(read(Some("@one, @two")).unwrap(), b"one");
        assert!(read(Some("@missing")).is_none());
        assert!(read(Some("")).is_none());
    }
}
