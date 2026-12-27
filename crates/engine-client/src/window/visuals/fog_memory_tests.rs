// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sprite::SpriteFrame;
use engine_render_proto::{Layer, fog::FogMode};
use std::sync::Arc;

fn frame(
    frame: u64,
    observer: u32,
    cells: [u8; 3],
    resources: Vec<ResourceCell>,
) -> RenderFramePacket {
    RenderFramePacket {
        frame,
        observer: Some(observer),
        fog: Some(FogView {
            observer,
            allied_houses: 1 << observer,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 3,
            height: 1,
            cells: cells.to_vec().into(),
        }),
        resources: resources.into(),
        ..Default::default()
    }
}
fn entity() -> Entity {
    Entity {
        handle: Handle(42),
        x: 1 << 32,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 100,
        identity: engine_render_proto::Identity::trusted(1),
        template_id: 9,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}
fn sprite(value: u8) -> SpriteInstance {
    SpriteInstance {
        entity: Handle(42),
        frame: Arc::new(SpriteFrame::new(
            1,
            1,
            0,
            0,
            vec![value, 2, 3, 255],
            vec![0.0],
        )),
        position: [1.0, 0.0, 0.0],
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
    }
}
fn resource() -> ResourceCell {
    ResourceCell {
        x: 1,
        y: 0,
        height: 0,
        resource: 2,
        amount: 5,
        capacity: 10,
    }
}

#[test]
fn frozen_body_and_resource_only_use_last_observed_values() {
    let mut memory = Memory::default();
    let visible = frame(1, 0, [2, 2, 0], vec![resource()]);
    let body = sprite(50);
    let shadow = sprite(8);
    memory.begin(&visible);
    memory.observe(&visible, &entity(), &[shadow, body.clone()]);
    memory.buildings.get_mut(&Handle(42)).unwrap().tint = ObservedTint {
        color: [0.5, 0.75, 1.0],
        brightness: 0.5,
        offset: 0.25,
    };
    let hidden = frame(2, 0, [2, 1, 0], vec![]);
    memory.begin(&hidden);
    let mut scene = SpriteScene::default();
    memory.append(&mut scene);
    assert_eq!(scene.instances.len(), 2);
    assert!(Arc::ptr_eq(&scene.instances[1].frame, &body.frame));
    assert!(
        scene
            .instances
            .iter()
            .all(|part| part.entity == Handle(u64::MAX)
                && !part.pickable
                && part.pick_through
                && !part.primary)
    );
    memory.apply_tints(&mut scene);
    assert_eq!(scene.instances[1].tint, [0.5, 0.75, 1.0]);
    assert_eq!(scene.instances[1].lighting[3], 0.75);
    assert_eq!(memory.resources().next(), Some(&resource()));
    assert_eq!(memory.buildings().next().unwrap().house, 1);
    let exposed_empty = frame(3, 0, [2, 2, 0], vec![]);
    memory.begin(&exposed_empty);
    assert_eq!(memory.buildings().count(), 0);
    assert_eq!(memory.resources().count(), 0);
}

#[test]
fn observer_alliance_and_anchor_visibility_control_memory() {
    let mut memory = Memory::default();
    let visible = frame(1, 0, [2, 2, 2], vec![]);
    memory.begin(&visible);
    memory.observe(&visible, &entity(), &[sprite(1)]);
    memory.begin(&frame(2, 0, [2, 1, 2], vec![]));
    assert_eq!(
        memory.buildings().count(),
        1,
        "a visible neighboring cell does not reveal an entity with a fogged anchor"
    );
    memory.begin(&frame(3, 0, [2, 2, 2], vec![]));
    assert_eq!(
        memory.buildings().count(),
        0,
        "a visible empty anchor clears the record"
    );
    memory.begin(&visible);
    memory.observe(&visible, &entity(), &[sprite(1)]);
    let mut allied = frame(2, 0, [2, 1, 0], vec![]);
    allied.fog.as_mut().unwrap().allied_houses |= 1 << 1;
    memory.begin(&allied);
    assert_eq!(memory.buildings().count(), 0);
    memory.begin(&visible);
    memory.observe(&visible, &entity(), &[sprite(1)]);
    memory.begin(&frame(2, 1, [2, 1, 0], vec![]));
    assert_eq!(
        memory.buildings().count(),
        0,
        "observer switch clears private memory"
    );
}

#[test]
fn admitted_live_identity_supersedes_ghost_even_when_ownership_changed_in_fog() {
    let mut memory = Memory::default();
    let visible = frame(1, 0, [2, 2, 0], vec![]);
    memory.begin(&visible);
    memory.observe(&visible, &entity(), &[sprite(1)]);
    let mut hidden = frame(2, 0, [2, 1, 0], vec![]);
    let mut transferred = entity();
    transferred.identity = engine_render_proto::Identity::trusted(0);
    hidden.entities.push(transferred);
    memory.begin(&hidden);
    assert_eq!(memory.buildings().count(), 0);
    let mut scene = SpriteScene::default();
    memory.append(&mut scene);
    assert!(scene.instances.is_empty());
}

#[test]
fn count_and_byte_caps_refuse_new_observations() {
    let mut memory = Memory::default();
    let visible = frame(1, 0, [2, 2, 0], vec![]);
    memory.begin(&visible);
    memory.bytes = MAX_BUILDING_BYTES;
    memory.observe(&visible, &entity(), &[sprite(1)]);
    assert!(memory.buildings.is_empty());
    memory.bytes = 0;
    let picture = sprite(1);
    for n in 0..=MAX_BUILDINGS {
        let mut e = entity();
        e.handle = Handle(n as u64);
        memory.observe(&visible, &e, std::slice::from_ref(&picture));
    }
    assert_eq!(memory.buildings.len(), MAX_BUILDINGS);
}

#[test]
fn scene_uses_building_depth_and_f5_drops_hidden_memory() {
    use crate::visuals::VisualConfig;
    use crate::window::visuals::{SceneVisuals, runtime_tests::Practice};
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Building]\nFootprint=Rect(8,1)\n")
        .unwrap();
    let config = VisualConfig::compile("visuals.ini", "[Visual:Building]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nDepthMode=Building\n", &rules.rules, &rules.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config.clone(), &Practice, None).unwrap();
    let mut building = entity();
    building.template_id = rules.symbols.template("Building").unwrap().0;
    let mut visible = frame(1, 0, [2, 2, 0], vec![]);
    visible.entities.push(building);
    visuals.update(&visible, &[], &[]).unwrap();
    let last = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == building.handle && sprite.primary)
        .unwrap()
        .frame
        .clone();
    let hidden = frame(2, 0, [2, 1, 0], vec![]);
    visuals.update(&hidden, &[], &[]).unwrap();
    assert_eq!(visuals.remembered_buildings().count(), 1);
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.pick_through && Arc::ptr_eq(&sprite.frame, &last))
    );
    let mut reloaded = SceneVisuals::load(config, &Practice, None).unwrap();
    reloaded.copy_transients(&visuals);
    reloaded.update(&hidden, &[], &[]).unwrap();
    assert_eq!(reloaded.remembered_buildings().count(), 0);
}

