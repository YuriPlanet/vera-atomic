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

pub(super) fn coast_view() -> World {
    World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    )
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_surface_coast() {
    let mut w = coast_view();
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

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_pack_shore_wave() {
    let mut w = coast_view();
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    w.camera.center = shore(&w);
    w.camera.center[0] -= 220.;
    w.camera.zoom = 1.5;
    let mut phases = Vec::new();
    for i in 0..if recording { 60 } else { 16 } {
        w.frame = w.host.snapshot();
        let on = w.draw("shore", &format!("{i:03}"));
        if i % 5 == 0 && i <= 15 {
            let mut style = w.visuals.config().unwrap().terrain_animation().unwrap();
            let motion = style.shore.take().expect("compiled shore settings");
            assert_eq!(
                (motion.period_ms, motion.reach, motion.gain),
                (2000, 10, 28)
            );
            w.visuals.assets.as_mut().unwrap().0.terrain_animation = Some(style);
            let off = w.render_scene();
            style.shore = Some(motion);
            w.visuals.assets.as_mut().unwrap().0.terrain_animation = Some(style);
            let mut lit = Vec::new();
            for (n, (before, after)) in off
                .as_chunks::<4>()
                .0
                .iter()
                .zip(on.as_chunks::<4>().0)
                .enumerate()
            {
                if before != after {
                    assert_eq!(before[3], after[3]);
                    assert!(before.iter().zip(after).all(|(a, b)| a <= b));
                    lit.push(n);
                }
            }
            phases.push(lit);
            if recording {
                capture::png(
                    "still",
                    &format!("{i:03}"),
                    w.camera.size.map(|v| v as u32),
                    &off,
                );
            }
        }
        w.host.step(&[]).unwrap();
    }
    eprintln!(
        "Bank motion on XMP03T4: {:?} changing samples across phases",
        phases.iter().map(Vec::len).collect::<Vec<_>>()
    );
    assert!(phases.iter().any(|s| !s.is_empty()));
    assert!(phases.windows(2).any(|s| s[0] != s[1]));
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_density_changes_use_current_cell_without_lag() {
    use std::sync::Arc;
    let mut w = World::alamo();
    w.frame = w.host.snapshot();
    // Pick a level patch of the real resource field. Drive both types with
    // the same observed quantities to isolate frame selection from economy.
    let first = *w
        .frame
        .resources
        .iter()
        .find(|r| {
            w.index.ramp(r.x, r.y) == Some(0)
                && w.frame.resources.iter().any(|other| {
                    other.x == r.x + 1
                        && other.y == r.y - 1
                        && other.height == r.height
                        && w.index.ramp(other.x, other.y) == Some(0)
                })
        })
        .unwrap();
    w.camera.center = project_cell(first.x, first.y, first.height);
    w.camera.center[0] += 30.;
    w.camera.size = [360., 148.];
    w.camera.zoom = 2.;
    let mut cells = [first; 2];
    cells[1].x += 1;
    cells[1].y -= 1;
    for (cell, name) in cells
        .iter_mut()
        .zip(["TileResource_OreField", "TileResource_GemField"])
    {
        cell.resource = w
            .host
            .symbols()
            .iter()
            .find(|s| s.kind == engine_schema::RuleKind::TileResource && s.name == name)
            .unwrap()
            .id;
        cell.capacity = 12;
    }
    let mut previous = [None, None];
    let mut counts = [0, 0];
    for (step, amount) in ((0..=12).rev().chain(1..=12)).enumerate() {
        w.frame.frame += 1;
        for c in &mut cells {
            c.amount = amount;
        }
        w.frame.resources = cells.to_vec().into();
        w.draw("density", &format!("{step:02}"));
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        for (k, c) in cells.iter().enumerate() {
            let expected = assets
                .resolve_resource_at(cfg, c.resource, amount, 12, [c.x, c.y], 0)
                .unwrap()
                .map(|v| v.frame);
            assert_eq!(expected.is_none(), amount == 0);
            let here = |sprite: &&crate::sprite::SpriteInstance| {
                sprite.position[0] == c.x as f32 + 0.5 && sprite.position[1] == c.y as f32 + 0.5
            };
            let matches = |frame: &Arc<_>| {
                w.visuals
                    .sprites
                    .instances
                    .iter()
                    .filter(here)
                    .filter(|s| Arc::ptr_eq(&s.frame, frame))
                    .count()
            };
            if let Some(old) = &previous[k] {
                assert_eq!(matches(old), 0, "stale stage at {step}/{k}");
            }
            if let Some(frame) = &expected {
                assert_eq!(matches(frame), 1, "density {amount}/{k}");
                counts[k] += 1;
            }
            previous[k] = expected;
        }
    }
    assert_eq!(counts, [24, 24]);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_naval_waterline_and_wake_pixels() {
    use engine_render_proto::{
        Layer,
        fx::{Cue, CueKind, Point, Pose},
    };
    let mut w = coast_view();
    let map = w.host.map();
    let water = engine_schema::LandType::Water as u8;
    // Require both complete tracks on navigable water, not a rectangular ocean.
    let center = map
        .cells()
        .map(|(c, _)| c)
        .find(|c| {
            (0..78).all(|frame| {
                [(-2.5, 1.5), (-0.5, 3.5)].into_iter().all(|(x, y)| {
                    let d = (frame + 1) as f32 / 16.;
                    let p = CellCoord {
                        x: c.x + (x + d).floor() as i32,
                        y: c.y + (y - d).floor() as i32,
                    };
                    map.is_playable(p) == Some(true)
                        && map
                            .cell(p)
                            .is_some_and(|t| t.land_type == water && !t.blocked)
                })
            })
        })
        .expect("two navigable tracks on the coastal map");
    let land = w.anchor;
    w.mask(FogCell::Visible, FogCell::Visible);
    w.anchor = center;
    w.camera.center = project_cell(center.x, center.y, w.index.height(center.x, center.y));
    w.camera.zoom = 1.5;
    w.frame.entities.clear();
    let a = w.add_display("DEST", [-2.5, 1.5, 0.], 57344, Layer::Ground);
    let b = w.add_display("LCRF", [-0.5, 3.5, 0.], 57344, Layer::Ground);
    // Reserve the unowned effects sentinel for transient animations.
    w.frame.entities[a].handle = Handle(100_001);
    w.frame.entities[b].handle = Handle(100_002);
    let id = w.frame.entities[a].handle;
    let mut changed = [[0; 2]; 2];
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let mut sinking_heights = Vec::new();
    for i in 0..78 {
        w.frame.frame += 1;
        w.frame.transient_fx.cues.clear();
        for entity in &mut w.frame.entities {
            entity.x += 1 << 28;
            entity.y -= 1 << 28;
        }
        if i == 54 {
            let boat = w.frame.entities.remove(a);
            for (sequence, x, y) in [
                (0, boat.x, boat.y),
                (1, (land.x as i64) << 32, (land.y as i64) << 32),
            ] {
                w.frame.transient_fx.cues.push(Cue {
                    frame: w.frame.frame,
                    sequence,
                    kind: CueKind::EntityDestroyed {
                        contact_source: None,
                        entity: if sequence == 0 { id } else { Handle(100_003) },
                        template: boat.template_id,
                        ability: None,
                        warhead: None,
                        pose: Some(Pose {
                            position: Point { x, y, z: boat.z },
                            layer: Layer::Ground,
                            surface_id: 0,
                        }),
                    },
                });
            }
        }
        w.visuals
            .update_with_terrain(
                &w.frame,
                &w.frame.transient_fx.cues,
                &[],
                Some(&w.index),
                Some(&w.host),
            )
            .unwrap();
        let sprites = &w.visuals.sprites.instances;
        assert!(
            !sprites.iter().any(|s| s.entity == Handle(100_003)),
            "a dry-land loss must not sink"
        );
        if i >= 54 {
            if let Some(s) = sprites.iter().find(|s| s.entity == id) {
                assert!(!s.pickable);
                let rows = s
                    .frame
                    .rgba()
                    .chunks_exact(s.frame.width as usize * 4)
                    .filter(|row| row.as_chunks::<4>().0.iter().any(|p| p[3] != 0))
                    .count();
                sinking_heights.push(rows);
            } else {
                assert!(i > 54);
            }
        }
        if recording || i == 35 {
            let pixels = w.render_scene();
            capture::png(
                "naval",
                &format!("{i:03}"),
                w.camera.size.map(|v| v as u32),
                &pixels,
            );
            if i == 35 {
                let saved = w.visuals.sprites.instances.clone();
                let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
                let index = cfg
                    .animations
                    .clips
                    .iter()
                    .position(|c| c.name == "WAKE1")
                    .unwrap();
                let frames = (0..10)
                    .map(|stage| assets.animation_frame(cfg, index, stage).unwrap().frame)
                    .collect::<Vec<_>>();
                w.visuals
                    .sprites
                    .instances
                    .retain(|s| !frames.iter().any(|f| std::sync::Arc::ptr_eq(f, &s.frame)));
                let bare = w.render_scene();
                let half = pixels.len() / 2;
                // Compare each wake above AND below its waterline. A constant
                // world depth clips the near half even with hundreds of visible pixels.
                let stride = w.camera.size[0] as usize * 4;
                for (lane, count) in changed.iter_mut().enumerate() {
                    let ship = &w.frame.entities[lane];
                    let [x, y, z] = crate::window::visuals::world(Point {
                        x: ship.x,
                        y: ship.y,
                        z: ship.z,
                    });
                    let y = w.camera.screen(crate::project(x, y, z))[1].round() as usize;
                    // Ignore a narrow strip at the anchor to exclude rounding noise.
                    let upper = lane * half..(y - 3) * stride;
                    let lower = (y + 3) * stride..(lane + 1) * half;
                    *count = [upper, lower].map(|r| different(&pixels[r.clone()], &bare[r]));
                }
                w.visuals.sprites.instances = saved;
            }
        }
    }
    assert_eq!(a, 0);
    assert!(
        changed.iter().flatten().all(|&n| n > 10),
        "removing wake must alter both tracks: {changed:?}"
    );
    assert!(
        sinking_heights.len() >= 2
            && sinking_heights.windows(2).all(|r| r[0] >= r[1])
            && sinking_heights.first() > sinking_heights.last(),
        "{sinking_heights:?}"
    );
    assert!(!w.visuals.sprites.instances.iter().any(|s| s.entity == id));
    eprintln!("naval wake changed {changed:?} pixels, hull rows {sinking_heights:?}");
}
