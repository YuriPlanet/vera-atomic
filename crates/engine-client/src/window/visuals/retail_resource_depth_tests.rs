// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Actual pack resource artwork against moving unit depth and picking.
use crate::{
    Camera,
    app::{cncnet, retail},
    geometry::{CacheStats, StaticGeometry},
    gpu::TestRenderer,
    sprite::{self, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualPose},
};
use engine_assets::ArchiveSource;
use engine_render_proto::{Handle, TerrainPacket, terrain_art::TerrainArt};
use std::path::PathBuf;

fn opaque_overlap(unit: &SpriteInstance, ground: &SpriteInstance, camera: &Camera) -> usize {
    let up = camera.screen(crate::project(
        unit.position[0],
        unit.position[1],
        unit.position[2],
    ));
    let gp = crate::project(ground.position[0], ground.position[1], ground.position[2]);
    unit.frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(pixel, rgba)| {
            if rgba[3] == 0 {
                return false;
            }
            let x = up[0]
                + unit.frame.offset_x as f32
                + (*pixel % unit.frame.width as usize) as f32
                + 0.5;
            let y = up[1]
                + unit.frame.offset_y as f32
                + (*pixel / unit.frame.width as usize) as f32
                + 0.5;
            let world = camera.world([x, y]);
            let gx = (world[0] - gp[0] - ground.frame.offset_x as f32).floor() as i32;
            let gy = (world[1] - gp[1] - ground.frame.offset_y as f32).floor() as i32;
            gx >= 0
                && gy >= 0
                && gx < ground.frame.width as i32
                && gy < ground.frame.height as i32
                && ground.frame.rgba()
                    [(gy as usize * ground.frame.width as usize + gx as usize) * 4 + 3]
                    != 0
        })
        .count()
}

