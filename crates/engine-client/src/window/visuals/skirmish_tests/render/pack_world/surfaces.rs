// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the real skirmish theme on maps with ore and open water.
use super::*;

fn different(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count()
}

fn shore(w: &World) -> [f32; 2] {
    let map = w.host.map();
    let water = engine_schema::LandType::Water as u8;
    let mut candidates = map
        .cells()
        .filter(|(c, t)| t.land_type == water && map.is_playable(*c) != Some(false))
        .filter(|(c, _)| {
            [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(x, y)| {
                map.cell(CellCoord {
                    x: c.x + x,
                    y: c.y + y,
                })
                .is_some_and(|t| t.land_type != water)
            })
        })
        .collect::<Vec<_>>();
    candidates.sort_by_key(|(c, _)| (c.y, c.x));
    assert!(!candidates.is_empty(), "fixture must have a shoreline");
    let (cell, tile) = candidates[candidates.len() / 2];
    project_cell(cell.x, cell.y, tile.height)
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_surface_glints_and_density() {
    let mut w = World::alamo();
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    w.frame = w.host.snapshot();
    w.visuals
        .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
        .unwrap();
    let (begin, [x, y]) = w.visuals.first_twinkle(w.frame.frame + 4);
    let ore = project_cell(x, y, w.index.height(x, y));

    eprintln!(
        "TWNK1 f{begin} at ({x},{y}), {} resources",
        w.frame.resources.len()
    );
    while w.host.sim().frame() < begin - 4 {
        w.host.step(&[]).unwrap();
    }
    let mut changed = 0;
    let mut seq = Vec::new();
    w.camera.zoom = 1.5;
    w.camera.size = [460., 300.];
    for i in 0..if recording { 63 } else { 18 } {
        w.frame = w.host.snapshot();
        w.camera.center = ore;
        let image = w.draw("ore", &format!("{i:03}"));
        if i < 18 {
            changed += different(&image, &w.render_with_lights(false));
            let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
            let clip = cfg
                .animations
                .clips
                .iter()
                .position(|a| a.name == "TWNK1")
                .unwrap();
            let v = assets
                .resolve_animation(cfg, clip, (i as u64).saturating_sub(4))
                .unwrap();

            let key = w
                .visuals
                .sprites
                .instances
                .iter()
                .filter(|s| {
                    s.position[0].floor() == x as f32
                        && s.position[1].floor() == y as f32
                        && std::sync::Arc::ptr_eq(&s.frame, &v.frame)
                })
                .map(|s| std::sync::Arc::clone(&s.frame))
                .collect::<Vec<_>>();
            assert_eq!(key.len(), usize::from((4..16).contains(&i)), "clip at {i}");
            if let Some(first) = key.first() {
                seq.push(first.clone());
            }
        }

        w.host.step(&[]).unwrap();
    }
    let stages = seq
        .windows(2)
        .filter(|p| !std::sync::Arc::ptr_eq(&p[0], &p[1]))
        .count()
        + 1;
    eprintln!("SHP stages {stages}, glint pixel diffs {changed:?}");
    assert_eq!(stages, 6);
    assert!(changed > 0);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_surface_coast() {
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
        "SMCV",
        "DeploySoviet",
        "NACNST",
        |_| {},
    );
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    w.camera.zoom = 1.;
    w.camera.center = shore(&w);
    let mut changed = 0;
    for i in 0..if recording { 63 } else { 10 } {
        w.frame = w.host.snapshot();
        let image = w.draw("coast", &format!("{i:03}"));
        if i < 10 {
            changed += different(&image, &w.render_with_lights(false));
        }
        w.host.step(&[]).unwrap();
    }
    eprintln!("water pixels changed {changed} at {:?}", w.camera.center);
    assert!(changed > 0);
}
