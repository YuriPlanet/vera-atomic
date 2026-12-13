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
            z: deck.z,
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
    let parked: Vec<_> = scene
        .instances
        .iter()
        .filter(|s| s.frame.darken() && s.entity != deck.handle)
        .cloned()
        .collect();
    assert_eq!(parked.len(), 4, "each airframe casts a single mask");
    // Climbing and descending above the same pad must leave its receiver fixed.
    let mut airborne = packet.clone();
    let mut first = None;
    for altitude in [0, 1, 2, 1, 0] {
        for aircraft in &mut airborne.entities[1..] {
            aircraft.z = deck.z + (altitude << 31);
        }
        let mut moving = scene.clone();
        moving.instances.retain(|s| s.entity == deck.handle);
        let (cfg, assets) = visuals.assets.as_mut().unwrap();
        for e in &airborne.entities[1..] {
            let frame = assets
                .resolve_frame(
                    cfg,
                    e,
                    crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
                )
                .unwrap();
            let pos = [coord(e.x), coord(e.y), coord(e.z)];
            let i = crate::window::visuals::shadow::append(
                &mut moving,
                e,
                pos,
                &frame,
                Some(index),
                None,
            )
            .unwrap();
            assert_eq!(moving.instances[i].position[2], coord(deck.z));
        }
        let pixels = render(&moving);
        assert!(pixels != empty, "no visible pad shadow");
        assert!(
            first.get_or_insert_with(|| pixels.clone()) == &pixels,
            "shadow flicker during climb"
        );
    }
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
