// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{Cell, Entity, Layer, terrain_art::TileImage};

#[test]
fn grid_materials_color_water_and_beach_without_changing_terrain_geometry() {
    let terrain = TerrainPacket {
        cells: (0..5)
            .map(|x| Cell {
                x,
                y: 0,
                height: if x == 3 { 2 } else { 0 },
                blocked: x == 4,
            })
            .collect(),
    };
    let normal = StaticGeometry::new(&terrain, &CacheStats::default());
    let stats = CacheStats::default();
    let colored = StaticGeometry::with_grid_materials(&terrain, &stats, |x, _| match x {
        1 | 4 => GridMaterial::Water,
        2 | 3 => GridMaterial::Beach,
        _ => GridMaterial::Default,
    });
    let old = normal.vertices();
    let new = colored.vertices();
    assert_eq!(stats.builds(), 1);
    assert_eq!(new.len(), old.len());
    for (a, b) in old.iter().zip(new) {
        assert_eq!((a.position, a.depth), (b.position, b.depth));
    }
    assert_eq!(new[0].color, old[0].color);
    assert_eq!(new[6].color, [0.16, 0.32, 0.48, 1.0]);
    assert_eq!(new[12].color, [0.55, 0.48, 0.30, 1.0]);
    assert_eq!(new[18].color, [0.55 + 0.05, 0.48 + 0.05, 0.30 + 0.05, 1.0]);
    assert_eq!(new[24].color, old[24].color);
}

#[test]
fn artwork_atlas_has_guard_and_uses_decoded_offsets_at_cell_height() {
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 2,
            blocked: false,
        }],
    };
    let tile = TileImage {
        indices: None,
        ramp: None,
        width: 2,
        height: 3,
        offset_x: -3,
        offset_y: -12,
        rgba: vec![123; 2 * 3 * 4],
        depth: vec![0; 2 * 3],
    };
    let art = TerrainArt {
        palette: None,
        tiles: vec![tile],
        cells: vec![0],
    };
    let stats = CacheStats::default();
    let cached = StaticGeometry::with_art(&terrain, &art, &stats).unwrap();
    let texture = cached.texture().unwrap();
    assert_eq!((texture.width, texture.height), (4096, 5));
    assert_eq!(&texture.rgba[..4], &[0, 0, 0, 0]);
    let pixel = (texture.width as usize + 1) * 4;
    assert_eq!(&texture.rgba[pixel..pixel + 4], &[123; 4]);
    let vertices = cached.texture_vertices();
    assert_eq!(vertices.len(), 6);
    assert_eq!(cached.terrain_vertex_count(), 6);
    assert!(cached.vertices().is_empty());
    let p = project_cell(0, 0, 2);
    assert_eq!(
        vertices[0].position,
        [p[0] - 30.0 - 3.0, p[1] - 15.0 - 12.0]
    );
    assert_eq!(
        vertices[2].position,
        [vertices[0].position[0] + 2.0, vertices[0].position[1] + 3.0]
    );
    assert_eq!(vertices[0].uv, [1.0 / 4096.0, 1.0 / 5.0]);
    assert_eq!(stats.builds(), 1);
}

#[test]
fn artwork_culling_uses_expanded_image_bounds() {
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 6,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        tiles: vec![TileImage {
            indices: None,
            ramp: None,
            width: 60,
            height: 30,
            offset_x: -160,
            offset_y: -90,
            rgba: vec![255; 60 * 30 * 4],
            depth: vec![0; 60 * 30],
        }],
        cells: vec![0],
    };
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let cached = StaticGeometry::with_art(&terrain, &art, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0, 20.0],
    };
    let geometry = build(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    assert_eq!(geometry.commands, vec![Draw::Terrain(0..6)]);
    assert_eq!(
        index.pick_cell(&camera, camera.screen([0.5, 0.5])),
        Some((6, 0))
    );
}

#[test]
fn invalid_artwork_is_rejected_before_static_geometry_is_built() {
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let stats = CacheStats::default();
    assert!(StaticGeometry::with_art(&terrain, &TerrainArt::default(), &stats).is_err());
    assert_eq!(stats.builds(), 0);
}

#[test]
fn visual_alpha_does_not_affect_selection() {
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let mut entity = Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id: 0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    };
    let visual_alpha = [None, Some(1_i64 << 31), Some(1_i64 << 30)];
    for (template_id, pending, expected) in [
        (0, false, 1.0),
        (0, true, 0.5),
        (0, false, 1.0),
        (1, false, 0.5),
        (2, true, 0.25),
        (2, false, 0.25),
    ] {
        entity.template_id = template_id;
        entity.blueprint_pending = pending;
        let frame = RenderFramePacket {
            frame: 0,
            entities: vec![entity],
            ..Default::default()
        };
        let geometry = build(
            &camera,
            &index,
            &cached,
            (&frame, &visual_alpha),
            &BTreeSet::new(),
            None,
            &[],
        );
        assert_eq!(geometry.vertices.len(), 3);
        assert!(
            geometry
                .vertices
                .iter()
                .all(|vertex| vertex.color[3] == expected)
        );
        let center = camera.screen(project_entity(&entity));
        assert_eq!(
            crate::select(&camera, &frame.entities, center, center),
            BTreeSet::from([entity.handle])
        );
    }
}

