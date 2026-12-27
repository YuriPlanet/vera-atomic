// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    SceneVisuals, append_meters_excluding,
    runtime_tests::{Practice, entity, packet},
    select_visible_excluding,
};
use crate::{
    Camera, geometry::build_with_sprites_and_hidden, terrain::TerrainIndex, visuals::VisualConfig,
    window::minimap::Minimap,
};
use engine_render_proto::{
    Cell, Gauge, Handle, RenderFramePacket, TerrainPacket,
    fog::{FogMode, FogView},
};
use engine_schema::{RuleSources, compile_ini, compile_layers};
use engine_sim::EntityId;
use std::{collections::BTreeSet, path::Path};

fn flat_terrain(width: i32, height: i32) -> (TerrainPacket, TerrainIndex) {
    let mut cells = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            cells.push(Cell {
                x,
                y,
                height: 0,
                blocked: false,
            });
        }
    }
    let packet = TerrainPacket { cells };
    let index = TerrainIndex::new(&packet);
    (packet, index)
}

#[test]
fn skirmish_pack_hides_pending_buildings() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile(
        "skirmish-pack/visuals.ini",
        &text,
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    use crate::sidebar::SidebarDraw;
    let style = config.tactical.as_ref().unwrap();
    assert_eq!(style.preview_opacity, 25);
    assert!(style.preview_last_build);
    assert_eq!(
        (style.tip_opacity, style.tip_blur, style.tip_width),
        (40, 80, 0)
    );
    assert!(
        style
            .placement
            .as_ref()
            .unwrap()
            .iter()
            .all(|art| art.opacity == 64)
    );
    for (good, bad) in [
        ("PreviewOpacity=25", "PreviewOpacity=101"),
        ("PreviewFrame=LastBuild", "PreviewFrame=Missing"),
    ] {
        let bad_ini = text.replacen(good, bad, 1);
        assert!(
            VisualConfig::compile("bad", &bad_ini, &compiled.rules, &compiled.symbols).is_err(),
            "{bad}"
        );
    }
    let mut draws = Vec::new();
    crate::window::controls::tactical::append_tip_lines(
        style,
        &mut draws,
        [101., 127.],
        ["building title 技术前置", "Cost $500", "Power -50"],
        [0., 0., 112., 130.],
    );
    let SidebarDraw::Backdrop { rect, sigma: 80 } = draws[0] else {
        panic!("missing local tooltip blur")
    };
    assert!(rect[0] >= 1. && rect[1] >= 1. && rect[2] <= 111. && rect[3] <= 129.);
    assert!(matches!(draws[1],SidebarDraw::Rect{color,..} if (color[3]-0.4).abs()<0.001));
    let labels = draws
        .iter()
        .filter_map(|d| match d {
            SidebarDraw::ClippedText { clip, text, .. } => {
                assert_eq!(*clip, rect);
                Some(text.as_str())
            }
            _ => None,
        })
        .step_by(2)
        .collect::<Vec<_>>();
    assert!(labels.len() > 3);
    assert_eq!(
        labels.concat().replace(' ', ""),
        "buildingtitle技术前置Cost$500Power-50"
    );
    for name in [
        "GAPOWR", "NAPOWR", "GAREFN", "NAREFN", "GAPILE", "NAHAND", "GAWEAP", "NAWEAP", "GAAIRC",
        "NARADR", "GAPILL", "NALASR", "GAWALL", "NAWALL", "ATESLA", "TESLA", "GATECH", "GAGAP",
        "AMRADR", "GADEPT", "NADEPT", "NATECH", "NANRCT",
    ] {
        let template = compiled.symbols.template(name).unwrap().0;
        assert!(
            config.hides_pending_blueprint(template),
            "expected {name} to have PendingBlueprint=Hide"
        );
    }
}

