// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    tests::{rule, sandbox},
    *,
};
use engine_assets::{AssetError, SharedBytes};
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

struct MemorySource(BTreeMap<String, Vec<u8>>);

impl ArchiveSource for MemorySource {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        Ok(self
            .0
            .get(name)
            .map(|value| SharedBytes::from(Arc::<[u8]>::from(value.clone()))))
    }
}

fn candidate(visuals: &str) -> ConfigFiles {
    ConfigFiles {
        rules: rule("[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n"),
        visuals: Some(IniFile {
            name: "visuals.ini".into(),
            text: visuals.into(),
        }),
        ..Default::default()
    }
}

#[test]
fn grid_reload_uses_source_and_preserves_world_on_missing_or_invalid_art() {
    let (mut reload, active) = sandbox();
    reload.grid_assets = Some(support::retail::open_grid_sources(None).unwrap());
    let host = &active.host;
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    let visuals = SceneVisuals::new(host.map().bounds());
    let empty = BTreeSet::new();
    let current = || CurrentSandbox {
        host,
        frame: &frame,
        visual_alpha: &alpha,
        visuals: &visuals,
        sidebar: None,
        audio: None,
        selected: &empty,
        viewport: None,
        recording: true,
    };
    let ini = "[Visual:Scout]\nKind=SHP\nImage=dot.shp\nPalette=dot.pal\nPickable=no\nPickThrough=yes\nParticle.Trigger=DamageApplied\nParticle.Count=7\nParticle.Ticks=9\nParticle.Speed=18\nParticle.Color=888888\n";
    let missing = reload
        .prepare(
            candidate(ini),
            current(),
            || Ok(MemorySource(BTreeMap::new())),
            || Ok(MemorySource(BTreeMap::new())),
        )
        .unwrap();
    assert!(missing.world.is_none());
    let visual = missing.visuals.unwrap();
    assert!(
        visual
            .config()
            .unwrap()
            .definition(host.symbols().template("Scout").unwrap().0)
            .is_some()
    );
    let marker = visual
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.primary)
        .unwrap();
    assert!(!marker.pickable && marker.pick_through);
    let template = host.symbols().template("Scout").unwrap().0;
    assert!(
        visual
            .config()
            .unwrap()
            .particles(&engine_render_proto::fx::CueKind::DamageApplied {
                template,
                entity: marker.entity,
                pose: None,
            })
            .is_some()
    );
    let before = host.sim().state_hash();
    let bad = || {
        MemorySource(BTreeMap::from([
            ("dot.pal".into(), vec![0; 768]),
            ("dot.shp".into(), vec![1]),
        ]))
    };
    assert!(
        reload
            .prepare(candidate(ini), current(), || Ok(bad()), || Ok(bad()))
            .is_err()
    );
    assert_eq!(host.sim().state_hash(), before);
    assert!(
        reload
            .prepare(
                candidate("[Visual:Scout]\nKind=INVALID\nImage=x\nPalette=y\n"),
                current(),
                || Ok(bad()),
                || Ok(bad())
            )
            .is_err()
    );
}

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "vera-grid-assets-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn csf(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [0x4353_4620_u32, 3, 1, 1, 0, 0, 0x4c42_4c20, 1, 6] {
        out.extend(v.to_le_bytes());
    }
    out.extend(b"UI:Lab");
    out.extend(0x5354_5220_u32.to_le_bytes());
    out.extend((value.encode_utf16().count() as u32).to_le_bytes());
    for c in value.encode_utf16() {
        out.extend((!c).to_le_bytes());
    }
    out
}

fn mix(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(0_u32.to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.iter().map(|(_, data)| data.len()).sum::<usize>() as u32).to_le_bytes());
    let mut offset = 0_u32;
    for (name, data) in entries {
        out.extend(engine_assets::mix_hash::mix_hash(name).to_le_bytes());
        out.extend(offset.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    out
}

#[test]
fn opened_mix_is_reused_by_real_reload_preparation() {
    let dir = TempDir::new();
    let mut shp: Vec<u8> = [0_u16, 1, 1, 1, 0, 0, 1, 1]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    shp.extend_from_slice(&[0; 12]);
    shp.extend_from_slice(&32_u32.to_le_bytes());
    shp.push(1);
    let pal = vec![0; 768];
    let path = dir.0.join("conqmd.mix");
    fs::write(&path, mix(&[("dot.shp", &shp), ("dot.pal", &pal)])).unwrap();
    let assets = support::retail::open_grid_sources(Some(&dir.0)).unwrap();
    fs::remove_file(path).unwrap();
    let (mut reload, active) = sandbox();
    reload.grid_assets = Some(assets.clone());
    let host = &active.host;
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    let visuals = SceneVisuals::new(host.map().bounds());
    let empty = BTreeSet::new();
    let next = reload
        .prepare(
            candidate("[Visual:Scout]\nKind=SHP\nImage=dot.shp\nPalette=dot.pal\n"),
            CurrentSandbox {
                host,
                frame: &frame,
                visual_alpha: &alpha,
                visuals: &visuals,
                sidebar: None,
                audio: None,
                selected: &empty,
                viewport: None,
                recording: true,
            },
            || Ok(assets.clone()),
            || Ok(assets.clone()),
        )
        .unwrap();
    assert!(next.world.is_none());
    let loaded = next.visuals.unwrap();
    assert!(
        loaded
            .config()
            .unwrap()
            .definition(host.symbols().template("Scout").unwrap().0)
            .is_some()
    );
    assert!(loaded.authored_sprites > 0);
}

#[test]
fn grid_csf_prefers_explicit_file_then_ini_overlay() {
    let dir = TempDir::new();
    fs::write(dir.0.join("ra2md.csf"), csf("Game")).unwrap();
    fs::write(dir.0.join("custom.csf"), csf("Explicit")).unwrap();
    fs::write(dir.0.join("strings.ini"), "[Strings]\nUI:Lab=Overlay\n").unwrap();
    let assets = support::retail::open_grid_sources(Some(&dir.0)).unwrap();
    let mut paths = ConfigPaths::default();
    assert_eq!(
        paths
            .read_for_grid(&assets)
            .unwrap()
            .csf
            .unwrap()
            .get("UI:Lab"),
        Some("Game")
    );
    paths.csf = Some(dir.0.join("custom.csf"));
    let files = paths.read_for_grid(&assets).unwrap();
    assert_eq!(files.csf.unwrap().get("UI:Lab"), Some("Explicit"));
    paths.strings = Some(dir.0.join("strings.ini"));
    let files = paths.read_for_grid(&assets).unwrap();
    let table = StringTable::compile(
        files.csf,
        files
            .strings
            .as_ref()
            .map(|v| (v.name.as_str(), v.text.as_str())),
    )
    .unwrap();
    assert_eq!(table.text("UI:Lab", "fallback"), "Overlay");
}
