// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    app::cncnet,
    geometry::{self, CacheStats, StaticGeometry},
    gpu,
};
use std::{path::PathBuf, time::Instant};

#[test]
#[ignore = "requires installed MIX data, converter and GPU"]
fn retail_mixed_theater_geometry_and_regions() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let mixed = include_str!("../../../scenarios/skirmish-pack/examples/mixed.amap");
    let mut single = mixed
        .replace("=Garden.Path", "=Temperate.Path")
        .replace("\r\n", "\n");
    for set in ["Snow", "Urban", "NewUrban", "Desert", "Lunar"] {
        single = single
            .replace(&format!("={set}."), "=Temperate.")
            .replace(&format!("={set}\n"), "=Temperate\n");
    }
    let mut control = None;
    for (name, map) in [("single", single.as_str()), ("mixed", mixed)] {
        let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
        let start = Instant::now();
        let (_, mut session, art) =
            cncnet::load_session_with_art_from_inputs(&root, options, map.as_bytes(), Some(&pack))
                .unwrap();
        let assembled = start.elapsed();
        let host = &session.host;
        let cfg = VisualConfig::compile_for_map(
            "visuals.ini",
            &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
            host.rules(),
            host.symbols(),
            &art.theater,
            &art.biomes,
        )
        .unwrap();
        assert_eq!(
            art.biomes.values().collect::<BTreeSet<_>>().len(),
            if name == "mixed" { 6 } else { 1 }
        );
        let mut scene =
            SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
        let packet = host.terrain();
        let cached =
            StaticGeometry::with_art(packet, &art.terrain, &CacheStats::default()).unwrap();
        let index = TerrainIndex::with_art(packet, &art.terrain).unwrap();
        let frame = host.snapshot();
        scene
            .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
            .unwrap();
        let ready = start.elapsed();
        let crossing = frame
            .entities
            .iter()
            .find(|e| e.x >> 32 == 14 && e.y >> 32 == 5)
            .unwrap()
            .handle;
        let tex = cached.texture().unwrap();
        let bytes = tex.rgba.len() + tex.depth.len() + 2 * tex.indices.len() + tex.palette.len();
        for (i, zoom) in [0.75, 1., 1.25].into_iter().enumerate() {
            let camera = Camera {
                center: [150. + i as f32 * 15., 375.],
                zoom,
                size: [1200., 650.],
            };
            for (x, y) in [(7, 7), (12, 6), (17, 10), (20, 8)] {
                let screen = camera.screen(crate::project_cell(x, y, index.height(x, y)));
                assert_eq!(index.pick_cell(&camera, screen), Some((x, y)));
            }
            let [cx, cy] = camera.screen(crate::project_cell(14, 5, 0));
            assert!((-20..=20).any(|dy| (-30..=30).step_by(3).any(|dx| pick(
                &camera,
                &index,
                &scene.sprites,
                [cx + dx as f32, cy + dy as f32]
            ) == Some(crossing))));
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &cached,
                (&frame, &[], &scene.sprites),
                &BTreeSet::new(),
                None,
                &[],
            );
            let mut out = pollster::block_on(gpu::profile_offscreen_cycle(
                &camera,
                &cached,
                &geo,
                if i == 0 { 40 } else { 2 },
                true,
            ))
            .unwrap();
            assert_eq!(out.draw_calls.terrain, 1);
            assert!(
                out.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[..3] != [0, 0, 0])
                    .count()
                    > 100_000
            );
            if i == 0 {
                out.frame_times.sort();
                eprintln!(
                    "M9 {name} assembly={assembled:?} ready={ready:?} cells={} entities={} tiles={} atlas={}x{} bytes={bytes} palettes={} P95={:?} draws={:?}",
                    packet.cells.len(),
                    frame.entities.len(),
                    art.terrain.tiles.len(),
                    tex.width,
                    tex.height,
                    tex.palette.len() / 1024,
                    out.frame_times[37],
                    out.draw_calls
                );
                capture::png("m9-1b", name, [1200, 650], &out.rgba);
            }
        }
        assert_eq!(tex.palette.len() == 1024, name == "single");
        let unit = frame.entities.iter().find(|e| e.house == 0).unwrap();
        let id = engine_sim::EntityId::from_wire(unit.handle.0).unwrap();
        let initial = host.sim().position(id).unwrap();
        check_memory(&mut scene, frame, &index, host);
        session.host.start_recording().unwrap();
        session
            .host
            .step(&[engine_sim::Command::Move {
                house: engine_sim::HouseId(0),
                entities: vec![id],
                target: CellCoord { x: 9, y: 3 },
                append: false,
            }])
            .unwrap();
        for _ in 1..64 {
            session.host.step(&[]).unwrap();
        }
        assert_ne!(initial, session.host.sim().position(id).unwrap());
        let recording = session.host.finish_recording().unwrap();
        let stream = session.host.verify(&recording).unwrap();
        if let Some(expected) = control.take() {
            assert_eq!(stream, expected);
        } else {
            control = Some(stream);
        }
    }
}

