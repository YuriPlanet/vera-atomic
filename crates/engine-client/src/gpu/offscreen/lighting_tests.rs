// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry,
    lighting::{LightGrid, Lighting, PointLight},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{
    Cell, Handle, RenderFramePacket, TerrainPacket,
    terrain_art::{TerrainArt, TileImage},
};
use std::{collections::BTreeSet, sync::Arc};

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn terrain_and_sprite_apply_independent_intensity_and_tint() {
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
            indices: Vec::new(),
            ramp: None,
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [160, 160, 160, 255].repeat(1800),
            depth: vec![15; 1800],
        }],
    };
    let index = TerrainIndex::with_art(&packet, &art).unwrap();
    let mut terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: [0.0, 15.0],
        zoom: 1.0,
        size: [80.0; 2],
    };
    let sprite = SpriteInstance {
        entity: Handle(1),
        frame: Arc::new(SpriteFrame::new(
            8,
            8,
            -4,
            -4,
            [160, 160, 160, 255].repeat(64),
            vec![20.0; 64],
        )),
        position: [0.5, 0.5, 0.0],
        opacity: 1.0,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary: true,
        pickable: true,
        pick_through: false,
    };
    let mut scene = SpriteScene {
        instances: vec![sprite],
    };
    let frame = RenderFramePacket::default();
    let render = |terrain: &StaticGeometry, scene: &SpriteScene| {
        let geo = geometry::build_with_sprites(
            &camera,
            &index,
            terrain,
            (&frame, &[], scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(render_offscreen(&camera, terrain, &geo)).unwrap()
    };
    let baseline = render(&terrain, &scene);
    let profile = Lighting {
        ambient: 0.5,
        rgb: [1.0, 0.5, 0.25],
        ..Lighting::default()
    };
    terrain.relight(&packet, profile, &LightGrid::default());
    scene.instances[0].lighting = [1.0, 0.5, 0.25, 0.5];
    let dark = render(&terrain, &scene);
    for (x, y) in [(50, 40), (40, 40)] {
        let i = (y * 80 + x) * 4;
        assert!(
            dark[i] < baseline[i] && dark[i] > dark[i + 1] && dark[i + 1] > dark[i + 2],
            "baseline {:?} dark {:?}",
            &baseline[i..i + 4],
            &dark[i..i + 4]
        );
        assert_eq!(dark[i + 3], baseline[i + 3]);
    }
    let lamp = PointLight {
        position: [0.5, 0.5],
        visibility: 256.0,
        intensity: 0.4,
        tint: [0.0; 3],
    };
    terrain.relight(&packet, profile, &LightGrid::new(&[lamp]));
    let bright = render(&terrain, &scene);
    let i = (40 * 80 + 50) * 4;
    assert!(bright[i] > dark[i]);
}