#[test]
fn pending_blueprint_hide_omits_sprites_fallback_picking_and_minimap() {
    let compiled = compile_ini("rules", "[Entity:Powr]\n").unwrap();
    let id = compiled.symbols.template("Powr").unwrap().0;
    let ini = "[Visual:Powr]\nPendingBlueprint=Hide\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let config = VisualConfig::compile("visuals", ini, &compiled.rules, &compiled.symbols).unwrap();
    let alpha = config.marker_alphas();
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();

    let mut pending = entity(1, id, 4, 4);
    pending.blueprint_pending = true;
    let pending_frame = packet(1, &[pending]);
    scene.update(&pending_frame, &[], &[]).unwrap();

    assert!(scene.sprites.instances.is_empty());
    assert!(scene.hidden_entities().contains(&pending.handle));

    let (terrain_packet, terrain_index) = flat_terrain(10, 10);
    let terrain_geo = crate::geometry::StaticGeometry::new(
        &terrain_packet,
        &crate::geometry::CacheStats::default(),
    );
    let camera = Camera {
        center: [4.5, 4.5],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let hidden_geo = build_with_sprites_and_hidden(
        &camera,
        &terrain_index,
        &terrain_geo,
        (
            &pending_frame,
            &alpha,
            &scene.sprites,
            scene.hidden_entities(),
        ),
        &BTreeSet::new(),
        None,
        &[],
    );
    let baseline_geo = build_with_sprites_and_hidden(
        &camera,
        &terrain_index,
        &terrain_geo,
        (&packet(1, &[]), &alpha, &scene.sprites, &BTreeSet::new()),
        &BTreeSet::new(),
        None,
        &[],
    );
    assert_eq!(hidden_geo.vertices.len(), baseline_geo.vertices.len());

    let cursor = camera.screen(crate::project_entity(&pending));
    assert!(
        select_visible_excluding(
            &camera,
            &terrain_index,
            &pending_frame.entities,
            &scene.sprites,
            scene.hidden_entities(),
            cursor,
            cursor,
        )
        .is_empty()
    );
    assert!(
        select_visible_excluding(
            &camera,
            &terrain_index,
            &pending_frame.entities,
            &scene.sprites,
            scene.hidden_entities(),
            [0.0, 0.0],
            [800.0, 600.0],
        )
        .is_empty()
    );

    let mut minimap = Minimap::new(&terrain_packet);
    let rect = [0.0, 0.0, 100.0, 100.0];
    let tactical = [0.0, 0.0, 800.0, 600.0];
    let mut visible_fog = pending_frame.clone();
    visible_fog.observer = Some(0);
    visible_fog.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudOnly,
        min: [0, 0],
        width: 10,
        height: 10,
        cells: vec![2; 100].into(),
    });
    let pending_draws = minimap.draws(rect, rect, tactical, &camera, &visible_fog);
    let mut empty_fog = visible_fog.clone();
    empty_fog.entities.clear();
    let empty_draws = minimap.draws(rect, rect, tactical, &camera, &empty_fog);
    assert_eq!(pending_draws.len(), empty_draws.len());

    let mut placed = pending;
    placed.blueprint_pending = false;
    let placed_frame = packet(2, &[placed]);
    scene.update(&placed_frame, &[], &[]).unwrap();
    assert!(!scene.sprites.instances.is_empty());
    assert!(scene.hidden_entities().is_empty());
}

#[test]
fn append_blueprint_preview_draws_translucent_non_pickable_valid_and_invalid_ghost() {
    let compiled = compile_ini("rules", "[Entity:Powr]\n").unwrap();
    let id = compiled.symbols.template("Powr").unwrap().0;
    let ini = "[Visual:Powr]\nPendingBlueprint=Hide\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let config = VisualConfig::compile("visuals", ini, &compiled.rules, &compiled.symbols).unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();

    let mut pending = entity(1, id, 1, 1);
    pending.blueprint_pending = true;
    let frame = RenderFramePacket {
        frame: 1,
        entities: vec![pending],
        ..Default::default()
    };
    let (_, terrain_index) = flat_terrain(10, 10);
    let preview_id = EntityId::from_wire(pending.handle.0).unwrap();

    let mut sprites = crate::sprite::SpriteScene::default();
    assert!(
        scene
            .append_blueprint_preview(
                &mut sprites,
                &frame,
                &terrain_index,
                preview_id,
                (4, 5),
                true
            )
            .unwrap()
    );
    assert_eq!(sprites.instances.len(), 1);
    let ghost = &sprites.instances[0];
    assert_eq!(ghost.entity, Handle(u64::MAX));
    assert_eq!(ghost.position, [4.5, 5.5, 0.0]);
    assert_eq!(ghost.opacity, 0.5);
    assert_eq!(ghost.tint, [1.0, 1.0, 1.0]);
    assert!(!ghost.primary);
    assert!(!ghost.pickable);
    assert!(ghost.pick_through);
    assert!(ghost.ignore_fog);
    assert!(ghost.transparent());

    assert!(
        scene
            .append_blueprint_preview(
                &mut sprites,
                &frame,
                &terrain_index,
                preview_id,
                (6, 7),
                false,
            )
            .unwrap()
    );
    assert_eq!(sprites.instances.len(), 2);
    assert_eq!(sprites.instances[1].tint, [1.0, 0.35, 0.35]);

    let missing_id = EntityId::from_wire(99).unwrap();
    assert!(
        !scene
            .append_blueprint_preview(
                &mut sprites,
                &frame,
                &terrain_index,
                missing_id,
                (2, 2),
                true
            )
            .unwrap()
    );
    assert_eq!(sprites.instances.len(), 2);
}

