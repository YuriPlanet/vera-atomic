// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only access to assets by portable logical name.
use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{AssetError, SharedBytes, mix_archive::MixArchive};

/// A source of named assets. `None` means that the name is not indexed.
pub trait ArchiveSource {
    /// Read a named asset using ASCII case-insensitive matching.
    ///
    /// Names are relative `/`-separated paths with no empty, `.` or `..`
    /// segments, backslashes, colons, or NUL bytes. Missing names return
    /// `None`; invalid names, corrupt entries and I/O failures return errors.
    /// The byte limit is inclusive, so an empty asset succeeds at limit zero.
    /// Returned bytes own shared storage and can outlive the source.
    fn read(&self, name: &str, max_bytes: usize) -> Result<Option<SharedBytes>, AssetError>;

    /// A pair is atomic at a single directory/archive boundary. Composite
    /// sources must try each layer separately rather than merging two hits.
    fn read_pair(
        &self,
        first: (&str, usize),
        second: (&str, usize),
    ) -> Result<Option<(SharedBytes, SharedBytes)>, AssetError> {
        let Some(header) = self.read(first.0, first.1)? else {
            return Ok(None);
        };
        Ok(self.read(second.0, second.1)?.map(|body| (header, body)))
    }

    /// Sources that own an assembly can share the parsed index between callers.
    fn open_mix(
        &self,
        name: &str,
        max_bytes: usize,
    ) -> Result<Option<Arc<MixArchive>>, AssetError> {
        self.read(name, max_bytes)?
            .map(|data| MixArchive::from_shared(data).map(Arc::new))
            .transpose()
    }

    /// Resolve an archive inside the selected parent only. Never search
    /// unrelated sources for a missing member.
    fn open_child_mix(
        &self,
        parent: &str,
        member: &str,
        max_bytes: usize,
    ) -> Result<Option<Arc<MixArchive>>, AssetError> {
        match self.open_mix(parent, max_bytes)? {
            Some(outer) => outer.open_mix(member, max_bytes),
            None => Ok(None),
        }
    }
}

/// An indexed, read-only directory with ASCII case-insensitive logical names.
///
/// Links are skipped at indexing and path components are rechecked on reads.
/// These path-based checks are not atomic against concurrent directory changes;
/// callers must prevent untrusted processes from modifying the tree during use.
pub struct DirectorySource {
    root: PathBuf,
    files: BTreeMap<String, PathBuf>,
}

pub fn validate_name(name: &str) -> Result<(), AssetError> {
    // Colon is forbidden throughout, including Windows drive and stream forms.
    if name.is_empty()
        || name.contains(['\\', ':', '\0'])
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(AssetError::InvalidAssetName {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// Links and Windows reparse points are excluded from loose asset trees.
pub fn is_link(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT includes junctions and other redirects.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl DirectorySource {
    /// Query the directory index without opening a file. Reads still validate
    /// path components and enforce the caller's limit.
    pub fn contains(&self, name: &str) -> bool {
        self.files.contains_key(&name.to_ascii_lowercase())
    }

    /// Index regular files under `root`; links and reparse points are skipped.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, AssetError> {
        let root = root.as_ref();
        let metadata = fs::symlink_metadata(root)?;
        if is_link(&metadata) || !metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "asset root must be a directory, not a link",
            )
            .into());
        }
        let root = fs::canonicalize(root)?;
        let mut files = BTreeMap::new();
        let mut pending = vec![(root.clone(), String::new())];
        while let Some((directory, prefix)) = pending.pop() {
            let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
            entries.sort_by_key(|entry| entry.file_name());
            let mut names = BTreeMap::<String, String>::new();
            for entry in entries {
                let metadata = fs::symlink_metadata(entry.path())?;
                if is_link(&metadata) || !(metadata.is_dir() || metadata.is_file()) {
                    continue;
                }
                let part =
                    entry
                        .file_name()
                        .into_string()
                        .map_err(|_| AssetError::InvalidAssetName {
                            name: entry.path().to_string_lossy().into_owned(),
                        })?;
                let part_key = part.to_ascii_lowercase();
                let name = if prefix.is_empty() {
                    part
                } else {
                    format!("{prefix}/{part}")
                };
                validate_name(&name)?;
                let key = name.to_ascii_lowercase();
                if let Some(first) = names.insert(part_key, name.clone()) {
                    return Err(AssetError::AssetNameCollision {
                        first,
                        second: name,
                    });
                }
                if metadata.is_dir() {
                    pending.push((entry.path(), name));
                } else {
                    files.insert(
                        key,
                        entry
                            .path()
                            .strip_prefix(&root)
                            .map_err(|_| io::Error::other("asset escaped root"))?
                            .to_path_buf(),
                    );
                }
            }
        }
        Ok(Self { root, files })
    }
}

impl ArchiveSource for DirectorySource {
    fn read(&self, name: &str, max_bytes: usize) -> Result<Option<SharedBytes>, AssetError> {
        validate_name(name)?;
        let Some(relative) = self.files.get(&name.to_ascii_lowercase()) else {
            return Ok(None);
        };
        // Recheck each component in case an indexed path was replaced by a link.
        let mut path = self.root.clone();
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            path.push(component);
            let metadata = fs::symlink_metadata(&path)?;
            if is_link(&metadata) {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidData, "asset path became a link").into(),
                );
            }
            if components.peek().is_some() && !metadata.is_dir()
                || components.peek().is_none() && !metadata.is_file()
            {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidData, "asset path changed type").into(),
                );
            }
        }
        if !fs::canonicalize(&path)?.starts_with(&self.root) {
            return Err(
                io::Error::new(io::ErrorKind::InvalidData, "asset path escaped root").into(),
            );
        }
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "asset is no longer a regular file",
            )
            .into());
        }
        if metadata.len() > max_bytes as u64 {
            return Err(AssetError::ReadLimitExceeded {
                maximum: max_bytes,
                actual: metadata.len(),
            });
        }
        let limit = (max_bytes as u64).saturating_add(1);
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(AssetError::ReadLimitExceeded {
                maximum: max_bytes,
                actual: bytes.len() as u64,
            });
        }
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}
