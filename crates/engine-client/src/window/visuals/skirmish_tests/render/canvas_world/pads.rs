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
    let render = |s: &sprite::SpriteScene| draw(&packet, s, index, terrain, &camera, false);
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
    let mut samples: [Option<Vec<u8>>; 3] = Default::default();
    let mut coverage = [0; 3];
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
        // The authored projection scales with altitude. Revisit each height
        // on descent to distinguish intentional shrinkage from flicker.
        let n = altitude as usize;
        coverage[n] = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(empty.as_chunks::<4>().0.iter())
            .filter(|(now, before)| now != before)
            .count();
        assert!(coverage[n] > 0, "no visible pad shadow");
        if let Some(old) = &samples[n] {
            assert!(old == &pixels, "inconsistent shadow at height {n}/2");
        } else {
            samples[n] = Some(pixels);
        }
    }
    eprintln!("pad shadow pixel coverage by height = {coverage:?}");
    assert!(coverage.windows(2).all(|p| p[0] > p[1]));
    check_coverage(&packet, scene, index, terrain, &camera);
    // Reverse the aircraft types on the damaged alternate deck. Heading
    // 28/32 has the smallest vertical separation above the northern pad.
    let mut alternate = packet.clone();
    alternate.frame += 1;
    alternate.entities[0].template_id = id("AMRADR");
    alternate.entities[0].health = Some(engine_render_proto::Gauge {
        current: 300,
        maximum: 600,
    });
    for e in &mut alternate.entities[1..] {
        e.template_id = if e.template_id == id("ORCA") {
            id("BEAG")
        } else {
            id("ORCA")
        };
        e.facing = 28 * 2048;
    }
    visuals
        .update_with_terrain(&alternate, &[], &[], Some(index), None)
        .unwrap();
    check_coverage(&alternate, &visuals.sprites, index, terrain, &camera);
}

fn draw(
    packet: &RenderFramePacket,
    s: &sprite::SpriteScene,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    camera: &Camera,
    fxaa: bool,
) -> Vec<u8> {
    let mut g = geometry::build_with_sprites(
        camera,
        index,
        terrain,
        (packet, &[], s),
        &BTreeSet::new(),
        None,
        &[],
    );
    g.vxl_fxaa = fxaa;
    pollster::block_on(crate::gpu::render_offscreen(camera, terrain, &g)).unwrap()
}

fn check_coverage(
    packet: &RenderFramePacket,
    scene: &sprite::SpriteScene,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    camera: &Camera,
) {
    // Source-texel equality is a pre-resolve invariant. Independently verify
    // which visible aircraft fragments the optional resolve can change.
    let combined = draw(packet, scene, index, terrain, camera, false);
    let filtered = draw(packet, scene, index, terrain, camera, true);
    let mut owned = vec![false; combined.len() / 4];
    // Preserve aircraft-to-aircraft occlusion and terrain. A roof receiver
    // cannot exist without its host. Keep shadows on the tested scene only:
    // the reference must match the original hull pixels including wing tips.
    let mut planes = scene.clone();
    planes
        .instances
        .retain(|s| s.entity != packet.entities[0].handle && !s.frame.darken());
    let reference = draw(packet, &planes, index, terrain, camera, false);
    let mut coverage = Vec::new();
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
        assert_eq!(item.band, sprite::DisplayBand::Ground);
        let mut opaque = 0usize;
        let mut expected = 0;
        let mut visible = 0;
        for (i, px) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
            if px[3] != 255 {
                continue;
            }
            opaque += 1;
            let sx =
                u.round() as i32 + item.frame.offset_x + (i % item.frame.width as usize) as i32;
            let sy =
                v.round() as i32 + item.frame.offset_y + (i / item.frame.width as usize) as i32;
            if !(0..320).contains(&sx) || !(0..256).contains(&sy) {
                continue;
            }
            let j = (sy * 320 + sx) as usize * 4;
            let point = [sx as f32 + 0.5, sy as f32 + 0.5];
            if sprite::pick(camera, index, &planes, point) != Some(e.handle) {
                continue;
            }
            expected += 1;
            if combined[j..j + 3] == reference[j..j + 3]
                && reference[j..j + 3]
                    .iter()
                    .zip(px)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
                && sprite::pick(camera, index, scene, point) == Some(e.handle)
            {
                visible += 1;
                owned[j / 4] = true;
            }
        }
        coverage.push(visible);
        println!(
            "retail pad {:?} visible pickable pixels={visible}/{expected}",
            e.handle
        );
        assert!(
            expected * 2 > opaque && visible == expected,
            "pad {:?}: deck changed aircraft pixels or intercepted picks",
            e.handle
        );
    }
    let mut changed = 0;
    for (i, (a, b)) in combined
        .as_chunks::<4>()
        .0
        .iter()
        .zip(filtered.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            assert!(
                owned[i],
                "FXAA altered a non-aircraft pixel at ({},{})",
                i % 320,
                i / 320
            );
            changed += 1;
        }
    }
    assert!(changed > 0, "the aircraft exercised no VXL edge filtering");
    eprintln!("pad VXL resolve changed {changed} visible aircraft pixels");
    // Pads 0 and 2 carry the same model and heading on both decks.
    assert!(
        coverage[0] * 10 >= coverage[2] * 9,
        "north pad clipped: {coverage:?}"
    );
}
