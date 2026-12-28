// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    fixtures::{TempDir, empty_install, mix},
    open_visual_sources,
};
use engine_assets::{ArchiveSource, AssetError};
use std::{fs, sync::Arc};

const FIRST: &str = "[Mix:First]\nFile=mods/Head.mix/inside.mix\n";
const SECOND: &str = "[Mix:Second]\nFile=mods/Head.mix\nRoot=Install\n";

fn value(source: &dyn ArchiveSource, name: &str) -> Vec<u8> {
    source.read(name, 64).unwrap().unwrap().to_vec()
}

#[test]
fn named_mounts_use_the_author_order_isolate_roots_and_refresh_caches() {
    let pack = TempDir::new();
    let install = empty_install();
    for path in [pack.0.join("assets/mods"), install.0.join("mods")] {
        fs::create_dir_all(path).unwrap();
    }
    // The first archive contains a file with the same name as the second.
    // The second must still be opened directly from the installation.
    let nested = mix(&[
        ("dot.shp", b"first"),
        ("mods/head.mix", b"not a mix"),
        ("rules.ini", b"ignored"),
    ]);
    pack.put(
        "assets/mods/head.mix",
        &mix(&[("inside.mix", &nested), ("private.shp", b"outer")]),
    );
    install.put(
        "mods/head.mix",
        &mix(&[("dot.shp", b"second"), ("only.shp", b"ok")]),
    );
    install.put("dot.shp", b"install");
    pack.put("assets.ini", format!("{FIRST}{SECOND}").as_bytes());
    let mut source = open_visual_sources(&install.0).unwrap();
    source.mount_map_assets(&pack.0).unwrap();
    assert_eq!(value(&source, "dot.shp"), b"install");
    assert!(source.read("rules.ini", 32).unwrap().is_none());
    let map = source.clone();
    source.mount_pack(&pack.0).unwrap();
    let (name, data) = source.read_with_origin("DOT.shp", 10).unwrap().unwrap();
    assert_eq!((name, &*data), ("First", b"first".as_slice()));
    assert_eq!(value(&source, "only.shp"), b"ok");
    assert!(source.read("private.shp", 10).unwrap().is_none());
    assert!(source.read("dot.shp", 4).is_err());
    assert!(source.open_mix("none.mix", 1024).unwrap().is_none());
    let first = source.open_mix("@first", nested.len()).unwrap().unwrap();
    assert!(matches!(
        source.open_mix("@First", nested.len() - 1),
        Err(AssetError::ReadLimitExceeded { .. })
    ));
    let icons = source.cameo_source().unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &icons.open_mix("@FIRST", 1024).unwrap().unwrap()
    ));
    assert!(icons.open_mix("@unknown", 1024).unwrap().is_none());
    let old = Arc::downgrade(&first);
    drop(first);
    pack.put("assets.ini", format!("{SECOND}{FIRST}").as_bytes());
    pack.put("assets/none.mix", &mix(&[]));
    source.mount_pack(&pack.0).unwrap();
    assert!(source.open_mix("none.mix", 1024).unwrap().is_some());
    assert_eq!(value(&source, "dot.shp"), b"second");
    assert_eq!(value(&icons, "dot.shp"), b"first");
    drop(icons);
    assert!(old.upgrade().is_none());
    pack.put("assets/dot.shp", b"loose");
    source.mount_pack(&pack.0).unwrap();
    assert_eq!(value(&source, "dot.shp"), b"loose");
    assert_eq!(value(&map, "dot.shp"), b"install");
    let fresh = TempDir::new();
    source.mount_pack(&fresh.0).unwrap();
    assert_eq!(value(&source, "dot.shp"), b"install");
    assert!(source.open_mix("@first", 1024).unwrap().is_none());
}

