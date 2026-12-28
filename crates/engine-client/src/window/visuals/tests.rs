// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::geometry::Draw;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_render_proto::{Layer, fx::Pose};

#[test]
fn draws_only_cues_inside_the_snapshot_bounds() {
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let frame = RenderFramePacket {
        frame: 9,
        ..Default::default()
    };
    let cue = |sequence, x, destroys| {
        let entity = Handle(1);
        let template = 0;
        let pose = Some(Pose {
            position: Point { x, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        });
        let kind = if destroys {
            CueKind::EntityDestroyed {
                contact_source: None,
                ability: None,
                entity,
                template,
                pose,
                warhead: None,
            }
        } else {
            CueKind::DamageApplied {
                hit: engine_render_proto::fx::Hit {
                    alerts_owner: true,
                    alerts_ally: false,
                    warhead: None,
                    previous: 10,
                    current: 9,
                    maximum: 10,
                },
                entity,
                template,
                pose,
            }
        };
        Cue {
            frame: frame.frame,
            sequence,
            kind,
        }
    };
    let mut visuals = SceneVisuals::new(map.bounds());
    visuals
        .update(
            &frame,
            &[cue(0, -1, false), cue(1, -1, true), cue(2, 0, false)],
            &[],
        )
        .unwrap();
    assert_eq!(visuals.effects().len(), 1);
    assert!(matches!(
        visuals.effects()[0].shape,
        Shape::Flare {
            center: [0.0, 0.0, 0.0],
            ..
        }
    ));
}

fn blueprint() -> Entity {
    Entity {
        handle: Handle(7),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id: 0,
        blueprint_pending: true,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}

#[test]
fn unmapped_blueprint_uses_visible_cached_sprite_and_alpha_picking() {
    let entity = blueprint();
    let frame = RenderFramePacket {
        entities: vec![entity],
        ..Default::default()
    };
    let mut visuals = SceneVisuals::default();
    visuals.update(&frame, &[], &[Some(1_i64 << 30)]).unwrap();
    assert_eq!(visuals.authored_sprites, 0);
    assert_eq!(visuals.sprites.instances[0].opacity, 0.25);
    let first = visuals.sprites.instances[0].frame.clone();
    visuals.update(&frame, &[], &[Some(1_i64 << 30)]).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &first,
        &visuals.sprites.instances[0].frame
    ));
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [80.0; 2],
    };
    let terrain = TerrainIndex::new(&engine_render_proto::TerrainPacket::default());
    assert_eq!(
        pick(&camera, &terrain, &visuals.sprites, [40.5, 40.5]),
        Some(entity.handle)
    );
    assert_eq!(
        pick(&camera, &terrain, &visuals.sprites, [27.5, 23.5]),
        None
    );
}

#[test]
fn target_indicator_is_visual_only_and_ignores_missing_entities() {
    let entity = blueprint();
    let frame = RenderFramePacket {
        entities: vec![entity],
        ..Default::default()
    };
    let sprites = SpriteScene::default();
    let mut geometry = Geometry::empty(&sprites);
    append_target_indicator(&mut geometry, &frame, Handle(99));
    assert!(geometry.vertices.is_empty());
    append_target_indicator(&mut geometry, &frame, entity.handle);
    assert_eq!(geometry.vertices.len(), 24);
    assert_eq!(geometry.commands, vec![Draw::Dynamic(0..24)]);
    assert!(
        geometry
            .vertices
            .iter()
            .all(|vertex| vertex.color == [1.0, 0.8, 0.1, 1.0])
    );
    assert!(sprites.instances.is_empty());
}