#[test]
fn static_geometry_survives_view_frame_selection_and_keeps_depth_ties() {
    let terrain = TerrainPacket {
        cells: vec![
            Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 1,
                y: 0,
                height: 2,
                blocked: false,
            },
        ],
    };
    let index = TerrainIndex::new(&terrain);
    let stats = CacheStats::default();
    let cached = StaticGeometry::new(&terrain, &stats);
    assert_eq!(cached.vertices().len(), cached.terrain_vertex_count());
    assert!(cached.texture_vertices().is_empty());
    assert_eq!(stats.builds(), 1);
    let initial = cached.vertices.clone();
    let handle = Handle(17);
    let mut frame = RenderFramePacket {
        frame: 0,
        entities: vec![Entity {
            handle,
            x: 1_i64 << 31,
            y: 1_i64 << 31,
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
        }],
        ..Default::default()
    };
    let mut camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let first = build(
        &camera,
        &index,
        &cached,
        (&frame, &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    assert!(first.vertices.iter().all(|v| v.color[3] == 0.5));
    assert_eq!(
        first.commands,
        vec![
            Draw::Terrain(0..6),
            Draw::Dynamic(0..3),
            Draw::Terrain(6..12)
        ]
    );
    camera.center = [10.0, -10.0];
    camera.zoom = 2.0;
    frame.frame += 1;
    let next = build(
        &camera,
        &index,
        &cached,
        (&frame, &[]),
        &BTreeSet::from([handle]),
        Some(([10.0, 10.0], [30.0, 30.0])),
        &[(0, 0)],
    );
    assert!(next.vertices[..24].iter().all(|v| v.color[3] == 1.0));
    assert!(next.vertices[24..27].iter().all(|v| v.color[3] == 0.5));
    assert_eq!(next.commands[0], Draw::Terrain(0..6));
    assert_eq!(next.commands[1], Draw::Dynamic(0..27));
    assert_eq!(next.commands[2], Draw::Terrain(6..12));
    assert_eq!(cached.vertices, initial);
    assert_eq!(stats.builds(), 1);
    assert_eq!(stats.uploads(), 0);
    let _rebuilt = StaticGeometry::new(&terrain, &stats);
    assert_eq!(stats.builds(), 2);
}
#[test]
fn terrain_chunks_outside_view_are_not_submitted() {
    let terrain = TerrainPacket {
        cells: (0..512)
            .map(|x| Cell {
                x,
                y: 0,
                height: 0,
                blocked: false,
            })
            .collect(),
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: project_cell(0, 0, 0),
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let result = build(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    assert_eq!(result.commands, vec![Draw::Terrain(0..128 * 6)]);
}

#[test]
fn absolute_entity_z_moves_selected_markers_and_controls_culling() {
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 7,
            blocked: false,
        }],
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let ground = Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id: 0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    };
    let mut air = ground;
    air.handle = Handle(2);
    air.z = 2_i64 << 32;
    air.layer = Layer::Air;
    let frame = RenderFramePacket {
        frame: 0,
        entities: vec![ground, air],
        ..Default::default()
    };
    let result = build(
        &camera,
        &index,
        &cached,
        (&frame, &[]),
        &BTreeSet::from([ground.handle, air.handle]),
        None,
        &[],
    );
    assert_eq!(result.vertices.len(), 54);
    for (low, high) in result.vertices[..27].iter().zip(&result.vertices[27..]) {
        assert_eq!(high.position[0], low.position[0]);
        assert!(
            (high.position[1] - (low.position[1] - 2.0 * crate::HEIGHT_STEP * 32.0 / 13.0)).abs()
                < 0.0001
        );
        assert_eq!(high.color, low.color);
    }
    // Center is beyond the culling margin only for the elevated unit.
    air.z = 20_i64 << 32;
    let clipped = build(
        &camera,
        &index,
        &cached,
        (
            &RenderFramePacket {
                frame: 0,
                entities: vec![ground, air],
                ..Default::default()
            },
            &[],
        ),
        &BTreeSet::from([ground.handle, air.handle]),
        None,
        &[],
    );
    assert_eq!(clipped.vertices.len(), 27);
    assert_eq!(clipped.vertices, result.vertices[..27]);
}

#[test]
fn mapped_sprite_skips_only_its_placeholder_and_effects_batch() {
    use crate::sprite::{SpriteFrame, SpriteInstance, SpriteScene};
    let terrain = TerrainPacket::default();
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [100.0; 2],
    };
    let entity = Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id: 0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    };
    let mut other = entity;
    other.handle = Handle(2);
    let frame = RenderFramePacket {
        entities: vec![entity, other],
        ..Default::default()
    };
    let sprites = SpriteScene {
        instances: vec![SpriteInstance {
            entity: entity.handle,
            frame: Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![4.0])),
            position: [0.0; 3],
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
    let mut result = build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    assert!(std::ptr::eq(result.sprites, &sprites));
    assert_eq!(result.vertices.len(), 3);
    assert_eq!(result.depth_range[1], 4.0);
    let triangle = [vertex([0.0, 0.0], [1.0; 4]); 3];
    result.append_effect(&triangle, 1.0);
    result.append_effect(&triangle, 2.0);
    assert_eq!(result.commands.last(), Some(&Draw::Effect(3..9)));
    assert_eq!(result.vertices[3].depth, 1.0);
    assert_eq!(result.vertices[6].depth, 2.0);

    let selected = build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &sprites),
        &BTreeSet::from([entity.handle]),
        None,
        &[],
    );
    assert_eq!(selected.commands.last(), Some(&Draw::Effect(3..27)));
    let mut layered = sprites.clone();
    let mut part = layered.instances[0].clone();
    part.primary = false;
    layered.instances.push(part);
    let selected_layered = build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &layered),
        &BTreeSet::from([entity.handle]),
        None,
        &[],
    );
    assert_eq!(selected_layered.vertices.len(), selected.vertices.len());
    assert!(
        selected.vertices[3..]
            .iter()
            .any(|vertex| vertex.depth > 1.5)
    );
    assert!(
        selected.vertices[3..]
            .iter()
            .any(|vertex| vertex.depth < 1.5)
    );
}
