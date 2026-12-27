// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{self, FogRender},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{
    Cell, Handle, RenderFramePacket, TerrainPacket,
    fog::{FogMode, FogView},
    terrain_art::{TerrainArt, TileImage},
};
use std::{collections::BTreeSet, sync::Arc};

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_fog_world_terrain_sprite_and_hud_pixels() {
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 2,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [160, 160, 160, 255].repeat(1800),
            depth: vec![15; 1800],
        }],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let center = crate::project_cell(0, 0, 2);
    let camera = Camera {
        center,
        zoom: 1.0,
        size: [80.0; 2],
    };
    let z = (engine_math::terrain_level_z(2).to_bits() as f64 / 4294967296.0) as f32;
    let sprites = SpriteScene {
        instances: vec![SpriteInstance {
            entity: Handle(1),
            frame: Arc::new(SpriteFrame::new(
                8,
                8,
                -4,
                -4,
                [200, 200, 200, 255].repeat(64),
                vec![20.0; 64],
            )),
            position: [0.5, 0.5, z],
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
        }],
    };
    let frame = RenderFramePacket::default();
    let mut own = sprites.clone();
    own.instances[0].ignore_fog = true;
    let render = |state: Option<u8>, color: [u8; 3]| {
        let sprites = if state == Some(0) { &own } else { &sprites };
        let mut geo = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        if let Some(state) = state {
            geo.set_fog(Some(FogRender::new(
                FogView {
                    observer: 0,
                    allied_houses: 1,
                    mode: FogMode::ShroudAndFog,
                    min: [0, 0],
                    width: 1,
                    height: 1,
                    cells: vec![state].into(),
                },
                color,
                0.5,
            )));
        }
        geo.set_world_clip([0.0, 0.0, 80.0, 80.0]);
        let v = |x, y| geometry::Vertex {
            position: [center[0] + x, center[1] + y],
            color: [1.0, 0.0, 0.0, 1.0],
            depth: 0.0,
        };
        geo.append_overlay(&[
            v(-38.0, -38.0),
            v(-30.0, -38.0),
            v(-30.0, -30.0),
            v(-38.0, -38.0),
            v(-30.0, -30.0),
            v(-38.0, -30.0),
        ]);
        pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
    };
    let base = render(None, [0; 3]);
    let shroud = render(Some(0), [0; 3]);
    let fog = render(Some(1), [0; 3]);
    let visible = render(Some(2), [0; 3]);
    let color = render(Some(0), [40, 100, 180]);
    let colored_fog = render(Some(1), [40, 100, 180]);
    let pixel = |data: &[u8], x: usize, y: usize| data[(y * 80 + x) * 4];
    assert_eq!(pixel(&shroud, 50, 40), 0);
    assert!(pixel(&fog, 50, 40) < pixel(&visible, 50, 40));
    assert_eq!(pixel(&visible, 50, 40), pixel(&base, 50, 40));
    assert!(
        pixel(&shroud, 40, 40) > 0,
        "authorized sprite remains visible"
    );
    assert!(pixel(&fog, 40, 40) < pixel(&base, 40, 40));
    let offset = (40 * 80 + 50) * 4;
    assert_eq!(&color[offset..offset + 3], &[40, 100, 180]);
    assert_eq!(&colored_fog[offset..offset + 3], &fog[offset..offset + 3]);
    let hud = (5 * 80 + 5) * 4;
    assert_eq!(&shroud[hud..hud + 4], &base[hud..hud + 4]);
    assert_eq!(&shroud[hud..hud + 3], &[255, 0, 0]);
    let mut memory = sprites.clone();
    memory.instances[0].entity = Handle(u64::MAX);
    memory.instances[0].primary = false;
    memory.instances[0].pickable = false;
    memory.instances[0].pick_through = true;
    let ghost = |state| {
        let mut geo = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &memory),
            &BTreeSet::new(),
            None,
            &[],
        );
        geo.set_fog(Some(FogRender::new(
            FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 1,
                height: 1,
                cells: vec![state].into(),
            },
            [0; 3],
            0.5,
        )));
        pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
    };
    let ghost_fog = ghost(1);
    let ghost_shroud = ghost(0);
    assert!(pixel(&ghost_fog, 40, 40) > 0 && pixel(&ghost_fog, 40, 40) < pixel(&base, 40, 40));
    assert_eq!(pixel(&ghost_shroud, 40, 40), 0);

    // Both shadow passes must leave a colored unexplored shroud untouched.
    let shadow_render = |state: Option<u8>, shadow: Option<SpriteFrame>| {
        let shadow_scene = SpriteScene {
            instances: shadow
                .into_iter()
                .map(|shadow| SpriteInstance {
                    entity: Handle(1),
                    frame: Arc::new(shadow),
                    position: [0.5, 0.5, z],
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
                })
                .collect(),
        };
        let mut geo = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &shadow_scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        if let Some(state) = state {
            geo.set_fog(Some(FogRender::new(
                FogView {
                    observer: 0,
                    allied_houses: 1,
                    mode: FogMode::ShroudAndFog,
                    min: [0, 0],
                    width: 1,
                    height: 1,
                    cells: vec![state].into(),
                },
                [32, 64, 96],
                0.5,
            )));
        }
        pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
    };
    let stamp = || SpriteFrame::new(8, 8, 6, -4, [255; 4].repeat(64), vec![20.0; 64]);
    let check_shadow = |shadow: SpriteFrame| {
        for state in [None, Some(0), Some(1), Some(2)] {
            let plain = shadow_render(state, None);
            let marked = shadow_render(state, Some(shadow.clone()));
            let offset = (40 * 80 + 50) * 4;
            if state == Some(0) {
                assert_eq!(
                    &marked[offset..offset + 4],
                    &plain[offset..offset + 4],
                    "unexplored shadow leaked through colored shroud"
                );
            } else {
                assert!(
                    marked[offset] < plain[offset],
                    "visible and fog shadow should retain darkening"
                );
            }
        }
    };
    check_shadow(stamp().with_darken());
    #[cfg(feature = "app")]
    check_shadow(stamp().with_terrain_darken());

    // Extended high terrain artwork is owned by the source tile, even where
    // its pixels land over a different, visible cell.
    let cliff = TerrainPacket {
        cells: vec![
            Cell {
                x: 0,
                y: 0,
                height: 1,
                blocked: false,
            },
            Cell {
                x: 1,
                y: 0,
                height: 1,
                blocked: false,
            },
        ],
    };
    let cliff_art = TerrainArt {
        palette: None,
        cells: vec![0, 1],
        tiles: vec![
            TileImage {
                indices: None,
                ramp: None,
                width: 90,
                height: 45,
                offset_x: 0,
                offset_y: 0,
                rgba: [240, 20, 20, 255].repeat(90 * 45),
                depth: vec![15; 90 * 45],
            },
            TileImage {
                indices: None,
                ramp: None,
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
                rgba: vec![0; 60 * 30 * 4],
                depth: vec![15; 60 * 30],
            },
        ],
    };
    let cliff_geo = StaticGeometry::with_art(&cliff, &cliff_art, &CacheStats::default()).unwrap();
    let cliff_index = TerrainIndex::with_art(&cliff, &cliff_art).unwrap();
    let cliff_camera = Camera {
        center: crate::project_cell(1, 0, 1),
        zoom: 1.0,
        size: [80.0; 2],
    };
    let blank = SpriteScene::default();
    let cliff_render = |source| {
        let mut geo = geometry::build_with_sprites(
            &cliff_camera,
            &cliff_index,
            &cliff_geo,
            (&frame, &[], &blank),
            &BTreeSet::new(),
            None,
            &[],
        );
        geo.set_fog(Some(FogRender::new(
            FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 2,
                height: 1,
                cells: vec![source, 2].into(),
            },
            [32, 64, 96],
            0.5,
        )));
        pollster::block_on(render_offscreen(&cliff_camera, &cliff_geo, &geo)).unwrap()
    };
    let known_cliff = cliff_render(2);
    let hidden_cliff = cliff_render(0);
    let i = (40 * 80 + 40) * 4;
    assert!(
        known_cliff[i] > 200 && known_cliff[i + 1] < 40,
        "visible extended tile remains red"
    );
    assert_eq!(
        &hidden_cliff[i..i + 3],
        &[32, 64, 96],
        "unexplored source cannot reveal artwork in visible neighbor"
    );
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
#[cfg(feature = "app")]
fn gpu_fog_edge_images_and_unexplored_pixels() {
    use crate::visuals::FogMask;
    let packet = TerrainPacket {
        cells: vec![
            Cell {
                x: 1,
                y: 1,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 2,
                y: 1,
                height: 0,
                blocked: false,
            },
        ],
    };
    let terrain = StaticGeometry::new(&packet, &CacheStats::default());
    let index = TerrainIndex::new(&packet);
    let camera = Camera {
        center: crate::project(1.5, 1.5, 0.0),
        zoom: 1.0,
        size: [100.0; 2],
    };
    let scene = SpriteScene::default();
    let frame = RenderFramePacket::default();
    let mut frames = vec![Arc::<[u8]>::from(vec![127; 4]); 36];
    frames[2] = Arc::from(vec![0; 4]);
    let mask = Arc::new(FogMask {
        width: 2,
        height: 2,
        frames,
    });
    let short = Arc::new(FogMask {
        width: 2,
        height: 2,
        frames: vec![Arc::from(vec![127; 4])],
    });
    let clear = Arc::new(FogMask {
        width: 2,
        height: 2,
        frames: vec![Arc::from(vec![254; 4]); 3],
    });
    let render = |neighbor: u8, mask_kind: u8| {
        let mut cells = vec![2; 9];
        cells[5] = neighbor;
        let view = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 3,
            cells: cells.into(),
        };
        let mut fog = FogRender::new(view, [0; 3], 0.5);
        if mask_kind != 0 {
            let image = match mask_kind {
                1 => &mask,
                2 => &short,
                _ => &clear,
            };
            if neighbor == 0 {
                fog.shroud_mask = Some(Arc::clone(image));
            } else {
                fog.fog_mask = Some(Arc::clone(image));
            }
        }
        let mut geo = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        geo.set_fog(Some(fog));
        pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
    };
    let pixel = |img: &[u8], x: f32| {
        let p = camera.screen(crate::project(x, 1.5, 0.0));
        let i = ((p[1] as usize) * 100 + p[0] as usize) * 4;
        img[i]
    };
    let hard = render(0, 0);
    let art = render(0, 1);
    assert!(
        pixel(&art, 1.7) < pixel(&hard, 1.7),
        "ShroudImage must affect visible edge pixels"
    );
    assert_eq!(pixel(&hard, 2.05), 0, "unexplored side must remain black");
    assert!(
        pixel(&hard, 1.95) > 0 && pixel(&hard, 1.95) < pixel(&hard, 1.5),
        "explored side must transition"
    );
    let fog_default = render(1, 0);
    let fog_art = render(1, 1);
    assert!(
        pixel(&fog_art, 1.7) < pixel(&fog_default, 1.7),
        "FogImage must affect visible edge pixels"
    );
    for (neighbor, baseline) in [(0, &hard), (1, &fog_default)] {
        assert_eq!(
            pixel(&render(neighbor, 2), 1.95),
            pixel(baseline, 1.95),
            "missing direction must use procedural edge"
        );
        let transparent = render(neighbor, 3);
        for x in [1.85, 1.95] {
            assert_eq!(
                pixel(&transparent, x),
                pixel(baseline, x),
                "transparent FE samples must fall back to the procedural edge"
            );
        }
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_fog_placeholder_entity_uses_world_pipeline() {
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 1,
            y: 1,
            height: 0,
            blocked: false,
        }],
    };
    let terrain = StaticGeometry::new(&packet, &CacheStats::default());
    let index = TerrainIndex::new(&packet);
    let camera = Camera {
        center: crate::project(1.5, 1.5, 0.0),
        zoom: 1.0,
        size: [100.0; 2],
    };
    let sprites = SpriteScene::default();
    let render = |state| {
        let view = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 3,
            cells: vec![state; 9].into(),
        };
        let frame = RenderFramePacket {
            fog: Some(view.clone()),
            entities: vec![engine_render_proto::Entity {
                handle: Handle(1),
                x: 6442450944,
                y: 6442450944,
                z: 0,
                layer: engine_render_proto::Layer::Ground,
                surface_id: 0,
                facing: 0,
                identity: engine_render_proto::Identity::trusted(0),
                template_id: 0,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let mut geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        geometry.set_fog(Some(FogRender::new(view, [0; 3], 0.5)));
        pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap()
    };
    let clear = render(2);
    let dark = render(1);
    let own_in_shroud = render(0);
    let i = (46 * 100 + 50) * 4;
    assert!(
        dark[i] < clear[i] && dark[i] > 0,
        "fallback entity should darken in fog"
    );
    assert!(
        own_in_shroud[i] > 0,
        "authorized fallback entity remains visible under shroud"
    );
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
#[cfg(feature = "app")]
fn gpu_fog_diamond_has_no_bright_seam_or_missing_diagonal() {
    use crate::visuals::FogMask;
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 1,
            y: 1,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [200, 200, 200, 255].repeat(1800),
            depth: vec![15; 1800],
        }],
    };
    let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let mut diamond = vec![254; 1800];
    for y in 1..30 {
        let half = 2 * y.min(30 - y);
        let center = y * 60 + 30;
        diamond[center - half..center + half].fill(0);
    }
    let mut frames = vec![Arc::<[u8]>::from(vec![127; 1800]); 47];
    frames[2] = Arc::from(diamond);
    frames[25] = Arc::from(vec![0; 1800]);
    let mask = Arc::new(FogMask {
        width: 60,
        height: 30,
        frames,
    });
    for (zoom, diagonal) in [(1., false), (1.25, false), (1., true)] {
        let camera = Camera {
            center: crate::project(1.5, 1.5, 0.0),
            zoom,
            size: [100.; 2],
        };
        let mut cells = vec![2; 9];
        cells[5] = 0;
        if diagonal {
            cells[0] = 0;
        }
        let view = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 3,
            cells: cells.into(),
        };
        let mut fog = FogRender::new(view, [0; 3], 0.5);
        fog.shroud_mask = Some(mask.clone());
        let scene = SpriteScene::default();
        let mut geo = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&RenderFramePacket::default(), &[], &scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        geo.set_fog(Some(fog));
        let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap();
        let mut leaks = 0;
        for y in 0..100 {
            for x in 0..100 {
                if ((x as f32 - 49.5).abs() + 2. * (y as f32 - 49.5).abs()) < 30. * zoom
                    && pixels[4 * (y * 100 + x)] > 0
                {
                    leaks += 1;
                }
            }
        }
        assert_eq!(leaks, 0, "zoom={zoom} diagonal={diagonal}");

        let mut cells = vec![2; 9];
        cells[4] = 1;
        let mut fog = FogRender::new(
            FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 3,
                height: 3,
                cells: cells.into(),
            },
            [0; 3],
            0.5,
        );
        fog.fog_mask = Some(mask.clone());
        geo.set_fog(Some(fog));
        let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap();
        let center = pixels[4 * (50 * 100 + 50)];
        assert!(center > 0 && center < 200);
        for y in 0..100 {
            for x in 0..100 {
                if ((x as f32 - 49.5).abs() + 2. * (y as f32 - 49.5).abs()) < 30. * zoom - 1. {
                    assert_eq!(
                        pixels[4 * (y * 100 + x)],
                        center,
                        "light seam at ({x},{y}) zoom={zoom}"
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_fog_live_layer_matches_ground_edge_and_light_cannot_lift_fog() {
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [112, 112, 112, 255].repeat(1800),
            depth: vec![15; 1800],
        }],
    };
    let ground = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let camera = Camera {
        center: crate::project_cell(0, 0, 0),
        zoom: 1.,
        size: [80.; 2],
    };
    let sprite = SpriteInstance {
        entity: Handle(5),
        frame: Arc::new(SpriteFrame::new(
            80,
            8,
            -40,
            -4,
            [112, 112, 112, 255].repeat(640),
            vec![35.; 640],
        )),
        position: [0.5, 0.5, 0.],
        opacity: 1.,
        tint: [1.; 3],
        lighting: [1.; 4],
        primary: false,
        pickable: false,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.,
        color_mask: [0; 3],
        ignore_fog: false,
    };
    let render = |layer: bool, glow: Option<[u8; 3]>| {
        let sprites = SpriteScene {
            instances: layer.then(|| sprite.clone()).into_iter().collect(),
        };
        let mut scene = geometry::build_with_sprites(
            &camera,
            &index,
            &ground,
            (&RenderFramePacket::default(), &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        let mut cells = vec![2; 9];
        cells[5] = 1;
        scene.set_fog(Some(FogRender::new(
            FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [-1, -1],
                width: 3,
                height: 3,
                cells: cells.into(),
            },
            [0; 3],
            0.75,
        )));
        if let Some(color) = glow {
            scene.stamp(geometry::LightStamp {
                color,
                origin: [0, 12],
                size: [40, 8],
                indices: vec![218; 320].into(),
            });
        }
        pollster::block_on(render_offscreen(&camera, &ground, &scene)).unwrap()
    };
    let flat = render(false, None);
    let layer = render(true, None);
    let lit = render(true, Some([255; 3]));
    let red = render(true, Some([255, 0, 0]));
    let pixel = |image: &[u8], x: usize| image[(40 * 80 + x) * 4];
    for x in 40..69 {
        assert!(pixel(&flat, x).abs_diff(pixel(&layer, x)) <= 1, "x={x}");
    }
    assert!(pixel(&layer, 68) < pixel(&layer, 40));
    assert!(pixel(&lit, 40) > pixel(&layer, 40));
    assert_eq!(pixel(&lit, 39), pixel(&layer, 39));
    // One row lower: the diamond to the east, not its visible NE neighbour.
    let dim = (41 * 80 + 72) * 4;
    assert_eq!(lit[dim], layer[dim]);
    let center = (40 * 80 + 40) * 4;
    assert_eq!(red[center], lit[center]);
    assert_eq!(red[center + 1..center + 4], layer[center + 1..center + 4]);
    assert_eq!(red[dim..dim + 4], layer[dim..dim + 4]);
}
