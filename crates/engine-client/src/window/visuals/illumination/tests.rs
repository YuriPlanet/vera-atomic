// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{Cell, Entity, TerrainPacket};
use std::sync::Arc;

#[test]
fn moving_and_removing_source_relights_and_air_uses_ground_relative_height() {
    let rules = engine_schema::compile_ini("r", "[Entity:Lamp]\n").unwrap();
    let config = VisualConfig::compile("v", "[Illumination:Lamp]\nLightVisibility=256\nLightIntensity=.5\nExtraLight=100\nAirborneSteps=yes\n", &rules.rules, &rules.symbols).unwrap();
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
        house: 0,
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
        }],
    };
    scene.instances.push(scene.instances[0].clone());
    state.apply(&index, &mut scene);
    assert_eq!(state.samples.len(), 1);
    state.apply(&index, &mut scene);
    assert_eq!(state.samples.len(), 1);
    assert!((scene.instances[0].lighting[3] - 1.4).abs() < 0.00001);
    entity.x = 1_i64 << 32;
    frame.frame += 1;
    frame.entities[0] = entity;
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 2);
    assert!(state.samples.is_empty());
    state.apply(&index, &mut scene);
    assert!((scene.instances[0].lighting[3] - 0.9).abs() < 0.00001);
    entity.x = -(1_i64 << 31);
    frame.entities[0] = entity;
    state.invalidate();
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 2);
    frame.frame += 1;
    frame.entities.clear();
    assert!(state.update(&frame, Some(&config)));
    assert_eq!(state.dirty.len(), 1);
    assert!(!state.update(&frame, Some(&config)));
}