#[test]
fn attached_parts_follow_blueprint_visibility_alpha_and_primary_anchor() {
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    use engine_schema::compile_ini;
    use std::sync::Arc;
    struct Source;
    impl ArchiveSource for Source {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            let bytes = if name.eq_ignore_ascii_case("unit.pal") {
                vec![10; 768]
            } else if name.eq_ignore_ascii_case("unit.shp") {
                let mut bytes = Vec::new();
                for value in [0_u16, 2, 2, 1, 1, 1, 2, 2] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&32_u32.to_le_bytes());
                bytes.extend_from_slice(&[0, 16, 31, 10]);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let compiled = compile_ini(
        "rules",
        "[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\n",
    )
    .unwrap();
    let config = VisualConfig::compile("visual", "[Visual:Plan]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n[Layer:Plan:Bib]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nOrder=Behind\n[Layer:Plan:Light]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nBlueprint=Show\nPickable=yes\n", &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
    let mut entity = blueprint();
    entity.template_id = compiled.symbols.template("Plan").unwrap().0;
    let mut frame = RenderFramePacket {
        entities: vec![entity],
        ..Default::default()
    };
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(visuals.authored_sprites, 1);
    assert_eq!(visuals.sprites.instances.len(), 2);
    assert!(visuals.sprites.instances[0].primary);
    assert!(!visuals.sprites.instances[1].primary && visuals.sprites.instances[1].pickable);
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .all(|part| part.entity == entity.handle && part.opacity == 0.5)
    );
    frame.entities[0].blueprint_pending = false;
    visuals.update(&frame, &[], &[]).unwrap();
    let parts = &visuals.sprites.instances;
    assert_eq!(parts.len(), 3);
    assert!(!parts[0].primary && !parts[0].pickable);
    assert!(parts[1].primary && parts[1].pickable);
    assert!(!parts[2].primary && parts[2].pickable);
    assert!(
        parts
            .iter()
            .all(|part| part.opacity == 1.0 && part.position == parts[1].position)
    );
    assert!(Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
}

#[test]
fn firing_parts_return_to_global_idle_after_their_own_windows() {
    use engine_assets::{AssetError, SharedBytes};
    use engine_schema::compile_ini;
    use std::sync::Arc;
    struct Source;
    impl ArchiveSource for Source {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            let bytes = if name == "unit.pal" {
                vec![10; 768]
            } else if name == "unit.shp" {
                let mut bytes = Vec::new();
                for value in [0_u16, 1, 1, 6] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                for index in 0..6_u32 {
                    for value in [0_u16, 0, 1, 1] {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    bytes.extend_from_slice(&(152 + index).to_le_bytes());
                }
                bytes.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let compiled = compile_ini("rules", "[Entity:Unit]\n").unwrap();
    let config = VisualConfig::compile("visual", "[Visual:Unit]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\n[Layer:Unit:Long]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\nFire.Start=2\nFire.Frames=4\n[Layer:Unit:Short]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nIdle.Frames=2\nFire.Start=2\nFire.Frames=2\n", &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Source, None).unwrap();
    let mut entity = blueprint();
    entity.blueprint_pending = false;
    entity.template_id = compiled.symbols.template("Unit").unwrap().0;
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let cue = Cue {
        frame: 5,
        sequence: 0,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: entity.handle,
            source_template: entity.template_id,
            ability: 0,
            source_pose: pose,
            facing: 0,
            target: None,
            aim: pose,
        },
    };
    let mut frame = RenderFramePacket {
        frame: 5,
        entities: vec![entity],
        ..Default::default()
    };
    visuals.update(&frame, &[cue], &[]).unwrap();
    let parts = &visuals.sprites.instances;
    assert!(!Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
    assert!(Arc::ptr_eq(&parts[1].frame, &parts[2].frame));
    let idle_at_five = parts[0].frame.clone();
    frame.frame = 7;
    visuals.update(&frame, &[], &[]).unwrap();
    let parts = &visuals.sprites.instances;
    assert!(Arc::ptr_eq(&parts[0].frame, &idle_at_five));
    assert!(!Arc::ptr_eq(&parts[0].frame, &parts[1].frame));
    assert!(Arc::ptr_eq(&parts[0].frame, &parts[2].frame));
    frame.frame = 9;
    visuals.update(&frame, &[], &[]).unwrap();
    let parts = &visuals.sprites.instances;
    assert!(
        parts
            .iter()
            .all(|part| Arc::ptr_eq(&part.frame, &idle_at_five))
    );
}