#[test]
fn failed_required_mount_preserves_the_active_generation_optional_reports_its_source() {
    let pack = TempDir::new();
    let install = empty_install();
    let mut source = open_visual_sources(&install.0).unwrap();
    pack.put("assets.ini", FIRST.as_bytes());
    assert!(source.mount_pack(&pack.0).is_err());
    fs::create_dir(pack.0.join("assets")).unwrap();
    let good = "[Mix:Good]\nFile=ok.mix\n";
    pack.put("assets.ini", good.as_bytes());
    let mut over = mix(&[("bad", b"x")]);
    over[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut trailer = mix(&[("bad", b"x")]);
    trailer.push(1);
    pack.put("assets/ok.mix", &mix(&[("good.shp", b"abc")]));
    source.mount_pack(&pack.0).unwrap();
    for bad in [
        vec![1, 2, 3],
        over,
        trailer,
        mix(&[("dup", b"1"), ("DUP", b"2")]),
    ] {
        pack.put("assets/bad.mix", &bad);
        let fail = "[Mix:Invalid]\nFile=bad.mix\n";
        pack.put("assets.ini", format!("{fail}{good}").as_bytes());
        let error = source.mount_pack(&pack.0).unwrap_err().to_string();
        assert!(
            error.contains("assets.ini:2 [Mix:Invalid] Pack/bad.mix"),
            "{error}"
        );
        assert_eq!(value(&source, "good.shp"), b"abc");
        assert!(source.mount_warnings().is_empty());
        pack.put(
            "assets.ini",
            format!("{fail}Required=no\n{good}").as_bytes(),
        );
        source.mount_pack(&pack.0).unwrap();
        assert_eq!(source.mount_warnings().len(), 1);
        assert!(source.mount_warnings()[0].contains("skipped optional"));
        assert_eq!(value(&source, "good.shp"), b"abc");
        assert!(source.open_mix("@Invalid", 4096).unwrap().is_none());
        pack.put("assets.ini", good.as_bytes());
        source.mount_pack(&pack.0).unwrap();
    }
    // An optional declaration doesn't excuse path or syntax errors.
    pack.put("assets.ini", b"[Mix:Other]\nFile=../x.mix\nRequired=no");
    assert!(source.mount_pack(&pack.0).is_err());
    assert_eq!(value(&source, "good.shp"), b"abc");
}

#[test]
fn shared_qualified_images_cannot_cross_directories_or_exceed_new_limits() {
    let install = empty_install();
    let pack = TempDir::new();
    fs::create_dir(pack.0.join("assets")).unwrap();
    let side = mix(&[("icon.shp", b"side")]);
    let lang = mix(&[
        ("ui.mix", &side),
        ("cameomd.mix", &mix(&[("only.shp", b"cameo")])),
    ]);
    pack.put("assets/langmd.mix", &lang);
    let mut source = open_visual_sources(&install.0).unwrap();
    source.mount_pack(&pack.0).unwrap();
    let first = source.open_mix("LANGMD.MIX", lang.len()).unwrap().unwrap();
    fs::remove_file(pack.0.join("assets/langmd.mix")).unwrap();
    let icons = source.cameo_source().unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &icons.open_mix("langmd.mix", 2048).unwrap().unwrap()
    ));
    assert!(icons.open_mix("LANGMD.mix", lang.len() - 1).is_err());
    assert!(source.open_mix("ui.mix", 100).unwrap().is_none());
    let child = icons.open_mix("ui.mix", 100).unwrap().unwrap();
    assert_eq!(value(child.as_ref(), "icon.shp"), b"side");
    assert!(icons.open_mix("UI.mix", side.len() - 1).is_err());
    assert_eq!(value(&icons, "only.shp"), b"cameo");
    assert!(source.read("only.shp", 32).unwrap().is_none());
    assert!(icons.open_mix("../evil.mix", 512).is_err());
}