#[test]
fn whole_foundation_body_and_door_freeze_together_until_reveal_or_seek() {
    use crate::window::visuals::{SceneVisuals, runtime_tests::Practice};
    let compiled = engine_schema::compile_ini("b", "[Entity:B]\nFootprint=Rect(8,1)").unwrap();
    let ini = "[Visual:B]
Kind=SHP
Image=practice.shp
Palette=practice.pal
DepthMode=Building
[Layer:B:Base]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Order=Behind
Idle.Start=3
[Layer:B:Door]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=5
Idle.Frames=4
When.HealthAtMost=50
";
    let config =
        crate::visuals::VisualConfig::compile("test", ini, &compiled.rules, &compiled.symbols)
            .unwrap();
    let mut visuals = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut visible = frame(20, 0, [2, 2, 2], vec![]);
    let mut b = entity();
    b.template_id = compiled.symbols.template("B").unwrap().0;
    b.health = Some(engine_render_proto::Gauge {
        current: 50,
        maximum: 100,
    });
    visible.entities.push(b);
    visuals.update(&visible, &[], &[]).unwrap();
    let parts = visuals.sprites.instances.clone();
    assert_eq!(parts.len(), 3);
    assert!(parts[1].primary);
    for tick in [21, 22, 65] {
        visuals
            .update(&frame(tick, 0, [2, 1, 0], vec![]), &[], &[])
            .unwrap();
        assert_eq!(visuals.sprites.instances.len(), parts.len());
        for (part, saved) in visuals.sprites.instances.iter().zip(&parts) {
            assert!(Arc::ptr_eq(&part.frame, &saved.frame));
            assert_eq!(part.position, saved.position);
            assert!(part.pick_through && !part.primary && !part.pickable);
        }
    }
    visuals
        .update(&frame(19, 0, [2, 1, 0], vec![]), &[], &[])
        .unwrap();
    assert!(visuals.sprites.instances.is_empty());
}
