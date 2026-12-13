// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! World depth against existing retail TMP and voxel artwork.
use super::*;
use crate::{
    Camera,
    app::{
        scenario::{SceneFile, load_scenario_map_with_art},
        session::{RuleLayerFile, ScenarioSession},
    },
    geometry::{self, CacheStats, StaticGeometry},
    sprite::SpriteScene,
    terrain::TerrainIndex,
};
use engine_assets::ArchiveSource;
use engine_render_proto::{Cell, RenderFramePacket, TerrainPacket, terrain_art::TerrainArt};
use std::{collections::BTreeSet, path::PathBuf};

#[test]
#[ignore = "requires installed retail assets and a GPU adapter"]
fn retail_slope_voxels_keep_every_opaque_body_pixel() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox");
    let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let (loaded, art) =
        load_scenario_map_with_art(&dir.join("yrsandbox.map"), &root, &scene).unwrap();
    let session = ScenarioSession::from_map_with_scene(loaded.map, Some(&rules), &scene).unwrap();
    let host = &session.host;
    let sandbox_index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(dir.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    let frame = host.snapshot();
    visuals
        .update_with_terrain(&frame, &[], &[], Some(&sandbox_index), Some(host))
        .unwrap();

    // The small sandbox is flat, so obtain slopes from the retail Anytown map.
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let mix = source
        .read("multimd.mix", 1024 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
        .unwrap()
        .read("xmp03t4.map", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let options =
        crate::app::cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
    let (_, terrain_session, terrain_art) =
        crate::app::cncnet::load_session_with_art_from_inputs(&root, options, &map, Some(&pack))
            .unwrap();
    let terrain_host = &terrain_session.host;
    let ramp = 2;
    let ramp_tile = terrain_host
        .terrain()
        .cells
        .iter()
        .zip(&terrain_art.terrain.cells)
        .find_map(|(_, tile)| {
            let tile = &terrain_art.terrain.tiles[*tile as usize];
            (tile.ramp == Some(ramp)).then_some(tile.clone())
        })
        .expect("Anytown must contain the real retail cardinal ramp");
    let flat_tile = terrain_art
        .terrain
        .tiles
        .iter()
        .find(|tile| tile.ramp.unwrap_or(0) == 0 && tile.width == 60 && tile.height == 30)
        .expect("Anytown must contain a real flat TMP")
        .clone();
    // Tile rows run across the slope to avoid unrelated side cliffs. The
    // southern flat is exactly one level above the northern flat.
    let mut terrain = TerrainPacket::default();
    let mut artwork = TerrainArt {
        palette: terrain_art.terrain.palette.clone(),
        tiles: vec![flat_tile, ramp_tile],
        cells: Vec::new(),
    };
    for y in -1..=3 {
        for x in -2..=2 {
            terrain.cells.push(Cell {
                x,
                y,
                height: i16::from(y >= 2),
                blocked: false,
            });
            artwork.cells.push(u32::from(y == 1));
        }
    }
    let index = TerrainIndex::with_art(&terrain, &artwork).unwrap();
    let cached = StaticGeometry::with_art(&terrain, &artwork, &CacheStats::default()).unwrap();
    let unit = 1_i64 << 32;
    for name in ["HTNK", "AMCV"] {
        let template = host.symbols().template(name).unwrap().0;
        let original = frame
            .entities
            .iter()
            .find(|entity| entity.template_id == template)
            .unwrap();
        let body = visuals
            .sprites
            .instances
            .iter()
            .find(|item| item.entity == original.handle && item.primary)
            .unwrap()
            .clone();
        let def = visuals
            .config()
            .unwrap()
            .definition(template)
            .unwrap()
            .clone();
        for fraction in [0.05_f32, 0.5, 0.95, 1.05] {
            let in_flat = fraction > 1.0;
            let local =
                (f64::from(if in_flat { fraction - 1.0 } else { fraction }) * unit as f64) as i64;
            let (local_x, local_y) = if ramp == 1 || ramp == 3 {
                (local, unit / 2)
            } else {
                (unit / 2, local)
            };
            let height = if in_flat {
                engine_math::TERRAIN_LEVEL_Q32
            } else {
                engine_map::sample_ramp(0, ramp, local_x, local_y, engine_math::TERRAIN_LEVEL_Q32)
                    .unwrap()
                    .height
            };
            let mut entity = *original;
            entity.x = local_x;
            entity.y = unit * if in_flat { 2 } else { 1 } + local_y;
            entity.z = height;
            let mut instance = body.clone();
            let (config, assets) = visuals.assets.as_mut().unwrap();
            let overrides = crate::visuals::VoxelOverrides {
                ground_gradient: (!in_flat)
                    .then(|| crate::visuals::voxel::pose::ground_gradient(ramp, entity.x, entity.y))
                    .flatten(),
                ..Default::default()
            };
            let resolved = assets
                .resolve_frame_with_voxel(
                    config,
                    &entity,
                    crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
                    Some(if in_flat { 0 } else { ramp }),
                    false,
                    overrides,
                )
                .unwrap();
            instance.frame = resolved.frame;
            instance.position = [
                (entity.x as f64 / unit as f64) as f32,
                (entity.y as f64 / unit as f64) as f32,
                (height as f64 / unit as f64) as f32,
            ];
            instance.depth_offset = depth_bias::for_entity(&entity, &def, None, Some(&index));
            let camera = Camera {
                center: crate::project(
                    instance.position[0],
                    instance.position[1],
                    instance.position[2],
                ),
                zoom: 1.0,
                size: [256.0; 2],
            };
            if name == "HTNK" {
                let mut mask = instance.clone();
                mask.frame = resolved.shadow.unwrap();
                mask.primary = false;
                mask.pickable = false;
                check_shadow_frames(mask, camera, &index, &cached);
            }
            let mut sprites = SpriteScene {
                instances: vec![instance.clone()],
            };
            let posed_frame = RenderFramePacket {
                entities: vec![entity],
                ..Default::default()
            };
            let (config, _) = visuals.assets.as_ref().unwrap();
            depth_support::apply(
                &mut visuals.depth_support,
                &mut sprites,
                &posed_frame,
                config,
                &index,
                None,
            );
            let instance = &sprites.instances[0];
            for shift in [0.0_f32, 0.25] {
                let mut camera = camera;
                camera.center[0] += shift;
                camera.center[1] += shift;
                let geometry = geometry::build_with_sprites(
                    &camera,
                    &index,
                    &cached,
                    (&RenderFramePacket::default(), &[], &sprites),
                    &BTreeSet::new(),
                    None,
                    &[],
                );
                let image =
                    pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &geometry))
                        .unwrap();
                let mut checked = 0;
                for (pixel, rgba) in instance.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
                    if rgba[3] != 255 {
                        continue;
                    }
                    let x = 128
                        + instance.frame.offset_x
                        + (pixel % instance.frame.width as usize) as i32;
                    let y = 128
                        + instance.frame.offset_y
                        + (pixel / instance.frame.width as usize) as i32;
                    assert!((0..256).contains(&x) && (0..256).contains(&y));
                    let offset = (y as usize * 256 + x as usize) * 4;
                    assert!(
                        image[offset..offset + 3]
                            .iter()
                            .zip(&rgba[..3])
                            .all(|(a, b)| a.abs_diff(*b) <= 1),
                        "{name} ramp={ramp} cell=({}, {}) height={} fraction={fraction} shift={shift} pixel=({x},{y}) actual={:?} expected={:?} depth_offset={} sprite_depth={} terrain_depth={:?} terrain_cell={:?} support={:?} base={}",
                        0,
                        1,
                        0,
                        &image[offset..offset + 3],
                        &rgba[..3],
                        instance.depth_offset,
                        (instance.position[0] + instance.position[1]) * 15.0
                            + instance.frame.depth[pixel]
                            + instance.depth_offset,
                        index.visible_depth(&camera, [x as f32 + 0.5, y as f32 + 0.5]),
                        index.pick_cell(&camera, [x as f32 + 0.5, y as f32 + 0.5]),
                        index.depth_on_cell(0, 1, camera.center),
                        (instance.position[0] + instance.position[1]) * 15.0
                    );
                    checked += 1;
                }
                assert!(checked > 50, "{name} has too few opaque pixels");
            }
        }
    }
}

