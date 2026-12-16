// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::MAX_ACTIVE_EFFECTS;

#[test]
#[ignore = "requires GPU; 20k moving masks and deliberate simultaneous emitter pressure"]
fn gpu_twenty_thousand_animated_shadows_and_particle_pressure() {
    let rules = compile_ini("rules.ini", "[Entity:Unit]\n").unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        "
[Visual:Unit]
Kind=SHP
Image=paired.shp
Palette=practice.pal
Shadow=yes
Idle.Frames=2
Idle.Ticks=1

[Animation:Animated]
Image=practice.shp
Palette=practice.pal
Start=2
Frames=6
TicksPerFrame=1
Opacity=50
ZAdjust=-15

[Emitter:Unit:Probe]
Mode=Point
Period=30
Lifetime=6
Velocity=0,0,4
Animation=Animated
Wind=1,0,0
SpawnRadius=12
",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let id = rules.symbols.template("Unit").unwrap().0;
    let (camera, entities) = grid(id, id, false);
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let mask = |scene: &SceneVisuals| {
        scene
            .sprites
            .instances
            .iter()
            .find(|e| e.entity == entities[0].handle && !e.primary)
            .unwrap()
            .frame
            .clone()
    };
    let drops = scene.update(&packet(0, &entities), &[], &[]).unwrap();
    assert_eq!(drops, COUNT - MAX_ACTIVE_EFFECTS);
    let first = mask(&scene);
    let frame = packet(1, &entities);
    assert_eq!(scene.update(&frame, &[], &[]).unwrap(), 0);
    assert!(!std::sync::Arc::ptr_eq(&first, &mask(&scene)));
    let peak = scene.sprites.instances.len();
    assert_eq!(peak, COUNT * 2 + MAX_ACTIVE_EFFECTS);
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &scene.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let profile = pollster::block_on(profile_offscreen(&camera, &cached, &geometry, 60)).unwrap();
    assert_eq!(profile.sprite_counts.omitted, 0);
    assert_eq!(profile.sprite_counts.requested, peak);
    let mut ms: Vec<_> = profile
        .frame_times
        .iter()
        .map(|d| d.as_secs_f64() * 1000.)
        .collect();
    ms.sort_by(f64::total_cmp);
    let (frames, bytes) = scene.assets.as_ref().unwrap().1.frame_cache_usage();
    println!(
        "20k animated shadow + SHP pressure, peak={peak} effects={} rejected_at_pool={drops} omitted=0 cached={frames}/{bytes}B draws={:?} p95_ms={:.3}",
        scene.effects.len(),
        profile.draw_calls,
        ms[(ms.len() * 95).div_ceil(100) - 1]
    );
    assert_eq!(scene.update(&packet(6, &entities), &[], &[]).unwrap(), 0);
    assert_eq!(scene.sprites.instances.len(), COUNT * 2);
    assert!(scene.effects.is_empty());
}
