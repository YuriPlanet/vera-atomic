// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Camera, geometry, project};
use engine_render_proto::{Handle, Layer};
use std::collections::BTreeSet;

pub(super) fn check(
    host: &SessionHost,
    frame: &RenderFramePacket,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    config: VisualConfig,
    art: &RetailArt,
) {
    let id = |name| host.symbols().template(name).unwrap().0;
    let mut deck = *frame
        .entities
        .iter()
        .find(|e| e.template_id == id("GACNST"))
        .unwrap();
    deck.template_id = id("GAAIRC");
    let mut packet = RenderFramePacket {
        frame: frame.frame,
        ..Default::default()
    };
    packet.entities.push(deck);
    for (n, (dx, dy, name)) in [
        (1i64, 0i64, "ORCA"),
        (1, 1, "BEAG"),
        (2, 0, "ORCA"),
        (2, 1, "BEAG"),
    ]
    .into_iter()
    .enumerate()
    {
        packet.entities.push(engine_render_proto::Entity {
            handle: Handle(100_000 + n as u64),
            template_id: id(name),
            x: deck.x + (dx << 32),
            y: deck.y + (dy << 32),
            z: deck.z + (2_i64 << 32),
            layer: Layer::Air,
            ..deck
        });
    }
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    visuals
        .update_with_terrain(&packet, &[], &[], Some(index), None)
        .unwrap();
    let scene = &visuals.sprites;
    let coord = |q: i64| (q as f64 / 4294967296.) as f32;
    let camera = Camera {
        center: project(coord(deck.x), coord(deck.y), coord(deck.z)),
        zoom: 1.,
        size: [320., 256.],
    };
    let render = |s: &sprite::SpriteScene| {
        let g = geometry::build_with_sprites(
            &camera,
            index,
            terrain,
            (&packet, &[], s),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(crate::gpu::render_offscreen(&camera, terrain, &g)).unwrap()
    };
    let combined = render(scene);
    let mut alone = scene.clone();
    alone.instances.retain(|s| s.entity == deck.handle);
    let empty = render(&alone);
    for e in &packet.entities[1..] {
        let item = scene
            .instances
            .iter()
            .find(|s| s.entity == e.handle && s.primary)
            .unwrap();
        assert!(
            scene
                .instances
                .iter()
                .any(|s| s.entity == e.handle && s.frame.darken())
        );
        let [x, y, z] = item.position;
        let [u, v] = camera.screen(project(x, y, z));
        let mut visible = 0;
        for (i, px) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
            if px[3] != 255 {
                continue;
            }
            let sx =
                u.round() as i32 + item.frame.offset_x + (i % item.frame.width as usize) as i32;
            let sy =
                v.round() as i32 + item.frame.offset_y + (i / item.frame.width as usize) as i32;
            if !(0..320).contains(&sx) || !(0..256).contains(&sy) {
                continue;
            }
            let j = (sy * 320 + sx) as usize * 4;
            if combined[j..j + 3] != empty[j..j + 3]
                && combined[j..j + 3]
                    .iter()
                    .zip(px)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
                && sprite::pick(&camera, index, scene, [sx as f32 + 0.5, sy as f32 + 0.5])
                    == Some(e.handle)
            {
                visible += 1;
            }
        }
        assert!(
            visible > 0,
            "pad {:?} was not visible and pickable",
            e.handle
        );
        println!(
            "retail pad {:?} visible pickable pixels={visible}",
            e.handle
        );
    }
}
