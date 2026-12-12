// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Build beside the destination. Never merge a failed or stale graph into a live pack.
use crate::Result;
use engine_assets::archive_source::is_link;
use std::{
    collections::BTreeMap,
    fs,
    hash::Hasher,
    io::Read,
    path::{Path, PathBuf},
};

pub fn copy_assets(src: &Path, dest: &Path) -> Result<()> {
    if !src.try_exists()? {
        return Ok(());
    }
    if is_link(&fs::symlink_metadata(src)?) || !src.is_dir() {
        return Err("assets must be a directory, not a link".into());
    }
    fs::create_dir_all(dest)?;
    for item in fs::read_dir(src)? {
        let item = item?;
        let path = item.path();
        if is_link(&fs::symlink_metadata(&path)?) {
            return Err(format!("unsupported asset link {}", path.display()).into());
        }
        let target = dest.join(item.file_name());
        if item.file_type()?.is_dir() {
            copy_assets(&path, &target)?
        } else if item.file_type()?.is_file() {
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("mix"))
            {
                return Err("assets/ accepts loose files only, no MIX archives".into());
            }
            fs::copy(&path, &target)?;
        } else {
            return Err(format!("unsupported asset link {}", path.display()).into());
        }
    }
    Ok(())
}
const INVENTORY: &str = ".vera-yr.json";
fn inventory(root: &Path) -> Result<Vec<u8>> {
    let mut pending = vec![root.to_owned()];
    let mut files = BTreeMap::new();
    let mut buffer = vec![0; 65536];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if is_link(&fs::symlink_metadata(&path)?) {
                return Err("unexpected link in output".into());
            }
            let key = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("non UTF-8 output path")?
                .replace('\\', "/");
            if entry.file_type()?.is_dir() {
                pending.push(path);
                files.insert(key, String::new());
            } else if !entry.file_type()?.is_file() {
                return Err("unexpected link in output".into());
            } else if key != INVENTORY {
                let mut h = std::hash::DefaultHasher::new();
                let mut file = fs::File::open(path)?;
                loop {
                    let n = file.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    h.write(&buffer[..n]);
                }
                files.insert(key, format!("{:016x}", h.finish()));
            }
        }
    }
    Ok(serde_json::to_vec(&files)?)
}

pub struct Stage(pub PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn resolved(path: &Path) -> Result<PathBuf> {
    if path.try_exists()? {
        return Ok(path.canonicalize()?);
    }
    let file = path.file_name().ok_or("invalid output path")?;
    let parent = path.parent().ok_or("missing parent")?;
    if parent.as_os_str().is_empty() {
        return Ok(std::env::current_dir()?.canonicalize()?.join(file));
    }
    Ok(resolved(parent)?.join(file))
}
impl Stage {
    pub fn create(output: Option<&Path>, protected: &[&Path]) -> Result<Self> {
        let parent = if let Some(dir) = output {
            if dir.try_exists()? && is_link(&fs::symlink_metadata(dir)?) {
                return Err("refusing linked output".into());
            }
            let dest = resolved(dir)?;
            for p in protected {
                let source = p.canonicalize()?;
                if dest.starts_with(&source) || source.starts_with(&dest) {
                    return Err(format!("output overlaps {}", p.display()).into());
                }
            }
            dest.parent().ok_or("invalid output directory")?.to_owned()
        } else {
            std::env::temp_dir()
        };
        if output.is_none() {
            let location = resolved(&parent)?;
            for p in protected {
                if location.starts_with(p.canonicalize()?) {
                    return Err("temporary directory overlaps a source directory".into());
                }
            }
        }
        fs::create_dir_all(&parent)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = parent.join(format!(".vera-yr-{}-{nonce}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    pub fn publish(self, dir: &Path) -> Result<()> {
        fs::write(self.0.join(INVENTORY), inventory(&self.0)?)?;
        let backup = self.0.with_extension("previous");
        let replace = dir.try_exists()?;
        if replace {
            if is_link(&fs::symlink_metadata(dir)?)
                || (fs::read_dir(dir)?.next().is_some()
                    && fs::read(dir.join(INVENTORY)).ok() != Some(inventory(dir)?))
            {
                return Err(format!(
                    "refusing modified or unrelated output directory {}",
                    dir.display()
                )
                .into());
            }
            fs::rename(dir, &backup)?;
        }
        if let Err(e) = fs::rename(&self.0, dir) {
            if replace {
                fs::rename(&backup, dir).map_err(|restore| {
                    format!("{e}, previous build at {} ({restore})", backup.display())
                })?
            }
            return Err(e.into());
        }
        if replace && let Err(e) = fs::remove_dir_all(&backup) {
            eprintln!("previous build retained at {}: {e}", backup.display())
        }
        Ok(())
    }
}