#[test]
#[ignore = "requires installed retail assets and a GPU adapter"]
fn retail_pack_resources_do_not_cover_moving_units_or_steal_picks() {
    let gpu = TestRenderer::new();
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let source = retail::open_visual_sources(&root).unwrap();
    let mix = source
        .read("multimd.mix", 1024 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
        .unwrap()
        .read("xmp03t4.map", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
    let (_, session, art) =
        cncnet::load_session_with_art_from_inputs(&root, options, &map, Some(&pack)).unwrap();
    let host = &session.host;
    let config = VisualConfig::compile(
        "visuals.ini",
        &crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut assets = VisualAssets::load(&config, art.source(), AssetLimits::default()).unwrap();
    let base_entity = *host.snapshot().entities.first().expect("a starting entity");
    let empty = TerrainPacket::default();
    let artwork = TerrainArt::default();
    let index = TerrainIndex::with_art(&empty, &artwork).unwrap();
    let cached = StaticGeometry::with_art(&empty, &artwork, &CacheStats::default()).unwrap();
    assert!(
        cached.texture().is_some(),
        "GPU and CPU must both use artwork depth"
    );
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [256.0; 2],
    };
    // At a VXL edge FXAA deliberately samples nearby visible ore. Compare
    // unfiltered body coverage to distinguish that blend from occlusion.
    let render =
        |sprites: &SpriteScene| gpu.sprites_with_fxaa(&camera, &index, &cached, sprites, false);
    let mut miner = base_entity;
    miner.template_id = host.symbols().template("CMIN").unwrap().0;
    miner.facing = 32768;
    let mask = assets
        .resolve_frame(&config, &miner, VisualPose::Idle { elapsed_frames: 0 })
        .unwrap()
        .shadow
        .unwrap();
    for name in ["HTNK", "AMCV"] {
        let mut entity = base_entity;
        entity.handle = Handle(1);
        entity.template_id = host.symbols().template(name).unwrap().0;
        let unit_frame = assets
            .resolve_frame(&config, &entity, VisualPose::Idle { elapsed_frames: 0 })
            .unwrap()
            .frame;
        let unit = SpriteInstance {
            entity: entity.handle,
            frame: unit_frame,
            position: [0.0; 3],
            opacity: 1.0,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog: false,
        };
        for resource_name in ["TileResource_OreField", "TileResource_GemField"] {
            let resource = host
                .symbols()
                .iter()
                .find(|symbol| {
                    symbol.kind == engine_schema::RuleKind::TileResource
                        && symbol.name == resource_name
                })
                .unwrap()
                .id;
            let resource_id = resource;
            for amount in 1..=12 {
                let resource_frame = assets
                    .resolve_resource(&config, resource, amount, 12)
                    .unwrap()
                    .unwrap()
                    .frame;
                let resource = SpriteInstance {
                    entity: Handle(u64::MAX),
                    frame: resource_frame,
                    position: [0.5, 0.5, 0.0],
                    opacity: 1.0,
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                };
                if name == "HTNK" && amount == 12 {
                    let flat = art
                        .terrain
                        .tiles
                        .iter()
                        .find(|tile| {
                            tile.ramp_id().unwrap_or(0) == 0
                                && tile.width == 60
                                && tile.height == 30
                        })
                        .unwrap();
                    check_ground(&gpu, &resource, flat.clone());
                    if resource_name == "TileResource_OreField" {
                        for ramp in 1..=4 {
                            let tile = art
                                .terrain
                                .tiles
                                .iter()
                                .find(|t| t.ramp_id() == Some(ramp))
                                .unwrap_or_else(|| panic!("missing retail ramp {ramp}"));
                            let mut ore = resource.clone();
                            ore.frame = assets
                                .resolve_resource_at(&config, resource_id, 12, 12, [0, 0], ramp)
                                .unwrap()
                                .unwrap()
                                .frame;
                            check_ground(&gpu, &ore, tile.clone());
                        }
                        let mut shadow = unit.clone();
                        shadow.frame = mask.clone();
                        shadow.primary = false;
                        shadow.pickable = false;
                        check_moving_shadow(&gpu, shadow, flat.clone());
                    }
                }
                // Find real overlap even for sparse first-stage frames.
                let mut unit = unit.clone();
                let mut best = 0;
                // Include positions on the far side of either cell boundary.
                for ux in [-0.1, 0.1, 0.5, 0.9] {
                    for uy in [-0.1, 0.1, 0.5, 0.9] {
                        unit.position = [ux, uy, 0.0];
                        let count = opaque_overlap(&unit, &resource, &camera);
                        if count > best {
                            best = count;
                            entity.x = (f64::from(ux) * 4_294_967_296.0) as i64;
                            entity.y = (f64::from(uy) * 4_294_967_296.0) as i64;
                        }
                    }
                }
                assert!(
                    best > 0,
                    "{name} {resource_name} amount={amount} has no overlap around the resource cell"
                );
                unit.position = [
                    (entity.x as f64 / 4_294_967_296.0) as f32,
                    (entity.y as f64 / 4_294_967_296.0) as f32,
                    0.0,
                ];
                let anchor = camera.screen(crate::project(
                    unit.position[0],
                    unit.position[1],
                    unit.position[2],
                ));
                let unit_only = render(&SpriteScene {
                    instances: vec![unit.clone()],
                });
                let sprites = SpriteScene {
                    instances: vec![resource, unit.clone()],
                };
                let combined = render(&sprites);
                let mut opaque = 0;
                let mut covered = 0;
                let mut overlap = 0;
                for (pixel, rgba) in unit.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
                    if rgba[3] != 255 {
                        continue;
                    }
                    let x = (anchor[0]
                        + unit.frame.offset_x as f32
                        + (pixel % unit.frame.width as usize) as f32)
                        .floor() as i32;
                    let y = (anchor[1]
                        + unit.frame.offset_y as f32
                        + (pixel / unit.frame.width as usize) as f32)
                        .floor() as i32;
                    if !(0..256).contains(&x) || !(0..256).contains(&y) {
                        continue;
                    }
                    let at = (y as usize * 256 + x as usize) * 4;
                    opaque += 1;
                    let ground = &sprites.instances[0];
                    let projected =
                        crate::project(ground.position[0], ground.position[1], ground.position[2]);
                    let point = camera.world([x as f32 + 0.5, y as f32 + 0.5]);
                    let gx =
                        (point[0] - projected[0] - ground.frame.offset_x as f32).floor() as i32;
                    let gy =
                        (point[1] - projected[1] - ground.frame.offset_y as f32).floor() as i32;
                    if gx >= 0
                        && gy >= 0
                        && gx < ground.frame.width as i32
                        && gy < ground.frame.height as i32
                    {
                        let index =
                            (gy as usize * ground.frame.width as usize + gx as usize) * 4 + 3;
                        overlap += usize::from(ground.frame.rgba()[index] != 0);
                    }
                    if combined[at..at + 3] != unit_only[at..at + 3] {
                        covered += 1;
                    }
                    assert_eq!(
                        sprite::pick(&camera, &index, &sprites, [x as f32 + 0.5, y as f32 + 0.5]),
                        Some(unit.entity)
                    );
                }
                assert!(opaque > 50);
                assert!(
                    overlap > 0,
                    "{name} over {resource_name} amount={amount} must contain overlapping opaque pixels"
                );
                assert_eq!(
                    covered, 0,
                    "{name} over {resource_name} amount={amount}: {covered}/{opaque} body pixels hidden"
                );
                println!(
                    "{name} {resource_name} amount={amount} opaque={opaque} overlap={overlap} covered={covered}"
                );
            }
        }
    }
}

fn check_ground(
    gpu: &TestRenderer,
    resource: &SpriteInstance,
    tile: engine_render_proto::terrain_art::TileImage,
) {
    let mut terrain = TerrainPacket::default();
    let mut art = TerrainArt {
        tiles: vec![tile],
        ..Default::default()
    };
    let radius = i32::from(art.tiles[0].ramp_id().unwrap_or(0) == 0);
    for x in -radius..=radius {
        for y in -radius..=radius {
            terrain.cells.push(engine_render_proto::Cell {
                x,
                y,
                height: 0,
                blocked: false,
            });
            art.cells.push(0);
        }
    }
    let sprites = SpriteScene {
        instances: vec![resource.clone()],
    };
    for (zoom, dy) in [(1., 0.), (0.9244, 0.35), (1.25, -0.25)] {
        let camera = Camera {
            center: [0., 15. + dy],
            zoom,
            size: [128.; 2],
        };
        let draw = |terrain: &TerrainPacket, art: &TerrainArt| {
            let index = TerrainIndex::with_art(terrain, art).unwrap();
            let cached = StaticGeometry::with_art(terrain, art, &CacheStats::default()).unwrap();
            let mut batch = sprites.clone();
            super::depth_support::Cache::default().support_surface(&mut batch.instances[0], &index);
            gpu.sprites(&camera, &index, &cached, &batch)
        };
        let expected = draw(&TerrainPacket::default(), &TerrainArt::default());
        let actual = draw(&terrain, &art);
        let pixels = expected
            .as_chunks::<4>()
            .0
            .iter()
            .zip(actual.as_chunks::<4>().0)
            .filter(|(p, _)| p[..3] != [0; 3])
            .collect::<Vec<_>>();
        assert!(pixels.len() > 50);
        let clipped = pixels.iter().filter(|(a, b)| a != b).count();
        assert_eq!(clipped, 0, "{zoom} clipped of {}", pixels.len());
    }
}

// Draw a strip of consecutive field positions in one pass. Only translate
// by whole cells along screen X, keeping fractional projection and TMP Z.
fn check_moving_shadow(
    gpu: &TestRenderer,
    shadow: SpriteInstance,
    mut tile: engine_render_proto::terrain_art::TileImage,
) {
    for pixel in tile.rgba.as_chunks_mut::<4>().0 {
        pixel[..3].fill(255);
    }
    let mut terrain = TerrainPacket::default();
    let mut art = TerrainArt {
        tiles: vec![tile],
        ..Default::default()
    };
    let mut sprites = SpriteScene::default();
    for i in 0..12 {
        let mut item = shadow.clone();
        let shift = 2 * i - 11;
        item.position = [
            119.172 + i as f32 * 0.01875 + shift as f32,
            67.5 - shift as f32,
            1.625,
        ];
        sprites.instances.push(item);
    }
    for x in 105..=133 {
        for y in 53..=81 {
            terrain.cells.push(engine_render_proto::Cell {
                x,
                y,
                height: 4,
                blocked: false,
            });
            art.cells.push(0);
        }
    }
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let cached = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: crate::project(119.25, 67.5, 1.625),
        zoom: 1.8000002,
        size: [2592., 160.],
    };
    let draw = |s: &SpriteScene| gpu.sprites(&camera, &index, &cached, s);
    let actual = draw(&sprites);
    for item in &mut sprites.instances {
        item.depth_offset = 128.;
    }
    let expected = draw(&sprites);
    let clipped = actual
        .iter()
        .zip(expected)
        .filter(|(a, b)| **a != *b)
        .count();
    assert_eq!(clipped, 0, "moving shadow must clear the receiver");
    let terrain = draw(&SpriteScene::default());
    let mut mass = [0u64; 12];
    let mut center = [0u64; 12];
    for (i, (a, b)) in actual
        .as_chunks::<4>()
        .0
        .iter()
        .zip(terrain.as_chunks::<4>().0)
        .enumerate()
    {
        let x = i % 2592;
        let w = u64::from(b[0].saturating_sub(a[0]));
        mass[x / 216] += w;
        center[x / 216] += w * (x % 216) as u64;
    }
    let centroid: [f64; 12] = std::array::from_fn(|i| center[i] as f64 / mass[i] as f64);
    assert!(mass.iter().all(|&m| m > 0));
    assert!(
        centroid
            .windows(2)
            .all(|p| ((p[1] - p[0]) - 0.01875 * 30. * 1.8).abs() < 0.2),
        "moving mask centroid {centroid:?}, coverage {mass:?}"
    );
}
