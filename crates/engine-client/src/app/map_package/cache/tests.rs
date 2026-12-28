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

fn replay(scene: Scene, dir: &Path) -> (Vec<u64>, String) {
    let pack = Pack::read(dir, &scene.parts.typed_layer, 1).unwrap();
    let config = cncnet::parse("[Settings]\nUnitCount=0\n", "").unwrap();
    let mut game =
        ScenarioSession::from_spawn_pack(scene.loaded, &config, &scene.parts, pack).unwrap();
    let replay = game.record_empty(64).unwrap();
    let frames = game.host.verify(&replay).unwrap();
    // Compare initial orders, map/rules fingerprints and every frame as well.
    let scratch = retail::fixtures::TempDir::new();
    let recording = scratch.0.join("observed.vareplay");
    replay.write_file(&recording).unwrap();
    (frames, digest(&fs::read(recording).unwrap()))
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
    // TREE07 is a mapped entity. An open beach no longer needs the exception
    // reserved for fixtures on impassable substrates.
    let beach = cold.loaded.map.cell(cell).unwrap();
    assert_eq!(
        (beach.land_type, beach.blocked, beach.edges),
        (engine_schema::LandType::Beach as u8, false, 15)
    );
    assert!(!cold.loaded.map.fixture_anchor(cell));
    assert!(
        cold.loaded
            .objects
            .terrain
            .iter()
            .any(|t| { t.cell == cell && t.name == "TREE07" && t.entity_selected })
    );
    let patch_cell = cold
        .loaded
        .visuals
        .cells
        .iter()
        .find(|v| v.ramp == Some(0) && cold.loaded.map.is_playable(v.coord) == Some(true))
        .unwrap()
        .coord;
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

    fs::copy(pack.join("tiles.ini"), dir.join("tiles.ini")).unwrap();
    let manifest = dir.join("skirmish.ini");
    fs::copy(pack.join("skirmish.ini"), &manifest).unwrap();
    let host = dir.join("rules");
    // Keep the host include graph intact, without copying the source preset library.
    let source = pack.join("rules");
    let hosts = RuleSources::read(&source.join("rules.ini")).unwrap();
    for layer in hosts.layers() {
        let name = Path::new(layer.name);
        let relative = name.strip_prefix(&source).unwrap_or(name);
        assert!(relative.is_relative());
        let destination = host.join(relative);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(source.join(relative), destination).unwrap();
    }
    let src = RuleSources::read(&pack.join("yr-core/rules.ini")).unwrap();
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
    verify_presentation_isolation(&sources, &root, &dir, &path, bytes, &native, &expected);
    let hash = digest(bytes);
    fs::create_dir(dir.join("maps")).unwrap();
    let layer = dir.join(format!("maps/{hash}.ini"));
    for set in ["Snow", "Desert"] {
        fs::write(
            &layer,
            format!(
                "[Paint:{},{}]\nTile={set}.Clear\nVisualOnly=yes\nAppearance={set}\n",
                patch_cell.x, patch_cell.y
            ),
        )
        .unwrap();
        let (changed, pending) = convert(bytes, &dir);
        assert_eq!(
            changed.loaded.visuals.theater.biomes[&patch_cell],
            set.to_ascii_uppercase()
        );
        assert_eq!(expected, replay(changed, &dir));
        pending.unwrap().publish().unwrap();
        assert!(convert(bytes, &dir).1.is_none());
        assert_eq!(digest(bytes), hash);
    }
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("\n; mapping changed\n");
    fs::write(&manifest, text).unwrap();
    assert!(convert(bytes, &dir).1.is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires installed MIX data and companion binary"]
fn retail_mixed_six_profiles_ramps_shores_and_hot_load() {
    let root = PathBuf::from(env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let dir = scratch("profiles");
    let source = retail::open_visual_sources(&root).unwrap();
    for profile in [
        "Temperate",
        "Snow",
        "Urban",
        "NewUrban",
        "Desert",
        "Lunar",
        "mixed",
    ] {
        let mut input = format!(
            "[AtomicMap]\nSize=14,14\nDefault={profile}.Clear\nStart.0=2,2\n[Paint:6,6]\nTile={profile}.Slope\nSubtile=0\n"
        );
        if profile == "mixed" {
            input = fs::read_to_string(pack.join("examples/mixed.amap")).unwrap();
        } else if profile != "Lunar" {
            input.push_str(&format!("[Paint:7,6]\nTile={profile}.Shore\nSubtile=0\n[Paint:8,6]\nTile={profile}.Water\nSubtile=0\n"));
        }
        let convert = || {
            prepare_at(
                &root,
                Some(&pack),
                input.as_bytes(),
                &source,
                &dir,
                companion,
            )
            .unwrap()
        };
        let start = std::time::Instant::now();
        let (cold, pending) = convert();
        pending.unwrap().publish().unwrap();
        let elapsed = start.elapsed();
        let start = std::time::Instant::now();
        let (hot, none) = convert();
        eprintln!(
            "M9 {profile} cold={elapsed:?} hit={:?} materials={} deps={}",
            start.elapsed(),
            hot.loaded.visuals.theater.len(),
            hot.receipt.dependencies.len()
        );
        assert!(none.is_none());
        assert_eq!(cold.loaded.map.fingerprint(), hot.loaded.map.fingerprint());
        if profile == "mixed" {
            for loaded in [&cold.loaded, &hot.loaded] {
                check_mixed_materials(loaded);
            }
        } else {
            let at = |x| {
                hot.loaded
                    .map
                    .cell(engine_map::CellCoord { x, y: 6 })
                    .unwrap()
            };
            assert_ne!(at(6).ramp, 0);
            if profile != "Lunar" {
                assert_eq!(at(8).land_type, 3);
            }
        }
        let (loaded, art) =
            retail::attach_converted(hot.loaded, retail::open_visual_sources(&root).unwrap())
                .unwrap();
        assert_eq!(art.radar.len(), art.terrain.tiles.len());
        assert!(art.radar.iter().flatten().any(|rgb| *rgb != [0; 3]));
        if profile != "mixed" && profile != "Lunar" {
            assert!(art.terrain.tiles.iter().any(|tile| {
                tile.indices
                    .as_ref()
                    .is_some_and(|idx| idx.palette_row == 0)
            }));
        }
        assert_eq!(replay(cold, &pack), replay(Scene { loaded, ..hot }, &pack));
    }
    fs::remove_dir_all(dir).unwrap();
}

fn check_mixed_materials(loaded: &engine_map::retail::LoadedMap) {
    use engine_map::CellCoord;
    use engine_schema::LandType;
    let theater = &loaded.visuals.theater;
    // Tile family, ground passability and the regional object profile are
    // independent. Tiles_Garden shares its TMP with Temperate but uses a snow palette.
    for (x, y, image, palette, profile) in [
        (5, 9, "proad01.des", "isodes.pal", "SNOW"),
        (22, 6, "plat01.tem", "isosno.pal", "DESERT"),
    ] {
        let point = CellCoord { x, y };
        let cell = loaded
            .visuals
            .cells
            .iter()
            .find(|c| c.coord == point)
            .unwrap();
        let material = theater.material(cell.tile_index as usize).unwrap();
        assert_eq!(
            (material.image.as_str(), material.palette.as_str()),
            (image, palette)
        );
        assert_eq!(
            loaded.map.cell(point).unwrap().land_type,
            LandType::Road as u8
        );
        assert_eq!(theater.biomes[&point], profile);
    }
    for (x, profile) in [(13, "URBAN"), (14, "SNOW"), (15, "NEWURBAN")] {
        assert_eq!(theater.biomes[&CellCoord { x, y: 5 }], profile);
    }
}

// Explicit presentation MIX files may contain stale maps, tile tables or INI
// files. A map must never depend on any of them, even on a cold conversion.
fn verify_presentation_isolation(
    source: &retail::RetailSources,
    root: &Path,
    pack: &Path,
    key: &Path,
    input: &[u8],
    native: &[u8],
    expected: &(Vec<u64>, String),
) {
    let receipt = Scene::decode(native).unwrap().receipt;
    let dependency = receipt
        .dependencies
        .iter()
        .find(|(_, value)| value.is_some())
        .unwrap()
        .0;
    let assets = pack.join("assets");
    fs::create_dir(&assets).unwrap();
    for (file, pixel) in [("a.mix", b"a"), ("b.mix", b"b")] {
        let mut entries: Vec<(&str, &[u8])> = vec![
            ("rules.ini", b"[Entity:Unwanted]"),
            ("rulesmd.ini", b"invalid"),
            ("skirmish.ini", b"invalid"),
            ("XMP20T6.MAP", b"invalid"),
            ("urbannmd.ini", b"invalid"),
            ("marker.bin", pixel),
        ];
        if !entries
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(dependency))
        {
            entries.push((dependency, b"invalid"));
        }
        fs::write(assets.join(file), retail::fixtures::mix(&entries)).unwrap();
    }
    let a = "[Mix:A]\nFile=a.mix\n";
    let b = "[Mix:B]\nFile=b.mix\n";
    for (manifest, marker) in [
        (String::new(), None),
        (format!("{a}{b}"), Some(b'a')),
        (format!("{b}{a}"), Some(b'b')),
    ] {
        fs::write(pack.join("assets.ini"), manifest).unwrap();
        let mut sources = source.clone();
        sources.mount_map_assets(pack).unwrap();
        let cold = retail::fixtures::TempDir::new();
        let prepare = |bytes: &[u8]| {
            prepare_at(root, Some(pack), bytes, &sources, &cold.0, companion).unwrap()
        };
        let (from_map, pending) = prepare(input);
        let pending = pending.unwrap();
        assert_eq!(pending.0.file_name(), key.file_name());
        assert_eq!(pending.1.as_slice(), native);
        assert_eq!(from_map.receipt.dependencies, receipt.dependencies);
        pending.publish().unwrap();
        let (cached, pending) = prepare(input);
        assert!(pending.is_none());
        let (ready, pending) = prepare(native);
        assert!(pending.is_none());
        for scene in [from_map, cached, ready] {
            assert_eq!(scene.receipt.dependencies, receipt.dependencies);
            assert_eq!(&replay(scene, pack), expected);
        }
        assert!(matches(&receipt, &sources));
        sources.mount_pack(pack).unwrap();
        assert_eq!(sources.read("marker.bin", 1).unwrap().map(|x| x[0]), marker);
        if marker.is_some() {
            assert!(
                !matches(&receipt, &sources),
                "control must distinguish the poisoned inputs"
            );
        }
        eprintln!(
            "M10 assets marker={marker:?} key={} receipt={} dependencies={} replay={} frames={} final={:016x}",
            key.file_stem().unwrap().to_string_lossy(),
            digest(native),
            receipt.dependencies.len(),
            expected.1,
            expected.0.len(),
            expected.0.last().unwrap()
        );
    }
}
