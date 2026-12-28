// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A real device-limit refusal with a valid frame, one silent omission and a HUD.
use super::*;
use crate::{
    geometry::{self, CacheStats, LightStamp, wave},
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
};
use engine_render_proto::{Handle, TerrainPacket};
use std::sync::Arc;

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_audit_distinguishes_device_rejection_from_zero_opacity_and_keeps_hud() {
    let mut descriptor = device_descriptor();
    // Deliberately constrain this test device, never the window or shared fixtures.
    descriptor.required_limits.max_texture_dimension_2d = 1024;
    let gpu = TestRenderer(pollster::block_on(request_context_with(descriptor)).unwrap());
    let limit = gpu.0.1.limits().max_texture_dimension_2d;
    assert_eq!(limit, 1024);
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [16.; 2],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let item = |id, width: u32, opacity| {
        let frame = SpriteFrame::new(
            width,
            1,
            0,
            0,
            [255, 0, 0, 255].repeat(width as usize),
            vec![0.; width as usize],
        );
        assert!(frame.valid());
        SpriteInstance {
            entity: Handle(id),
            frame: Arc::new(frame),
            position: [0.; 3],
            opacity,
            tint: [1.; 3],
            lighting: [1.; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.,
            color_mask: [0; 3],
            ignore_fog: false,
        }
    };
    for rejected in [false, true] {
        let mut sprites = SpriteScene {
            instances: vec![item(1, 1, 1.), item(2, 1, 0.)],
        };
        if rejected {
            sprites.instances.push(item(3, limit + 1, 1.));
        }
        let mut g = Geometry::empty(&sprites);
        g.audit_effects(&camera);
        let mut quad = Vec::new();
        geometry::polygon(
            &mut quad,
            &[[-7., -7.], [-3., -7.], [-3., -3.], [-7., -3.]],
            [0., 1., 0., 1.],
        );
        if rejected {
            // Reject whole over-budget batches without creating large GPU buffers.
            let oversized = quad.repeat(geometry::MAX_WORLD_EFFECT_VERTICES / 6 + 1);
            g.append_world_effect(&oversized, &vec![[0.; 2]; oversized.len()]);
            let sample = wave::Sample {
                pos: [0.; 4],
                fog_phase: [1.; 4],
                displacement: [0.; 4],
                tint: [1.; 4],
            };
            g.append_wave(&vec![sample; wave::MAX_VERTICES + 3]);
            let neutral = LightStamp {
                origin: [-2; 2],
                size: [1; 2],
                indices: Arc::from([127]),
                color: [255; 3],
            };
            for _ in 0..=geometry::MAX_LIGHT_STAMPS {
                g.stamp(neutral.clone());
            }
            assert!(g.vertices.is_empty() && g.waves.is_empty());
        }
        g.set_world_clip([0., 0., 16., 16.]);
        g.append_overlay(&quad);
        let result = gpu.render_cycle_profile(&camera, &terrain, &g, None);
        let counts = result.sprite_counts;
        assert_eq!(counts.opaque + counts.transparent, 1);
        assert_eq!(counts.omitted, 1 + usize::from(rejected));
        assert_eq!(
            result.scene_refusals(&g),
            [
                ("WorldEffectLimit", usize::from(rejected)),
                ("BeamLimit", 0),
                ("WaveLimit", usize::from(rejected)),
                ("LightStampLimit", usize::from(rejected)),
                ("WorldSpriteOmitted", usize::from(rejected)),
            ]
        );
        let pixel = |x: usize, y: usize| &result.rgba[(y * 16 + x) * 4..(y * 16 + x + 1) * 4];
        assert_eq!(pixel(8, 8), [255, 0, 0, 255]);
        assert_eq!(pixel(2, 2), [0, 255, 0, 255]);
    }
}
