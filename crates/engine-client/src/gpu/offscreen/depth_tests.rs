// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pixel and picker agreement for mixed static and moving sprite families.
use crate::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
use std::{collections::BTreeSet, sync::Arc};

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_mobile_parts_and_static_occluder_match_gpu_picking() {
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let item = |id, color: [u8; 4], depth, primary, writes, sort| SpriteInstance {
        entity: Handle(id),
        frame: Arc::new(
            SpriteFrame::new(1, 1, 0, 0, color.to_vec(), vec![depth])
                .with_sort_adjust(sort)
                .with_world_depth(false, writes),
        ),
        position: [0.0; 3],
        opacity: 1.0,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary,
        pickable: true,
        pick_through: false,
        band: Default::default(),
        depth_offset: 0.0,
        color_mask: [0; 3],
        ignore_fog: false,
    };
    let mut scene = SpriteScene {
        instances: vec![
            item(1, [255, 0, 0, 255], 0.0, true, false, 0),
            item(2, [0, 255, 0, 255], 10.0, true, false, 0),
            item(1, [0, 0, 255, 255], 0.0, false, false, -100),
        ],
    };
    let check = |scene: &SpriteScene, expected: [u8; 4], picked| {
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &cached,
            (&RenderFramePacket::default(), &[], scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        let rgba =
            pollster::block_on(super::render_offscreen(&camera, &cached, &geometry)).unwrap();
        assert_eq!(&rgba[(10 * 20 + 10) * 4..(10 * 20 + 11) * 4], &expected);
        assert_eq!(
            crate::sprite::pick(&camera, &index, scene, [10.5, 10.5]),
            Some(Handle(picked))
        );
    };
    check(&scene, [0, 0, 255, 255], 1);
    scene
        .instances
        .push(item(3, [255, 255, 255, 255], 5.0, true, true, 0));
    check(&scene, [0, 255, 0, 255], 2);
    for sprite in &mut scene.instances[..3] {
        sprite.depth_offset = 6.0;
    }
    check(&scene, [0, 0, 255, 255], 1);
    use crate::sprite::DisplayBand::{Air, Ground, Top};
    // Deep roofs must still occlude a low body. Higher bands win even
    // at a smaller Y or a different local depth than the roof.
    scene.instances[3].depth_offset = 4096.;
    check(&scene, [255, 255, 255, 255], 3);
    scene.instances[1].band = Air;
    check(&scene, [0, 255, 0, 255], 2);
    scene.instances[0].band = Top;
    scene.instances[2].band = Top;
    check(&scene, [0, 0, 255, 255], 1);
    for s in &mut scene.instances[..3] {
        s.band = Ground;
    }
    check(&scene, [255, 255, 255, 255], 3);

    // A very near surface projectile paints over terrain, never over the
    // ground plane. A top cloud paints over both but lets orders reach them.
    let mut surface = item(4, [180, 24, 30, 255], 8192., true, false, 0);
    surface.band = crate::sprite::DisplayBand::Surface;
    let mut stack = SpriteScene { instances: vec![] };
    let mut digging = item(8, [230, 10, 120, 255], 9000., true, false, 0);
    digging.band = crate::sprite::DisplayBand::Underground;
    stack.instances.push(digging);
    check(&stack, [230, 10, 120, 255], 8);
    stack.instances.insert(0, surface);
    check(&stack, [180, 24, 30, 255], 4);
    stack
        .instances
        .push(item(5, [0, 255, 0, 255], -255., true, true, 0));
    check(&stack, [0, 255, 0, 255], 5);
    let mut cloud = item(6, [255, 255, 255, 255], -4096., true, false, 0);
    cloud.band = Top;
    cloud.pick_through = true;
    cloud.pickable = false;
    stack.instances.push(cloud);
    check(&stack, [255; 4], 5);
    let mut plane = item(7, [0, 0, 255, 255], -8192., true, false, 0);
    plane.band = Air;
    stack.instances.push(plane);
    check(&stack, [255; 4], 7);
    // A ground beam and an air painter both ignore depth writes. A mere
    // depth test cannot enforce their relative order. The HUD stays last.
    let mut geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[], &stack),
        &BTreeSet::new(),
        None,
        &[],
    );
    let tri = [[-2., -2.], [4., -2.], [-2., 4.]].map(|position| geometry::Vertex {
        position,
        color: [1., 0., 0., 1.],
        depth: 0.,
    });
    geometry.append_effect(&tri, 8192.);
    let pixel = |geo: &geometry::Geometry| {
        let view = pollster::block_on(super::render_offscreen(&camera, &cached, geo)).unwrap();
        view[(10 * 20 + 10) * 4..(10 * 20 + 11) * 4].to_vec()
    };
    assert_eq!(pixel(&geometry), [255; 4]);
    geometry.set_world_clip([0., 0., 20., 20.]);
    geometry.append_overlay(&tri);
    assert_eq!(pixel(&geometry), [255, 0, 0, 255]);

    // A mounted layer can sort either side of a moving object. Its large
    // depth passes the host but must not become a new depth barrier.
    let mut mounted = SpriteScene {
        instances: vec![
            item(3, [255; 4], 5., true, true, 0),
            item(2, [0, 255, 0, 255], 10., true, false, 0),
            item(3, [255, 0, 0, 255], 100., false, false, -1),
        ],
    };
    check(&mounted, [0, 255, 0, 255], 2);
    mounted.instances[2] = item(3, [255, 0, 0, 255], 100., false, false, 1);
    check(&mounted, [255, 0, 0, 255], 3);
    mounted
        .instances
        .push(item(4, [0, 0, 255, 255], 101., true, true, 0));
    check(&mounted, [0, 0, 255, 255], 4);
}
