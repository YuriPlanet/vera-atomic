// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Launch adapter. Only the companion tool interprets legacy map sections.
use super::{LIMIT, Receipt, Scene, bad, digest, native};
use crate::app::{cncnet::bounded_read, retail::RetailSources};
use engine_assets::ArchiveSource;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(crate) struct Pending(PathBuf, Vec<u8>);
impl Pending {
    pub(crate) fn publish(self) -> io::Result<()> {
        publish(&self.0, &self.1)
    }
}
pub fn publish(target: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = target
        .parent()
        .ok_or_else(|| bad("missing output directory"))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".atomic-{}-{}.tmp",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
fn companion() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    let mut dir = exe
        .parent()
        .ok_or_else(|| bad("missing executable directory"))?;
    if dir.ends_with("deps")
        && exe.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
            s.rsplit_once('-')
                .is_some_and(|(_, h)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    {
        dir = dir.parent().ok_or_else(|| bad("missing test directory"))?;
    }
    Ok(dir.join(format!("vera-yr{}", env::consts::EXE_SUFFIX)))
}
fn matches(receipt: &Receipt, sources: &impl ArchiveSource) -> bool {
    !receipt.dependencies.is_empty()
        && receipt.dependencies.iter().all(|(name, expected)| {
            !name.is_empty()
                && name.len() <= 128
                && !name.contains(['/', '\\', ':'])
                && sources
                    .read(name, 64 * 1024 * 1024)
                    .is_ok_and(|bytes| bytes.map(|b| digest(&b)) == *expected)
        })
}
fn run(tool: &Path, assets: &Path, dir: Option<&Path>, input: &[u8]) -> io::Result<Vec<u8>> {
    let mut cmd = Command::new(tool);
    cmd.args(["map", "--input", "-", "--assets"]).arg(assets);
    if let Some(pack) = dir {
        cmd.arg("--pack").arg(pack);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let result = (|| {
        child.stdin.take().unwrap().write_all(input)?;
        let mut out = Vec::new();
        child
            .stdout
            .take()
            .unwrap()
            .take(LIMIT + 1)
            .read_to_end(&mut out)?;
        if out.len() as u64 > LIMIT {
            return Err(bad("converter output exceeds limit"));
        }
        Ok(out)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    if !child.wait()?.success() {
        return Err(bad("vera-yr map failed; no cached scene substituted"));
    }
    result
}

fn tool_hash(tool: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(tool).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("missing or inaccessible companion vera-yr: {e}"),
        )
    })?;
    let mut sum = Sha256::new();
    io::copy(&mut file, &mut sum)?;
    Ok(format!("{:x}", sum.finalize()))
}
pub(crate) fn prepare(
    assets: &Path,
    dir: Option<&Path>,
    input: &[u8],
    sources: &RetailSources,
) -> io::Result<(Scene, Option<Pending>)> {
    let cache = env::var_os("VERA_MAP_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("LOCALAPPDATA")
                .or_else(|| env::var_os("XDG_CACHE_HOME"))
                .map(PathBuf::from)
                .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
                .unwrap_or_else(env::temp_dir)
                .join("VERA-Atomic/maps")
        });
    prepare_at(assets, dir, input, sources, &cache, companion)
}

fn prepare_at(
    assets: &Path,
    dir: Option<&Path>,
    input: &[u8],
    sources: &RetailSources,
    location: &Path,
    tool: impl FnOnce() -> io::Result<PathBuf>,
) -> io::Result<(Scene, Option<Pending>)> {
    let mapping = dir
        .map(|d| bounded_read(&d.join("skirmish.ini"), 4 * 1024 * 1024).map(|b| digest(&b)))
        .transpose()?
        .unwrap_or_default();
    if native(input) {
        let scene = Scene::decode(input)?;
        if scene.receipt.mapping != mapping {
            return Err(bad("scene and skirmish mappings differ; convert again"));
        }
        return Ok((scene, None));
    }
    if input.len() > 16 * 1024 * 1024 {
        return Err(bad("legacy map exceeds 16 MiB"));
    }
    let tool = tool()?;
    let build = tool_hash(&tool)?;
    let source = digest(input);
    let layers = super::Layers::read(dir, &source)?.key;
    let key = digest(format!("{build}:{source}:{mapping}:{layers}").as_bytes());
    let cache = location.join(format!("{key}.vascene"));
    let valid = |scene: &Scene| {
        scene.receipt.source == source
            && scene.receipt.layers == layers
            && scene.receipt.mapping == mapping
            && matches(&scene.receipt, sources)
    };
    if let Ok(data) = bounded_read(&cache, LIMIT)
        && let Ok(scene) = Scene::decode(&data)
        && valid(&scene)
    {
        eprintln!("Atomic map cache hit {key}");
        return Ok((scene, None));
    }
    let bytes = run(&tool, assets, dir, input)?;
    let scene = Scene::decode(&bytes)?;
    if !valid(&scene)
        || tool_hash(&tool)? != build
        || super::Layers::read(dir, &source)?.key != layers
    {
        return Err(bad("conversion inputs changed; launch again"));
    }
    eprintln!("Atomic map converted {key}");
    Ok((scene, Some(Pending(cache, bytes))))
}

#[cfg(test)]
mod tests;
