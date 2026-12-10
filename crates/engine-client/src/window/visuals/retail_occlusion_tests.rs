// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Retail VXL against independently authored depth-writing occluders.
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
    visuals::VisualPose,
};
use engine_assets::ArchiveSource;
use engine_render_proto::{Handle, RenderFramePacket};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

#[test]
#[ignore = "requires installed retail assets and a GPU adapter"]
fn retail_voxel_is_occluded_by_high_cliff_and_building() {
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
    let template = host.symbols().template("HTNK").unwrap().0;
    let original = frame
        .entities
        .iter()
        .find(|entity| entity.template_id == template)
        .unwrap();
    let unit = visuals
        .sprites
        .instances
        .iter()
        .find(|item| item.entity == original.handle && item.primary)
        .unwrap()
        .clone();
    let mut building_entity = *original;
    building_entity.template_id = host.symbols().template("GACNST").unwrap().0;
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let building_frame = assets
        .resolve_frame(
            config,
            &building_entity,
            VisualPose::Idle { elapsed_frames: 0 },
        )
        .unwrap()
        .frame;
    let mut building = unit.clone();
    building.entity = Handle(u64::MAX - 1);
    building.frame = building_frame;
    building.position = [1.0, 1.0, 0.0];
    building.depth_offset = 0.0;
    let empty = engine_render_proto::TerrainPacket::default();
    let empty_index = TerrainIndex::new(&empty);
    let empty_geometry = StaticGeometry::new(&empty, &CacheStats::default());
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [256.0; 2],
    };
    let render = |scene: SpriteScene| {
        let geometry = geometry::build_with_sprites(
            &camera,
            &empty_index,
            &empty_geometry,
            (&RenderFramePacket::default(), &[], &scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &empty_geometry,
            &geometry,
        ))
        .unwrap()
    };
    let mut low_unit = unit.clone();
    low_unit.position = [0.0; 3];
    low_unit.depth_offset = 0.0;
    let unit_only = render(SpriteScene {
        instances: vec![low_unit.clone()],
    });
    let building_only = render(SpriteScene {
        instances: vec![building.clone()],
    });
    let combined = render(SpriteScene {
        instances: vec![low_unit.clone(), building],
    });
    let covered = low_unit
        .frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(pixel, rgba)| {
            if rgba[3] != 255 {
                return false;
            }
            let x = 128 + low_unit.frame.offset_x + (*pixel % low_unit.frame.width as usize) as i32;
            let y = 128 + low_unit.frame.offset_y + (*pixel / low_unit.frame.width as usize) as i32;
            if !(0..256).contains(&x) || !(0..256).contains(&y) {
                return false;
            }
            let at = (y as usize * 256 + x as usize) * 4;
            let u = &unit_only[at..at + 3];
            let b = &building_only[at..at + 3];
            let both = &combined[at..at + 3];
            u.iter().zip(&rgba[..3]).all(|(a, b)| a.abs_diff(*b) <= 1) && u != b && b == both
        })
        .count();
    assert!(
        covered > 10,
        "real building must cover real VXL pixels: {covered}"
    );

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
    let terrain = terrain_session.host.terrain();
    let index = TerrainIndex::with_art(terrain, &terrain_art.terrain).unwrap();
    let heights: HashMap<_, _> = terrain
        .cells
        .iter()
        .map(|c| ((c.x, c.y), c.height))
        .collect();
    let mut found = None;
    'cells: for cell in &terrain.cells {
        if ![(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| {
            heights
                .get(&(cell.x + dx, cell.y + dy))
                .is_some_and(|h| *h >= cell.height + 4)
        }) {
            continue;
        }
        for (fx, fy) in [(0.2, 0.2), (0.5, 0.5), (0.8, 0.8)] {
            let mut item = unit.clone();
            item.position = [
                cell.x as f32 + fx,
                cell.y as f32 + fy,
                cell.height as f32 * (13.0 / 32.0),
            ];
            item.depth_offset = 0.0;
            let camera = Camera {
                center: crate::project(item.position[0], item.position[1], item.position[2]),
                zoom: 1.0,
                size: [256.0; 2],
            };
            for (pixel, rgba) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
                if rgba[3] != 255 {
                    continue;
                }
                let x = 128 + item.frame.offset_x + (pixel % item.frame.width as usize) as i32;
                let y = 128 + item.frame.offset_y + (pixel / item.frame.width as usize) as i32;
                if !(0..256).contains(&x) || !(0..256).contains(&y) {
                    continue;
                }
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let Some(occluder) = index.pick_cell(&camera, p) else {
                    continue;
                };
                if !heights
                    .get(&occluder)
                    .is_some_and(|h| *h >= cell.height + 4)
                {
                    continue;
                }
                let depth = (item.position[0] + item.position[1]) * 15.0 + item.frame.depth[pixel];
                if index.visible_depth(&camera, p).is_some_and(|d| d > depth) {
                    found = Some((
                        item.clone(),
                        camera,
                        x,
                        y,
                        *rgba,
                        cell.height,
                        heights[&occluder],
                        (cell.x, cell.y),
                    ));
                    break 'cells;
                }
            }
        }
    }
    let (item, camera, x, y, expected, low, high, support_cell) =
        found.expect("real Anytown cliff must cover a voxel pixel with >=4 level difference");
    // Add one real ramp TMP beside the low cell to exercise slope support while
    // retaining the original cliff and its visible high cell.
    let mut artwork = terrain_art.terrain.clone();
    let ramp_tile = artwork
        .tiles
        .iter()
        .position(|tile| tile.ramp.is_some_and(|r| r != 0))
        .unwrap() as u32;
    let p = [x as f32 + 0.5, y as f32 + 0.5];
    let mut chosen = None;
    for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
        let Some(i) = terrain.cells.iter().position(|c| {
            (c.x, c.y) == (support_cell.0 + dx, support_cell.1 + dy) && c.height == low
        }) else {
            continue;
        };
        let previous = artwork.cells[i];
        artwork.cells[i] = ramp_tile;
        let candidate = TerrainIndex::with_art(terrain, &artwork).unwrap();
        if candidate
            .pick_cell(&camera, p)
            .and_then(|c| heights.get(&c))
            .is_some_and(|h| *h >= low + 4)
        {
            chosen = Some(candidate);
            break;
        }
        artwork.cells[i] = previous;
    }
    let index =
        chosen.expect("a real ramp can be placed beside the existing high cliff without hiding it");
    let cached = StaticGeometry::with_art(terrain, &artwork, &CacheStats::default()).unwrap();
    let mut sprites = SpriteScene {
        instances: vec![item],
    };
    let mut entity = *original;
    entity.x = (f64::from(sprites.instances[0].position[0]) * 4_294_967_296.0) as i64;
    entity.y = (f64::from(sprites.instances[0].position[1]) * 4_294_967_296.0) as i64;
    entity.z = (f64::from(sprites.instances[0].position[2]) * 4_294_967_296.0) as i64;
    let displayed = RenderFramePacket {
        entities: vec![entity],
        ..Default::default()
    };
    let config = visuals.config().unwrap();
    super::depth_support::apply(
        &mut Default::default(),
        &mut sprites,
        &displayed,
        config,
        &index,
        None,
    );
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
        pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &geometry)).unwrap();
    let offset = (y as usize * 256 + x as usize) * 4;
    assert_ne!(
        &image[offset..offset + 3],
        &expected[..3],
        "real high cliff must cover VXL"
    );
    println!(
        "retail high cliff levels={low}->{high} covered pixel=({x},{y}); retail building covered pixels={covered}"
    );
}