// Isolate shadow coverage from terrain colour. The reference changes only
// test-mask depth, leaving texture, camera, TMP and blend identical.
fn check_shadow_frames(
    mut mask: crate::sprite::SpriteInstance,
    mut camera: Camera,
    index: &TerrainIndex,
    cached: &StaticGeometry,
) {
    let mut support = depth_support::Cache::default();
    for (shift, zoom) in [(0., 1.), (0., 1.), (0.25, 1.), (0.5, 0.9244), (0.75, 1.25)] {
        camera.center[0] += shift;
        camera.zoom = zoom;
        mask.position[0] += shift / 30.;
        support.support_surface(&mut mask, index);
        let draw = |instances| {
            let sprites = SpriteScene { instances };
            let frame = RenderFramePacket::default();
            let selection = BTreeSet::new();
            let geometry = geometry::build_with_sprites(
                &camera,
                index,
                cached,
                (&frame, &[], &sprites),
                &selection,
                None,
                &[],
            );
            pollster::block_on(crate::gpu::render_offscreen(&camera, cached, &geometry)).unwrap()
        };
        let mut reference = mask.clone();
        reference.depth_offset = 128.;
        let expected = draw(vec![reference]);
        let actual = draw(vec![mask.clone()]);
        let terrain = draw(vec![]);
        let changed = |a: &[u8], b: &[u8]| {
            a.as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(p, q)| p != q)
                .count()
        };
        assert!(changed(&expected, &terrain) > 10);
        assert_eq!(
            changed(&actual, &expected),
            0,
            "receiver {:?} zoom {zoom} shift {shift} support {}",
            mask.position,
            mask.depth_offset
        );
    }
}
