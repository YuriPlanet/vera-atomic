// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::Handle;

fn instance(shade: u8) -> SpriteInstance {
    SpriteInstance {
        entity: Handle(1),
        frame: Arc::new(SpriteFrame::new(
            1,
            1,
            0,
            0,
            vec![shade, shade, shade, 255],
            vec![0.0],
        )),
        position: [0.5, 0.5, 0.0],
        opacity: 1.0,
        tint: [1.0; 3],
        lighting: [1.0; 4],
        primary: true,
        pickable: true,
        pick_through: false,
        depth_offset: 0.0,
        ignore_fog: false,
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_reload_stages_a_fresh_material_budget_and_retains_cache_on_failure() {
    let adapter = pollster::block_on(
        wgpu::Instance::default().request_adapter(&wgpu::RequestAdapterOptions::default()),
    )
    .unwrap();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let (_, layout, _) = camera_bindings(&device);
    let fog = crate::gpu::fog::FogGpu::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut sprites = Sprites::new(
        &device,
        &layout,
        &fog.layout,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );

    let old = instance(50);
    let old_frame = Arc::downgrade(&old.frame);
    let first = SpriteScene {
        instances: vec![old],
    };
    sprites
        .prepare(&device, &queue, &first, DepthMode::Placeholder)
        .unwrap();
    drop(first);
    // Model a full old-generation budget without allocating large textures.
    sprites.materials.bytes = MATERIAL_BYTES;
    let mut invalid = instance(100);
    invalid.position[0] = f32::NAN;
    let rejected = SpriteScene {
        instances: vec![instance(70), invalid],
    };
    assert!(
        sprites
            .replace_materials(&device, &queue, &rejected)
            .is_err()
    );
    assert_eq!(sprites.materials.bytes, MATERIAL_BYTES);
    assert!(old_frame.upgrade().is_some());
    assert_eq!(sprites.draw_counts(), (1, 0));

    let second = SpriteScene {
        instances: vec![instance(200)],
    };
    sprites.replace_materials(&device, &queue, &second).unwrap();
    assert_eq!(sprites.materials.bytes, 8);
    assert_eq!(sprites.materials.entries.len(), 1);
    assert!(old_frame.upgrade().is_none());
    sprites
        .prepare(&device, &queue, &second, DepthMode::Placeholder)
        .unwrap();
    assert_eq!(sprites.materials.bytes, 8);
    assert_eq!(sprites.draw_counts(), (1, 0));
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_materials_evict_idle_frames_but_keep_the_whole_current_draw() {
    let adapter = pollster::block_on(
        wgpu::Instance::default().request_adapter(&wgpu::RequestAdapterOptions::default()),
    )
    .unwrap();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let (_, layout, _) = camera_bindings(&device);
    let fog = crate::gpu::fog::FogGpu::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut sprites = Sprites::new(
        &device,
        &layout,
        &fog.layout,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    sprites.materials.max_bytes = 16;
    let a = instance(50);
    let b = instance(100);
    let weak_b = Arc::downgrade(&b.frame);
    let first = SpriteScene {
        instances: vec![a.clone(), b],
    };
    sprites
        .prepare(&device, &queue, &first, DepthMode::Placeholder)
        .unwrap();
    drop(first);
    let c = instance(150);
    // The old A appears after the new C, so it must be protected before
    // the preparation loop starts, not only when it is encountered.
    let second = SpriteScene {
        instances: vec![c, a],
    };
    sprites
        .prepare(&device, &queue, &second, DepthMode::Placeholder)
        .unwrap();
    assert!(weak_b.upgrade().is_none());
    assert_eq!(sprites.materials.bytes, 16);
    assert_eq!(sprites.materials.entries.len(), 2);
    assert_eq!(sprites.draw_counts(), (2, 0));
    assert_eq!(sprites.world_upload_bytes(), 2 * 84);

    let mut oversized = second;
    oversized.instances.push(instance(200));
    sprites
        .prepare(&device, &queue, &oversized, DepthMode::Placeholder)
        .unwrap();
    assert!(sprites.warned_world_material);
    assert_eq!(sprites.materials.entries.len(), 2);
    assert_eq!(sprites.draw_counts(), (2, 0));
    assert_eq!(
        sprites.world_upload_bytes(),
        2 * 84,
        "rejected material must not count as uploaded"
    );

    // With bytes unconstrained, the independent entry limit still evicts
    // an idle frame while protecting a later frame in this same draw.
    let old_c = Arc::downgrade(&oversized.instances[0].frame);
    let keep = oversized.instances[1].clone();
    drop(oversized);
    sprites.materials.max_bytes = MATERIAL_BYTES;
    sprites.materials.max_entries = 2;
    let replacement = SpriteScene {
        instances: vec![instance(220), keep],
    };
    sprites
        .prepare(&device, &queue, &replacement, DepthMode::Placeholder)
        .unwrap();
    assert!(old_c.upgrade().is_none());
    assert_eq!(sprites.materials.entries.len(), 2);
    let mut over_count = replacement;
    over_count.instances.push(instance(230));
    sprites
        .prepare(&device, &queue, &over_count, DepthMode::Placeholder)
        .unwrap();
    assert!(sprites.warned_world_material);
    assert_eq!(sprites.materials.entries.len(), 2);
    assert_eq!(sprites.draw_counts(), (2, 0));
}
