// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::{
    cncnet::{self, pack::Pack},
    retail,
    session::ScenarioSession,
};
use engine_assets::{DirectorySource, mix_archive::MixArchive};
use engine_schema::{RuleSources, vrules};

fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!(
        "vera-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn dependencies_track_changes_and_absent_fallbacks_and_publish_is_atomic() {
    let dir = scratch("sources");
    let file = dir.join("base.tem");
    publish(&file, b"first").unwrap();
    let mut receipt = Receipt::default();
    receipt
        .dependencies
        .insert("base.tem".into(), Some(digest(b"first")));
    receipt.dependencies.insert("basea.tem".into(), None);
    let valid = || matches(&receipt, &DirectorySource::open(&dir).unwrap());
    assert!(valid());
    publish(&file, b"changed").unwrap();
    assert!(!valid());
    publish(&file, b"first").unwrap();
    publish(&dir.join("basea.tem"), b"variant").unwrap();
    assert!(!valid());
    fs::create_dir(dir.join("occupied")).unwrap();
    assert!(publish(&dir.join("occupied"), b"not a file").is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    assert!(tool_hash(&dir.join("missing")).is_err());
    fs::remove_dir_all(dir).unwrap();
}

fn replay(scene: Scene, dir: &Path) -> Vec<u64> {
    let pack = Pack::read(dir, &scene.parts.typed_layer, 1).unwrap();
    let config = cncnet::parse("[Settings]\nUnitCount=0\n", "").unwrap();
    let mut game =
        ScenarioSession::from_spawn_pack(scene.loaded, &config, &scene.parts, pack).unwrap();
    let replay = game.record_empty(64).unwrap();
    game.host.verify(&replay).unwrap()
}

#[test]
#[ignore = "uses installed MIX data and companion binary"]
fn retail_map_conversion_cache_three_pack_routes_and_standalone_scene() {
    let root = PathBuf::from(env::var_os("VERA_ASSET_ROOT").unwrap());
    let archive = MixArchive::from_shared(
        DirectorySource::open(&root)
            .unwrap()
            .read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let bytes = archive
        .get_by_id(engine_assets::mix_hash::mix_hash("XMP20T6.MAP"))
        .unwrap();
    let sources = retail::open_visual_sources(&root).unwrap();
    let ctrl = retail::ScenarioSources(&sources)
        .read("urbannmd.ini", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let catalog = engine_map::theater::Theater::from_ini("urbannmd.ini", &ctrl, "ubn").unwrap();
    assert_eq!(catalog.tile_set(105).unwrap().len(), 0);
    assert_eq!(catalog.tile_set(106).unwrap().len(), 8);
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let dir = scratch("map-cache");
    let convert = |data: &[u8], pack: &Path| {
        prepare_at(&root, Some(pack), data, &sources, &dir, companion).unwrap()
    };
    let (cold, pending) = convert(bytes, &pack);
    let pending = pending.unwrap();
    let path = pending.0.clone();
    assert!(!path.exists());
    let cell = engine_map::CellCoord { x: 99, y: 139 };
    assert!(cold.loaded.map.fixture_anchor(cell));
    let expected = replay(cold, &pack);
    pending.publish().unwrap();
    let (hit, pending) = convert(bytes, &pack);
    assert!(pending.is_none());
    assert_eq!(replay(hit, &pack), expected);
    let native = fs::read(&path).unwrap();
    let (standalone, none) = prepare_at(&root, Some(&pack), &native, &sources, &dir, || {
        panic!("native map requested tool")
    })
    .unwrap();
    assert!(none.is_none());
    assert_eq!(replay(standalone, &pack), expected);
    assert!(
        prepare_at(&root, Some(&pack), bytes, &sources, &dir, || Ok(
            dir.join("missing")
        ))
        .is_err()
    );
    let mut changed = bytes.to_vec();
    changed.extend_from_slice(b"\n; edited\n");
    assert!(convert(&changed, &pack).1.is_some());
    publish(&path, b"truncated").unwrap();
    let (_, pending) = convert(bytes, &pack);
    pending.unwrap().publish().unwrap();
    assert_eq!(native, fs::read(&path).unwrap());

    let manifest = dir.join("skirmish.ini");
    fs::copy(pack.join("skirmish.ini"), &manifest).unwrap();
    let host = dir.join("rules");
    fs::create_dir(&host).unwrap();
    for entry in fs::read_dir(pack.join("rules")).unwrap() {
        let f = entry.unwrap();
        fs::copy(f.path(), host.join(f.file_name())).unwrap();
    }
    let src = RuleSources::read(&pack.join("yr-core/library.ini")).unwrap();
    let library = vrules::compile_preset_library(&src.layers().collect::<Vec<_>>()).unwrap();
    fs::write(
        dir.join("presets.vrules"),
        vrules::export_preset_pack(&library).unwrap(),
    )
    .unwrap();
    let (mounted, pending) = convert(bytes, &dir);
    assert!(pending.is_none());
    assert_eq!(expected, replay(mounted, &dir));
    fs::remove_file(dir.join("presets.vrules")).unwrap();
    let original = Pack::read(&pack, "", 1).unwrap();
    fs::write(
        dir.join("runtime.vrules"),
        vrules::export_runtime_rules(&original.compiled, vrules::StripMode::Bindings).unwrap(),
    )
    .unwrap();
    assert_eq!(expected, replay(convert(bytes, &dir).0, &dir));
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("\n; mapping changed\n");
    fs::write(&manifest, text).unwrap();
    assert!(convert(bytes, &dir).1.is_some());
    fs::remove_dir_all(dir).unwrap();
}
