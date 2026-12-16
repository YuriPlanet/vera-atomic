// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compare the actual GPU output with a CPU sample *after* submission.
//! Calling rgba() before material preparation would silently test uploads only.
use super::*;
use crate::{
    gpu::sprite::{
        DepthMode, SpriteFrame, SpriteScene, Sprites,
        tests::{instance, setup},
    },
    visuals::voxel::fixtures::{self, synthetic},
};
use std::sync::Arc;

fn posed(frames: Vec<Arc<SpriteFrame>>) -> SpriteScene {
    SpriteScene {
        instances: frames
            .into_iter()
            .map(|frame| {
                let mut item = instance(0);
                item.frame = frame;
                item
            })
            .collect(),
    }
}

fn renderer(sprites: &Sprites) -> &Renderer {
    sprites
        .voxels
        .0
        .get()
        .unwrap()
        .as_ref()
        .expect("compute renderer was disabled")
}

fn check_batch(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    sprites: &mut Sprites,
    scene: &SpriteScene,
) {
    let prepare = |s: &mut Sprites| s.prepare(device, queue, scene, DepthMode::Art, 1.).unwrap();
    prepare(sprites);
    let r = renderer(sprites);
    let n = r.targets.len();
    assert_eq!(n, scene.instances.len(), "unexpected CPU fallback");
    let bytes = u64::from(r.pixels) * 8;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    sprites.encode_voxels(queue, &mut encoder);
    encoder.copy_buffer_to_buffer(&renderer(sprites).planes, 0, &readback, 0, bytes);
    let submission = queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .unwrap();
    rx.recv().unwrap().unwrap();
    let data = readback.slice(..).get_mapped_range().unwrap();
    let words = bytemuck::cast_slice::<u8, u32>(&data);
    let mut base = 0;
    for (i, item) in scene.instances.iter().enumerate() {
        let f = &item.frame;
        assert!(f.voxel_request().is_some(), "GPU draw touched CPU pixels");
        let stride = f.width.next_multiple_of(ROW_ALIGN) as usize;
        let area = stride * f.height as usize;
        let pixels = f.rgba().as_chunks::<4>().0;
        let depths = f.depth();
        for (pos, rgba) in pixels.iter().enumerate() {
            let y = pos / f.width as usize;
            let x = pos % f.width as usize;
            let word = base + y * stride + x;
            assert_eq!(
                words[word + area].to_le_bytes(),
                *rgba,
                "colour in part {i} at ({x},{y})"
            );
            let z = if rgba[3] == 0 { 0. } else { depths[pos] };
            assert_eq!(
                f32::from_bits(words[word]),
                z,
                "depth in part {i} at ({x},{y})"
            );
        }
        base += 2 * area;
    }
    assert_eq!(base, words.len());
    drop(data);
    readback.unmap();
    prepare(sprites);
    assert!(
        renderer(sprites).targets.is_empty(),
        "resident material requeued"
    );
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_voxel_materials_resolve_limb_ties_masks_and_receiver_depth() {
    let (device, queue, mut sprites) = setup();
    let model = synthetic();
    let scene = posed(model.frames(16));
    check_batch(&device, &queue, &mut sprites, &scene);

    // A pre-existing CPU image (e.g. exact slope support) should be
    // uploaded once. Its uncached sibling still goes through compute.
    let mixed = posed(model.frames(1));
    let _ = mixed.instances[0].frame.rgba();
    sprites
        .prepare(&device, &queue, &mixed, DepthMode::Art, 1.)
        .unwrap();
    assert_eq!(renderer(&sprites).targets.len(), 1);
    assert!(mixed.instances[1].frame.voxel_request().is_some());
    let mut encoder = device.create_command_encoder(&Default::default());
    sprites.encode_voxels(&queue, &mut encoder);
    queue.submit([encoder.finish()]);

    // The last complete pose fits. The next pose must fall back atomically
    // without touching the queued targets or charging work for partial jobs.
    let fallback = posed(model.frames(1));
    let first = &fallback.instances[0].frame;
    let work = first.voxel_request().unwrap().plan.work;
    sprites.voxels.0.get_mut().unwrap().as_mut().unwrap().work = MAX_WORK - work;
    sprites
        .prepare(&device, &queue, &fallback, DepthMode::Art, 1.)
        .unwrap();
    assert_eq!(renderer(&sprites).targets.len(), 1);
    assert_eq!(renderer(&sprites).work, MAX_WORK);
    assert!(first.voxel_request().is_some());
    assert!(fallback.instances[1].frame.voxel_request().is_none());
    let mut encoder = device.create_command_encoder(&Default::default());
    sprites.encode_voxels(&queue, &mut encoder);
    queue.submit([encoder.finish()]);
    assert!(!sprites.degraded());
    // Simulate a device without compute. No partially generated materials
    // or GPU readback may be needed to draw or hit-test the next frame.
    sprites.voxels = Cache(OnceLock::from(None));
    let scene = posed(model.frames(2));
    sprites
        .prepare(&device, &queue, &scene, DepthMode::Art, 1.)
        .unwrap();
    assert!(!sprites.degraded());
    assert!(
        scene
            .instances
            .iter()
            .all(|item| item.frame.voxel_request().is_none())
    );
    assert!(
        scene.instances[0]
            .frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] != 0)
    );
}

#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_voxel_materials_and_cpu_uploads_compose_the_same_world_pixels() {
    use crate::{
        Camera,
        geometry::{CacheStats, StaticGeometry},
        gpu::TestRenderer,
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, TerrainPacket};

    let gpu = TestRenderer::new();
    let model = synthetic();
    let camera = Camera {
        center: [0., 15.],
        size: [128., 96.],
        zoom: 2.,
    };
    let index = TerrainIndex::new(&TerrainPacket::default());
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let mut background = instance(0);
    background.entity = Handle(12);
    background.frame = Arc::new(SpriteFrame::new(
        60,
        42,
        -30,
        -21,
        [208, 180, 136, 255].repeat(60 * 42),
        vec![-32.; 60 * 42],
    ));
    let mut scene = SpriteScene {
        instances: vec![background],
    };
    let render = |sprites: &SpriteScene| gpu.sprites(&camera, &index, &terrain, sprites);
    let empty = render(&scene);
    let mut posed = posed(model.frames(4));
    let mut mask = posed.instances.pop().unwrap();
    let mut body = posed.instances.pop().unwrap();
    mask.opacity = 0.5;
    mask.primary = false;
    body.position[2] = 0.3;
    scene.instances.extend([mask, body]);
    let computed = render(&scene);
    for item in &scene.instances[1..] {
        assert!(item.frame.voxel_request().is_some());
        let _ = item.frame.rgba();
    }
    let uploaded = render(&scene);
    assert_eq!(
        computed
            .iter()
            .zip(&uploaded)
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
    let changed = |a: &[u8], b: &[u8]| a.iter().zip(b).any(|(x, y)| x != y);
    scene.instances.pop();
    let shadow = render(&scene);
    assert!(changed(&shadow, &empty), "no shadow received");
    assert!(changed(&computed, &shadow), "body was not drawn");
}

#[test]
#[ignore = "requires retail VXL/HVA/VPL and a graphics adapter"]
fn retail_voxel_pose_gpu_pixels_match_cpu_with_shadows_and_recoil() {
    let (device, queue, mut sprites) = setup();
    fixtures::retail(|frames| check_batch(&device, &queue, &mut sprites, &posed(frames)));
}