#[test]
fn pending_blueprint_show_default_keeps_half_alpha_rendering() {
    let compiled = compile_ini("rules", "[Entity:Powr]\n").unwrap();
    let id = compiled.symbols.template("Powr").unwrap().0;
    let ini = "[Visual:Powr]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let config = VisualConfig::compile("visuals", ini, &compiled.rules, &compiled.symbols).unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();

    let mut pending = entity(1, id, 2, 2);
    pending.blueprint_pending = true;
    scene.update(&packet(1, &[pending]), &[], &[]).unwrap();
    assert!(scene.hidden_entities().is_empty());
    assert_eq!(scene.sprites.instances.len(), 1);
    assert_eq!(scene.sprites.instances[0].opacity, 0.5);
}

#[test]
fn append_meters_excluding_skips_hidden_blueprint_even_when_sprites_empty() {
    let (terrain_packet, terrain_index) = flat_terrain(8, 8);
    let terrain_geo = crate::geometry::StaticGeometry::new(
        &terrain_packet,
        &crate::geometry::CacheStats::default(),
    );
    let camera = Camera {
        center: [2.5, 2.5],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let mut pending = entity(7, 0, 2, 2);
    pending.blueprint_pending = true;
    pending.health = Some(Gauge {
        current: 50,
        maximum: 100,
    });
    let frame = packet(1, &[pending]);
    let empty_sprites = crate::sprite::SpriteScene::default();
    let hidden = BTreeSet::from([pending.handle]);

    let mut hidden_draws = crate::geometry::build(
        &camera,
        &terrain_index,
        &terrain_geo,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    let baseline_verts = hidden_draws.vertices.len();
    let drawn_hidden = append_meters_excluding(
        &mut hidden_draws,
        &camera,
        &frame,
        &empty_sprites,
        (&hidden, None),
        &[],
        (&BTreeSet::new(), None, None),
    );
    assert_eq!(drawn_hidden, 0);
    assert_eq!(hidden_draws.vertices.len(), baseline_verts);

    let mut shown_draws = crate::geometry::build(
        &camera,
        &terrain_index,
        &terrain_geo,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    let drawn_shown = append_meters_excluding(
        &mut shown_draws,
        &camera,
        &frame,
        &empty_sprites,
        (&BTreeSet::new(), None),
        &[],
        (&BTreeSet::new(), None, None),
    );
    assert_eq!(drawn_shown, 1);
    assert!(shown_draws.vertices.len() > baseline_verts);
}

#[test]
fn blueprint_preview_sets_ignore_fog_and_uses_elevated_terrain_height() {
    let compiled = compile_ini("rules", "[Entity:Powr]\n").unwrap();
    let id = compiled.symbols.template("Powr").unwrap().0;
    let ini = "[Visual:Powr]\nPendingBlueprint=Hide\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let config = VisualConfig::compile("visuals", ini, &compiled.rules, &compiled.symbols).unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();

    let mut cells = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            cells.push(Cell {
                x,
                y,
                height: if (x, y) == (4, 5) { 3 } else { 0 },
                blocked: false,
            });
        }
    }
    let terrain_index = TerrainIndex::new(&TerrainPacket { cells });

    let mut pending = entity(1, id, 1, 1);
    pending.blueprint_pending = true;
    let frame = RenderFramePacket {
        frame: 1,
        entities: vec![pending],
        ..Default::default()
    };
    let preview_id = EntityId::from_wire(pending.handle.0).unwrap();

    let mut sprites = crate::sprite::SpriteScene::default();
    assert!(
        scene
            .append_blueprint_preview(
                &mut sprites,
                &frame,
                &terrain_index,
                preview_id,
                (4, 5),
                true
            )
            .unwrap()
    );
    let ghost = &sprites.instances[0];
    assert_eq!(ghost.position, [4.5, 5.5, 3.0 * (13.0 / 32.0)]);
    assert!(ghost.ignore_fog);
    assert_eq!(ghost.entity, Handle(u64::MAX));
}
