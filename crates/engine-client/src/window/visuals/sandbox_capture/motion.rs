// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A fresh normal-command scenario checks the composed AMCV shadow in motion.
use super::*;
use std::path::Path;

pub(super) fn assert_moving_amcv_shadow(root: &Path, dir: &Path) {
    let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let (loaded, art) =
        load_scenario_map_with_art(&dir.join("yrsandbox.map"), root, &scene).unwrap();
    let mut session =
        ScenarioSession::from_map_with_scene(loaded.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    host.enable_presentation();
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(dir.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let mut terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let frame = advance(host, &mut visuals, &index, &[]);
    let amcv = find(host, "AMCV");
    let camera = camera_at(&frame, amcv);
    let initial = host.sim().position(amcv).unwrap();
    let start = initial.cell_floor();
    let command = Command::Move {
        house: HouseId(0),
        entities: vec![amcv],
        target: engine_map::CellCoord {
            x: start.x,
            y: start.y + 4,
        },
        append: false,
    };
    let mut observed = false;
    for tick in 0..30 {
        let frame = advance(
            host,
            &mut visuals,
            &index,
            if tick == 0 {
                std::slice::from_ref(&command)
            } else {
                &[]
            },
        );
        let actor = frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(amcv.to_wire()))
            .unwrap();
        let position = host.sim().position(amcv).unwrap();
        if tick % 6 != 0 || actor.facing == 0 || position == initial {
            continue;
        }
        let shadow = visuals
            .sprites
            .instances
            .iter()
            .find(|s| s.entity == Handle(amcv.to_wire()) && s.frame.darken())
            .unwrap()
            .clone();
        let image = capture(
            host,
            &frame,
            &visuals,
            &index,
            &mut terrain,
            &camera,
            "sandbox-amcv-moving-shadow",
        );
        let control = capture_variant(
            host,
            &frame,
            &visuals,
            &index,
            &mut terrain,
            &camera,
            "sandbox-amcv-moving-shadow-control",
            Some(Handle(amcv.to_wire())),
            true,
            None,
            0,
        );
        let changed = changed_pixels(&image, &control, &camera, &shadow);
        if changed > 0 {
            assert_ne!(
                host.sim().position(amcv).unwrap(),
                initial,
                "normal command must move the AMCV"
            );
            println!(
                "amcv_moving_shadow tick={tick} facing={} changed={changed}",
                actor.facing
            );
            record_roi("amcv-moving-shadow", changed);
            observed = true;
            break;
        }
    }
    assert!(
        observed,
        "moving AMCV shadow must darken the composed scene"
    );
}