fn check_memory(
    scene: &mut SceneVisuals,
    mut frame: RenderFramePacket,
    index: &TerrainIndex,
    host: &crate::session::SessionHost,
) {
    use engine_render_proto::fog::{FogMode, FogView};
    let view = |state| FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 30,
        height: 20,
        cells: vec![state; 600].into(),
    };
    frame.observer = Some(0);
    frame.fog = Some(view(2));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    let building = frame
        .entities
        .iter()
        .find(|e| e.x >> 32 == 14 && e.y >> 32 == 5)
        .unwrap()
        .handle;
    let body = scene
        .sprites
        .instances
        .iter()
        .find(|s| s.entity == building && s.primary)
        .unwrap()
        .frame
        .clone();
    frame.frame += 1;
    frame.entities.clear();
    frame.fog = Some(view(1));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    assert!(
        scene
            .sprites
            .instances
            .iter()
            .any(|s| std::sync::Arc::ptr_eq(&s.frame, &body) && !s.pickable)
    );
    frame.frame += 1;
    frame.fog = Some(view(2));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    assert!(
        !scene
            .sprites
            .instances
            .iter()
            .any(|s| std::sync::Arc::ptr_eq(&s.frame, &body))
    );
}

#[test]
#[ignore = "requires installed MIX data, converter and GPU"]
fn retail_skirmish_pack_ecology_scene() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let map = include_str!("../../../scenarios/skirmish-pack/examples/ecology.amap");
    let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();

    let (_, session, art) =
        cncnet::load_session_with_art_from_inputs(&root, options, map.as_bytes(), Some(&pack))
            .unwrap();

    let host = &session.host;
    let cfg = VisualConfig::compile_for_map(
        "visuals.ini",
        &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
        &art.theater,
        &art.biomes,
    )
    .unwrap();
    let mut scene = SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
    scene.set_map_overlays(art.map_overlays.clone());
    let packet = host.terrain();
    let cached = StaticGeometry::with_art(packet, &art.terrain, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(packet, &art.terrain).unwrap();
    let frame = host.snapshot();
    scene
        .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
        .unwrap();

    for name in [
        "MapGAWALL",
        "MapNAWALL",
        "MapGAFWLL",
        "MapGASAND",
        "MapCAFNCP",
        "MapCAFNCB",
        "MapCAFNCW",
        "MapCAKRMW",
        "MapCRATE",
        "MapWCRATE",
        "TIBTRE01",
        "TIBTRE02",
        "TIBTRE03",
        "POLE01",
        "SIGN01",
        "TRFF01",
        "HDSTN01",
    ] {
        let id = host.symbols().template(name).unwrap().0;
        assert!(frame.entities.iter().any(|e| e.template_id == id), "{name}");
    }
    let camera = Camera {
        center: [45., 375.],
        zoom: 1.25,
        size: [1200., 650.],
    };
    let geo = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &scene.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let out = pollster::block_on(gpu::profile_offscreen_cycle(
        &camera, &cached, &geo, 2, true,
    ))
    .unwrap();
    assert_eq!(out.draw_calls.terrain, 1);
    assert!(
        out.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] != [0, 0, 0])
            .count()
            > 100_000
    );

    capture::png("m9-2", "ecology", [1200, 650], &out.rgba);
}
