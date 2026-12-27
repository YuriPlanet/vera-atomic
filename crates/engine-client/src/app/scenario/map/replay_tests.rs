// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Independent retail replay verification with a tiny synthetic archive stack.
use super::{outside_edge_tests, *};
use crate::app::session::{RuleLayerFile, ScenarioSession};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Files {
    dir: PathBuf,
    tile: String,
}

impl Drop for Files {
    fn drop(&mut self) {
        for name in [
            "ra2md.mix",
            "ra2.mix",
            "maps.mix",
            "urbannmd.ini",
            "rulesmd.ini",
            &self.tile,
        ] {
            let _ = fs::remove_file(self.dir.join(name));
        }
        let _ = fs::remove_dir(&self.dir);
    }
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
fn retail_verification_reloads_matching_retained_map_with_and_without_scene() {
    let source = Synthetic::new().unwrap();
    let theater = Theater::from_ini("theater.ini", THEATER.as_bytes(), "ubn").unwrap();
    let tile = theater.filename(0).unwrap().to_ascii_lowercase();
    let dir = std::env::temp_dir().join(format!(
        "vera-retail-outside-replay-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    let files = Files { dir, tile };
    for name in ["urbannmd.ini", "rulesmd.ini", files.tile.as_str()] {
        fs::write(files.dir.join(name), &*source.0[name]).unwrap();
    }
    fs::write(files.dir.join("ra2md.mix"), mix(&[])).unwrap();
    fs::write(files.dir.join("ra2.mix"), mix(&[])).unwrap();
    let text = outside_edge_tests::MAP
        .replace(
            "0=Neutral,BUILDING,256,25,10,64",
            "0=Neutral,BUILDING,256,1,1,64",
        )
        .replace("1=Neutral,BUILDING,256,1,1,64\n", "");
    fs::write(
        files.dir.join("maps.mix"),
        mix(&[("test.map", text.as_bytes())]),
    )
    .unwrap();
    let scene_text = outside_edge_tests::SCENE.replace("Cell=11,15", "Cell=14,14");
    let scene = SceneFile::parse("scene.ini", &scene_text).unwrap();
    let rules = RuleLayerFile::new(
        "rules.ini".into(),
        outside_edge_tests::RULES.replace("OutsidePlayableTag=PermitOutside\n", ""),
    );
    let root = &files.dir;
    let base = retail::load_retail_scene_map(
        root,
        "maps.mix",
        "test.map",
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    let outside = outside_configuration_with_force(&base, Some(&scene), Some(&rules), true)
        .unwrap()
        .unwrap();
    let mut options = scene.retail().unwrap().projection();
    options.retain_outside_playable = true;
    options.outside_structure_cells = outside;
    let loaded = retail::load_retail_scene_map(root, "maps.mix", "test.map", &options).unwrap();
    assert_ne!(base.map.fingerprint(), loaded.map.fingerprint());
    let mut session = ScenarioSession::from_retail_scene(loaded, Some(&rules), &scene).unwrap();
    let replay = session.record_empty(3).unwrap();
    assert_eq!(
        ScenarioSession::verify_retail(
            root,
            "maps.mix",
            "test.map",
            &replay,
            Some(&rules),
            Some(&scene)
        )
        .unwrap()
        .len(),
        3
    );

    let simple = retail::load_retail_scene_map(
        root,
        "maps.mix",
        "test.map",
        &ProjectionOptions {
            retain_outside_playable: true,
            ..ProjectionOptions::default()
        },
    )
    .unwrap();
    let compiled = crate::app::session::compile_scenario_rules(None).unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let setup = engine_sim::Command::Spawn {
        template: scout,
        house: engine_sim::HouseId(0),
        position: engine_sim::Position {
            x: engine_math::SimFixed::from_bits((14_i64 << 32) + (1_i64 << 31)),
            y: engine_math::SimFixed::from_bits((14_i64 << 32) + (1_i64 << 31)),
        },
    };
    let mut host = crate::session::SessionHost::new(
        simple.map,
        compiled,
        vec![engine_sim::HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![setup],
    )
    .unwrap();
    host.start_recording().unwrap();
    for _ in 0..3 {
        host.step(&[]).unwrap();
    }
    let replay = host.finish_recording().unwrap();
    assert_eq!(
        ScenarioSession::verify_retail(root, "maps.mix", "test.map", &replay, None, None)
            .unwrap()
            .len(),
        3
    );
}
