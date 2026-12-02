// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_assets::mix_archive::MixArchive;
use engine_assets::mix_hash::mix_hash;
use engine_assets::{ArchiveSource, AssetError, DirectorySource};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "vera-assets-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn mix(entries: &[(&str, u32, u32)], body_size: u32, body: &[u8]) -> MixArchive {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&body_size.to_le_bytes());
    for &(name, offset, size) in entries {
        bytes.extend_from_slice(&mix_hash(name).to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&size.to_le_bytes());
    }
    bytes.extend_from_slice(body);
    MixArchive::from_bytes(bytes).unwrap()
}

#[test]
fn both_sources_enforce_names_limits_and_lifetime() {
    let dir = TempDir::new();
    fs::write(dir.0.join("Data.BIN"), b"abc").unwrap();
    fs::write(dir.0.join("empty"), b"").unwrap();
    fs::create_dir(dir.0.join("Sub")).unwrap();
    fs::write(dir.0.join("Sub").join("item"), b"nested").unwrap();
    let directory = DirectorySource::open(&dir.0).unwrap();
    let archive = mix(&[("data.bin", 0, 3), ("empty", 3, 0)], 3, b"abc");
    let original_ptr = archive.get_by_name("data.bin").unwrap().as_ptr();
    let shared = archive.read("data.bin", 3).unwrap().unwrap();
    assert_eq!(shared.as_ptr(), original_ptr);
    let sources: Vec<Box<dyn ArchiveSource>> = vec![Box::new(directory), Box::new(archive)];
    let mut held = Vec::new();
    for source in &sources {
        held.push(source.read("DATA.bin", 3).unwrap().unwrap());
        assert_eq!(&*source.read("EMPTY", 0).unwrap().unwrap(), b"");
        assert!(source.read("missing", 100).unwrap().is_none());
        assert!(matches!(
            source.read("data.bin", 2),
            Err(AssetError::ReadLimitExceeded { .. })
        ));
        for name in [
            "", "/a", "a/", "a//b", ".", "../a", "a/./b", "a/../b", "a\\b", "C:foo", "C:/foo",
            "a\0b",
        ] {
            assert!(
                matches!(
                    source.read(name, 100),
                    Err(AssetError::InvalidAssetName { .. })
                ),
                "{name:?}"
            );
        }
    }
    assert_eq!(
        &*sources[0].read("sub/ITEM", 6).unwrap().unwrap(),
        b"nested"
    );
    assert!(sources[1].read("sub/item", 100).unwrap().is_none());
    drop(sources);
    assert_eq!(&*held[0], b"abc");
    assert_eq!(&*held[1], b"abc");
}

#[test]
fn detects_requested_mix_corruption_even_with_a_trailer() {
    let duplicate = mix(&[("x", 0, 1), ("x", 1, 1)], 2, b"ab");
    assert!(matches!(
        duplicate.read("x", 2),
        Err(AssetError::CorruptAssetEntry { .. })
    ));
    let past_body = mix(&[("x", 1, 2)], 1, b"abc");
    assert_eq!(past_body.get_by_name("x"), Some(&b"bc"[..]));
    assert!(matches!(
        past_body.read("x", 2),
        Err(AssetError::CorruptAssetEntry { .. })
    ));
    let truncated = mix(&[("x", 0, 3)], 3, b"ab");
    assert!(matches!(
        truncated.read("x", 3),
        Err(AssetError::CorruptAssetEntry { .. })
    ));
    assert!(truncated.read("missing", 0).unwrap().is_none());
}

#[test]
fn directory_rechecks_growth_and_reports_removed_files() {
    let dir = TempDir::new();
    let path = dir.0.join("grow");
    fs::write(&path, b"a").unwrap();
    let source = DirectorySource::open(&dir.0).unwrap();
    fs::write(&path, b"abcd").unwrap();
    assert!(matches!(
        source.read("grow", 3),
        Err(AssetError::ReadLimitExceeded { .. })
    ));
    fs::remove_file(path).unwrap();
    assert!(matches!(source.read("grow", 3), Err(AssetError::Io(_))));
}

#[test]
fn folded_collisions_are_rejected_on_case_sensitive_filesystems() {
    let dir = TempDir::new();
    fs::write(dir.0.join("NAME"), b"a").unwrap();
    fs::write(dir.0.join("name"), b"b").unwrap();
    if fs::read_dir(&dir.0).unwrap().count() == 2 {
        assert!(matches!(
            DirectorySource::open(&dir.0),
            Err(AssetError::AssetNameCollision { .. })
        ));
    }
}

#[cfg(unix)]
#[test]
fn skips_links_and_rejects_replaced_components() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new();
    let outside = TempDir::new();
    fs::write(outside.0.join("secret"), b"secret").unwrap();
    fs::write(outside.0.join("item"), b"outside").unwrap();
    fs::create_dir(dir.0.join("inner")).unwrap();
    fs::write(dir.0.join("inner/item"), b"safe").unwrap();
    symlink(&outside.0, dir.0.join("link")).unwrap();
    let source = DirectorySource::open(&dir.0).unwrap();
    assert!(source.read("link/secret", 100).unwrap().is_none());
    fs::remove_dir_all(dir.0.join("inner")).unwrap();
    symlink(&outside.0, dir.0.join("inner")).unwrap();
    assert!(matches!(
        source.read("inner/item", 100),
        Err(AssetError::Io(_))
    ));
}

#[cfg(windows)]
#[test]
fn skips_junctions_and_rejects_replaced_components() {
    use std::process::Command;
    let dir = TempDir::new();
    let outside = TempDir::new();
    fs::write(outside.0.join("secret"), b"secret").unwrap();
    fs::write(outside.0.join("item"), b"outside").unwrap();
    fs::create_dir(dir.0.join("inner")).unwrap();
    fs::write(dir.0.join("inner/item"), b"safe").unwrap();
    let make_junction = |name: &str| {
        let output = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:VERA_ASSET_TEST_LINK -Target $env:VERA_ASSET_TEST_TARGET | Out-Null",
            ])
            .env("VERA_ASSET_TEST_LINK", dir.0.join(name))
            .env("VERA_ASSET_TEST_TARGET", &outside.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "junction creation failed: stdout: {}; stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    make_junction("link & %special%");
    let source = DirectorySource::open(&dir.0).unwrap();
    assert!(
        source
            .read("link & %special%/secret", 100)
            .unwrap()
            .is_none()
    );
    fs::remove_dir_all(dir.0.join("inner")).unwrap();
    make_junction("inner");
    assert!(matches!(
        source.read("inner/item", 100),
        Err(AssetError::Io(_))
    ));
    fs::remove_dir(dir.0.join("link & %special%")).unwrap();
    fs::remove_dir(dir.0.join("inner")).unwrap();
}
