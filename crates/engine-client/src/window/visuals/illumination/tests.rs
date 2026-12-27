// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{Cell, Entity, TerrainPacket};
use std::sync::Arc;

#[test]
fn transient_sources_relight_and_are_removed_without_touching_entity_sources() {
    let frame = RenderFramePacket::default();
    let mut state = SceneLighting::new(Lighting {
        ambient: 0.4,
        ..Lighting::default()
    });
    assert!(state.update(&frame, None));
    let light = PointLight {
        position: [0.5, 0.5],
        visibility: 256.0,
        intensity: 0.3,
        tint: [0.0, 0.1, 0.2],
    };
    assert!(state.update_transient(&frame, None, vec![((0, 1), light)]));
    let sample = state.grid.sample(state.profile, [0.5, 0.5], 0);
    assert!((sample.intensity - 0.7).abs() < 0.00001);
    assert!(sample.tint[2] > sample.tint[0]);
    assert!(!state.update_transient(&frame, None, vec![((0, 1), light)]));
    assert!(state.update_transient(&frame, None, vec![]));
    assert_eq!(
        state.grid.sample(state.profile, [0.5, 0.5], 0).intensity,
        0.4
    );
    assert!(!state.dirty.is_empty());
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_transient_light_changes_terrain_pixels_and_expiry_restores_them() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        gpu::render_offscreen,
    };
    use std::collections::BTreeSet;
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let index = TerrainIndex::new(&terrain);
    let mut geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let frame = RenderFramePacket::default();
    let mut lighting = SceneLighting::new(Lighting {
        ambient: 0.35,
        ..Lighting::default()
    });
    lighting.update(&frame, None);
    lighting.relight(&mut geometry, &terrain);
    let camera = Camera {
        center: crate::project_cell(0, 0, 0),
        zoom: 1.0,
        size: [80.0, 80.0],
    };
    let sprites = SpriteScene::default();
    let render = |geometry: &StaticGeometry| {
        let draws = geometry::build_with_sprites(
            &camera,
            &index,
            geometry,
            (&frame, &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(render_offscreen(&camera, geometry, &draws)).unwrap()
    };
    let baseline = render(&geometry);
    let light = PointLight {
        position: [0.5, 0.5],
        visibility: 512.0,
        intensity: 0.5,
        tint: [0.0, 0.0, 0.3],
    };
    assert!(lighting.update_transient(&frame, None, vec![((0, 1), light)]));
    lighting.relight_changed(&mut geometry, &terrain);
    let bright = render(&geometry);
    assert_ne!(baseline, bright);
    assert!(lighting.update_transient(&frame, None, vec![]));
    lighting.relight_changed(&mut geometry, &terrain);
    assert_eq!(baseline, render(&geometry));

    let rules=engine_schema::compile_ini("rules","[CellField:Test]\nMaxLevel=10\nDecayInterval=10\nLifetimePerLevel=10\nPulseInterval=5\nPulseSignal=P\n[Event:P]\nEvent=OnCustomSignal(P)\nGlobal=yes\n").unwrap();
    let ini = "[FieldVisual:Test]\nColor=00FF00\nTint=40\nLight=10\n";
    let parse = |input: &str| VisualConfig::compile("visuals", input, &rules.rules, &rules.symbols);
    assert!(parse(&ini.replace("Test", "Missing")).is_err());
    assert!(parse(&ini.replace("40", "101")).is_err());
    let config = parse(ini).unwrap();
    for (tick, level) in [(1, 10), (2, 5), (3, 0)] {
        let mut packet = RenderFramePacket {
            frame: tick,
            ..Default::default()
        };
        if level > 0 {
            packet.fields = Arc::from([engine_render_proto::FieldCell {
                x: 0,
                y: 0,
                field: 0,
                level,
                maximum: 10,
            }]);
        }
        assert!(lighting.update(&packet, Some(&config)));
        lighting.relight_changed(&mut geometry, &terrain);
        let level_sample = lighting.grid.sample(lighting.profile, [0.5, 0.5], 0);
        assert!((level_sample.tint[1] - (1. + 0.04 * f32::from(level))).abs() < 0.00001);
        assert_eq!(
            lighting.grid.sample(lighting.profile, [1.5, 0.5], 0).tint,
            [1.; 3]
        );
        assert_eq!(baseline == render(&geometry), level == 0);
    }
}

#[test]
fn moving_and_removing_source_relights_and_air_uses_ground_relative_height() {
    let rules = engine_schema::compile_ini("r", "[Entity:Lamp]\n").unwrap();
    let config = VisualConfig::compile("v", "[Illumination:Lamp]\nLightVisibility=256\nLightIntensity=.5\nExtraLight=100\nAirLevelScale=0.8\nIntensityOnly=yes\n", &rules.rules, &rules.symbols).unwrap();
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: -1,
            y: 0,
            height: 2,
            blocked: false,
        }],
    };
    let index = TerrainIndex::new(&terrain);
    let mut entity = Entity {
        handle: Handle(1),
        x: -(1_i64 << 31),
        y: 1_i64 << 31,
        z: (26_i64 << 32) / 32 + (26_i64 << 32) / 32,
        layer: Layer::Air,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id: rules.symbols.template("Lamp").unwrap().0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    };
    let mut frame = RenderFramePacket {
        entities: vec![entity],
        ..Default::default()
    };
    let mut state = SceneLighting::new(Lighting {
        ambient: 0.5,
        rgb: [0.30, 0.40, 0.75],
        level: 0.1,
        ..Lighting::default()
    });
    assert!(state.update(&frame, Some(&config)));
    assert!(!state.update(&frame, Some(&config)));
    let mut scene = SpriteScene {
        instances: vec![crate::sprite::SpriteInstance {
            entity: entity.handle,
            frame: Arc::new(crate::sprite::SpriteFrame::new(
                1,
                1,
                0,
                0,
                vec![255; 4],
                vec![0.0],
            )),
            position: [-0.5, 0.5, 52.0 / 32.0],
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
    scene.instances.push(scene.instances[0].clone());
    scene.instances[1].entity = Handle(2);
    state.apply(&index, &mut scene);
    assert_eq!(state.samples.len(), 1);
    state.apply(&index, &mut scene);
    assert_eq!(state.samples.len(), 1);
    assert_eq!(scene.instances[0].lighting[..3], [1.; 3]);
    assert_eq!(scene.instances[1].lighting[..3], [0.3, 0.4, 0.75]);
    assert!((scene.instances[0].lighting[3] - 1.38).abs() < 0.00001);
    entity.x = 1_i64 << 32;
    frame.frame += 1;
    frame.entities[0] = entity;
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 2);
    assert!(state.samples.is_empty());
    state.apply(&index, &mut scene);
    assert!((scene.instances[0].lighting[3] - 0.88).abs() < 0.00001);
    entity.x = -(1_i64 << 31);
    frame.entities[0] = entity;
    state.invalidate();
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 2);
    // Switch viewers without advancing the simulation.
    frame.observer = Some(1);
    frame.entities.clear();
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 1);
    assert!(state.objects.is_empty());
    assert!(!state.update(&frame, Some(&config)));
    frame.observer = None;
    frame.entities.push(entity);
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.objects.len(), 1);
}

#[test]
fn map_lighting_is_restored_after_explicit_override_is_removed() {
    let rules = engine_schema::compile_ini("rules", "[Entity:Marker]\n").unwrap();
    let base = VisualConfig::compile("visuals", "", &rules.rules, &rules.symbols).unwrap();
    let override_config = VisualConfig::compile(
        "visuals",
        "[Lighting]\nAmbient=.3\nRed=.6\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let map = Lighting {
        ambient: 0.7,
        rgb: [0.9, 0.8, 0.7],
        ground: 0.05,
        level: 0.008,
    };
    let frame = RenderFramePacket::default();
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 2,
            blocked: false,
        }],
    };
    let mut geometry =
        crate::geometry::StaticGeometry::new(&terrain, &crate::geometry::CacheStats::default());
    let mut state = SceneLighting::with_map(map, map);
    state.reconfigure(Some(&override_config), &frame, &mut geometry, &terrain);
    assert_eq!(state.profile, override_config.lighting());
    state.reconfigure(Some(&base), &frame, &mut geometry, &terrain);
    assert_eq!(state.profile, map);
    assert!((state.profile.sample([0.5, 0.5], 2, &[]).intensity - 0.666).abs() < 0.00001);
}
