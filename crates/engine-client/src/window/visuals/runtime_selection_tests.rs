// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::runtime_tests::{Practice, entity, packet};
use super::*;
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::TerrainPacket;
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn authored_resource_overlay_submits_its_paired_shadow() {
    struct Paired;
    impl ArchiveSource for Paired {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            if name == "ore.pal" {
                return Ok(Some(Arc::<[u8]>::from(vec![0; 768]).into()));
            }
            if name != "ore.shp" {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            for word in [0_u16, 1, 1, 2] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            for offset in [56_u32, 57] {
                for word in [0_u16, 0, 1, 1] {
                    bytes.extend_from_slice(&word.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&offset.to_le_bytes());
            }
            bytes.extend_from_slice(&[1, 2]);
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let compiled =
        compile_ini("rules.ini", "[TileResource:Ore]\nCapacity=10\nInterval=1\n").unwrap();
    let config = VisualConfig::compile(
        "visual.ini",
        "[ResourceVisual:Ore]\nImage=ore.shp\nPalette=ore.pal\nShadow=yes\n",
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, &Paired, None).unwrap();
    let mut frame = packet(1, &[]);
    frame.resources = vec![engine_render_proto::ResourceCell {
        x: 0,
        y: 0,
        height: 0,
        resource: 0,
        amount: 10,
        capacity: 10,
    }]
    .into();
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(visuals.sprites.instances.len(), 2);
    assert!(visuals.sprites.instances[0].frame.darken());
    assert!(visuals.sprites.instances[0].frame.terrain_darken());
    assert!(!visuals.sprites.instances[1].frame.darken());
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .all(|sprite| sprite.pick_through)
    );
}

#[test]
fn primary_pick_policy_survives_missing_optional_art_and_box_selection() {
    let compiled = compile_ini("pick.ini", "[Entity:Unit]\n[Entity:Crate]\n").unwrap();
    for image in ["practice.shp", "missing.shp"] {
        let text = format!(
            "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Visual:Crate]\nKind=SHP\nImage={image}\nPalette=practice.pal\nOptional=yes\nPickable=no\nPickThrough=yes\n"
        );
        let config =
            VisualConfig::compile("visual.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &Practice, None).unwrap();
        let unit = entity(1, compiled.symbols.template("Unit").unwrap().0, 0, 0);
        let crate_entity = entity(2, compiled.symbols.template("Crate").unwrap().0, 0, 0);
        let frame = packet(1, &[unit, crate_entity]);
        visuals.update(&frame, &[], &[]).unwrap();
        let crate_sprite = visuals
            .sprites
            .instances
            .iter()
            .find(|sprite| sprite.entity == crate_entity.handle && sprite.primary)
            .unwrap();
        assert!(!crate_sprite.pickable && crate_sprite.pick_through);
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [100.0, 100.0],
        };
        let terrain = TerrainIndex::new(&TerrainPacket::default());
        assert_eq!(
            select_visible(
                &camera,
                &terrain,
                &frame.entities,
                &visuals.sprites,
                [0.0, 0.0],
                [100.0, 100.0]
            ),
            BTreeSet::from([unit.handle])
        );
    }
}

#[test]
fn opaque_ore_crate_and_unit_share_depth_and_selection_order() {
    struct Solid;
    impl ArchiveSource for Solid {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            if name == "solid.pal" {
                return Ok(Some(Arc::<[u8]>::from(vec![63; 768]).into()));
            }
            if !["unit.shp", "box.shp", "ore.shp"].contains(&name) {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            for word in [0_u16, 31, 31, 1] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            for word in [0_u16, 0, 31, 31] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(&32_u32.to_le_bytes());
            bytes.extend(std::iter::repeat_n(1_u8, 31 * 31));
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let compiled = compile_ini(
        "pick.ini",
        "[Entity:Unit]\n[Entity:Box]\n[TileResource:Ore]\nCapacity=10\nInterval=10\n",
    )
    .unwrap();
    let text = "[Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=solid.pal\nAnchor=15,15\n[Visual:Box]\nKind=SHP\nImage=box.shp\nPalette=solid.pal\nAnchor=15,15\nDepthBias=-1\nPickable=no\nPickThrough=yes\n[ResourceVisual:Ore]\nImage=ore.shp\nPalette=solid.pal\nAnchor=15,15\nFrames=1\nDepthBias=-10\n";
    let config =
        VisualConfig::compile("visual.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Solid, None).unwrap();
    let unit = entity(
        1,
        compiled.symbols.template("Unit").unwrap().0,
        1 << 31,
        1 << 31,
    );
    let box_entity = entity(
        2,
        compiled.symbols.template("Box").unwrap().0,
        1 << 31,
        1 << 31,
    );
    let mut frame = packet(1, &[unit, box_entity]);
    frame.resources = vec![engine_render_proto::ResourceCell {
        x: 0,
        y: 0,
        height: 0,
        resource: 0,
        amount: 10,
        capacity: 10,
    }]
    .into();
    visuals.update(&frame, &[], &[]).unwrap();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let terrain = TerrainIndex::new(&TerrainPacket::default());
    let anchor = camera.screen(crate::project_entity(&unit));
    let screen = [anchor[0] + 0.5, anchor[1] - 14.5];
    let point = camera.world(screen);
    let sample = |handle| {
        let sprite = visuals
            .sprites
            .instances
            .iter()
            .find(|item| item.entity == handle && (handle == Handle(u64::MAX) || item.primary))
            .unwrap();
        let projected = crate::project(sprite.position[0], sprite.position[1], sprite.position[2]);
        let x = (point[0] - projected[0] - sprite.frame.offset_x as f32).floor() as usize;
        let y = (point[1] - projected[1] - sprite.frame.offset_y as f32).floor() as usize;
        let index = y * sprite.frame.width as usize + x;
        assert_eq!(
            sprite.frame.rgba()[index * 4 + 3],
            255,
            "common sample must be opaque"
        );
        crate::sprite::world_depth(sprite.position) + sprite.frame.depth()[index]
    };
    let ore_depth = sample(Handle(u64::MAX));
    let box_depth = sample(box_entity.handle);
    let unit_depth = sample(unit.handle);
    assert!(
        ore_depth < box_depth && box_depth < unit_depth,
        "depths: ore={ore_depth} box={box_depth} unit={unit_depth}"
    );
    assert_eq!(
        pick(&camera, &terrain, &visuals.sprites, screen),
        Some(unit.handle)
    );
    assert_eq!(
        select_visible(
            &camera,
            &terrain,
            &frame.entities,
            &visuals.sprites,
            [0.0, 0.0],
            [100.0, 100.0]
        ),
        BTreeSet::from([unit.handle])
    );
}
