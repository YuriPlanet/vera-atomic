// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::{
    bundle, cncnet,
    map_package::{Receipt, Scene},
};
use engine_map::{StaticMap, retail::TerrainVisualCell, theater::Theater};
use engine_schema::vrules::{StripMode, export_runtime_rules};

const ANCHOR: CellCoord = CellCoord { x: 4, y: 1 };

fn scene(anchor: bool) -> Scene {
    let mut loaded = super::super::retail_scene::tests::fixture();
    loaded.map = StaticMap::from_cells(
        loaded
            .map
            .cells()
            .map(|(c, mut tile)| {
                tile.blocked = c == ANCHOR;
                (c, tile)
            })
            .collect(),
    )
    .unwrap();
    if anchor {
        loaded.map = loaded.map.with_fixture_anchors(&[ANCHOR]).unwrap();
    }
    loaded.visuals.theater = Theater::from_materials(
        "tem",
        vec![engine_map::theater::TileMaterial {
            image: "clear01.tem".into(),
            palette: "isotem.pal".into(),
            variants: true,
            seed: 0,
            shadow: Some(0),
        }],
    )
    .unwrap();
    loaded.visuals.cells = loaded
        .map
        .cells()
        .map(|(coord, t)| TerrainVisualCell {
            coord,
            tile_index: 0,
            subtile: 0,
            ramp: Some(t.ramp),
        })
        .collect();
    Scene {
        loaded,
        parts: cncnet::map::extract(b"[Waypoints]\n0=1001\n").unwrap(),
        receipt: Receipt::default(),
    }
}

fn source() -> Pack {
    Pack::read(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack"),
        "",
        1,
    )
    .unwrap()
}
fn launch(scene: Scene, pack: Pack) -> Result<ScenarioSession, Box<dyn Error>> {
    let config = cncnet::parse("[Settings]\nUnitCount=0\n", "")?;
    ScenarioSession::from_spawn_pack(scene.loaded, &config, &scene.parts, pack)
}
#[test]
fn static_fixture_on_blocked_substrate_requires_unique_anchor_and_round_trips_f9() {
    let pack = source();
    assert!(launch(scene(false), pack.clone()).is_err());
    let mut overlap = scene(true);
    overlap
        .loaded
        .objects
        .terrain
        .push(overlap.loaded.objects.terrain[0].clone());
    assert!(launch(overlap, pack.clone()).is_err());
    let data = scene(true).encode().unwrap();
    let native = Scene::decode(&data).unwrap();
    let map = &native.loaded.map;
    assert!(map.fixture_anchor(ANCHOR));
    assert!(map.cell(ANCHOR).unwrap().blocked);
    let dir = std::env::temp_dir().join(format!("atomic-fixture-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    bundle::write_map(&dir.join("map.vamap"), map).unwrap();
    std::fs::write(
        dir.join("runtime.vrules"),
        export_runtime_rules(&pack.compiled, StripMode::Bindings).unwrap(),
    )
    .unwrap();
    let mut session = launch(native, pack).unwrap();
    let sim = session.host.sim();
    let tree = session.host.symbols().template("TREE01").unwrap();
    assert!(
        sim.entities()
            .any(|e| sim.template(e) == Some(tree)
                && sim.position(e).unwrap().cell_floor() == ANCHOR)
    );
    let replay = session.record_empty(40).unwrap();
    replay.write_file(dir.join("session.vareplay")).unwrap();
    assert_eq!(
        bundle::verify(&dir).unwrap(),
        session.host.verify(&replay).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn scene_rejects_bad_checksum_missing_tiles_and_overlapping_start_cells() {
    let mut data = scene(true).encode().unwrap();
    data[47] ^= 1;
    assert!(Scene::decode(&data).is_err());
    let mut bad = scene(true);
    bad.parts.starts.insert(1, CellCoord { x: 1, y: 1 });
    assert!(Scene::decode(&bad.encode().unwrap()).is_err());
    let mut bad = scene(true);
    bad.loaded.visuals.cells.pop();
    assert!(Scene::decode(&bad.encode().unwrap()).is_err());
}