#[test]
fn one_outer_archive_many_views_and_bounded_misses() {
    let root = empty_install();
    let pack = TempDir::new();
    fs::create_dir(pack.0.join("assets")).unwrap();
    let a = mix(&[("a.shp", b"A")]);
    let b = mix(&[("b.shp", b"B")]);
    let outer = mix(&[("a.mix", &a), ("b.mix", &b)]);
    pack.put("assets/file.mix", &outer);
    pack.put(
        "assets.ini",
        b"[Mix:A]\nFile=file.mix/a.mix\n[Mix:B]\nFile=FILE.MIX/b.mix",
    );
    let mut source = open_visual_sources(&root.0).unwrap();
    source.mount_pack(&pack.0).unwrap();
    assert_eq!(value(&source, "a.shp"), b"A");
    assert_eq!(value(&source, "b.shp"), b"B");
    let usage = source.archive_usage();
    assert_eq!(
        (usage.bytes, usage.entries, usage.archives),
        (outer.len(), 4, 3)
    );
    let mut exhausted = false;
    for n in 0..=256 {
        if let Err(AssetError::InvalidMixHeader { .. }) =
            source.open_mix(&format!("absent{n}.mix"), 64)
        {
            exhausted = true;
            break;
        }
    }
    assert!(exhausted);
    assert!(source.open_mix("@a", a.len()).unwrap().is_some());
}

#[test]
#[ignore = "requires local original game assets"]
fn retail_pack_generation_uses_real_archives_and_reports_the_winning_layer() {
    use engine_assets::{pal_file::Palette, shp_file::ShpFile};
    use std::{
        path::{Path, PathBuf},
        time::Instant,
    };
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let mut source = open_visual_sources(&root).unwrap();
    let start = Instant::now();
    source.mount_pack(&pack).unwrap();
    let elapsed = start.elapsed();
    let present = root.join("expandmd02.mix").exists();
    assert_eq!(source.mount_warnings().is_empty(), present);
    let probe = |name: &str| {
        let (origin, data) = source
            .read_with_origin(name, 32 << 20)
            .unwrap()
            .unwrap_or_else(|| panic!("missing {name}"));
        eprintln!("M10 {name} from {origin}, bytes={}", data.len());
        (origin, data)
    };
    let (origin, pal) = probe(if present { "animts.pal" } else { "anim.pal" });
    Palette::from_bytes(&pal).unwrap();
    if present {
        let explicit = source
            .open_mix("@Archive_ExpansionArt", 128 << 20)
            .unwrap()
            .unwrap();
        assert_eq!(origin, "Archive_ExpansionArt");
        for name in ["digits.shp", "FLHAEANIM.SHP"] {
            let (layer, bytes) = probe(name);
            assert_eq!(layer, "Archive_ExpansionArt");
            assert_eq!(
                bytes.as_ptr(),
                explicit.read(name, 32 << 20).unwrap().unwrap().as_ptr()
            );
            let shp = ShpFile::from_bytes_bounded(&bytes, 16 << 20).unwrap();
            assert!(shp.frames.iter().any(|f| f.pixels.iter().any(|&p| p != 0)));
            eprintln!(
                "M10 {name} {}x{} frames={}",
                shp.width,
                shp.height,
                shp.frames.len()
            );
        }
    }
    if !present {
        assert_eq!(origin, "installation");
        assert!(
            source
                .open_mix("@Archive_ExpansionArt", 1 << 30)
                .unwrap()
                .is_none()
        );
    }
    let (_, font) = probe("game.fnt");
    assert!(engine_assets::hud::BitmapFont::parse(&font).is_some());
    let icons = source.cameo_source().unwrap();
    let lang = icons.open_mix("langmd.mix", 1 << 30).unwrap().unwrap();
    assert!(Arc::ptr_eq(
        &lang,
        &source.open_mix("LANGMD.MIX", 1 << 30).unwrap().unwrap()
    ));
    let old = source.archive_usage();
    let start = Instant::now();
    source.mount_pack(&pack).unwrap();
    eprintln!(
        "M10 assets declared={present} cold={elapsed:?} remount={:?} cache={old:?}",
        start.elapsed()
    );
}
