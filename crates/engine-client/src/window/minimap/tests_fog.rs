// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Cell, Entity, Handle, Layer,
    fog::{FogMode, FogView},
    fx::{Cue, Pose},
};

fn view(observer: u32, cells: &[u8]) -> FogView {
    FogView {
        observer,
        allied_houses: 1,
        mode: FogMode::ShroudOnly,
        min: [0, 0],
        width: cells.len() as u32,
        height: 1,
        cells: cells.to_vec().into(),
    }
}

fn sample_map() -> Minimap {
    let mut map = Minimap::new(&TerrainPacket::default());
    map.min = [0.0, 0.0];
    map.extent = [3.0, 1.0];
    let rgba = [180, 120, 60, 255].repeat(3);
    let image = Arc::new(crate::sprite::SpriteFrame::new(
        3,
        1,
        0,
        0,
        rgba,
        vec![0.0; 3],
    ));
    map.terrain_image = Some(Arc::clone(&image));
    map.raster = terrain::Raster {
        image,
        owners: vec![1, 2, 3],
        cells: vec![[0, 0], [1, 0], [2, 0]],
    };
    map
}

#[test]
fn fog_base_is_authorized_without_the_later_mask() {
    let mut map = sample_map();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [300.0, 100.0],
    };
    let rect = [0.0, 0.0, 300.0, 100.0];
    let frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[0, 1, 2])),
        ..Default::default()
    };
    let draws = map.draws(rect, rect, [0.0; 4], &camera, &frame);
    let textures: Vec<_> = draws
        .iter()
        .filter_map(|draw| match draw {
            SidebarDraw::Texture { image, .. } => Some(image),
            _ => None,
        })
        .collect();
    assert_eq!(textures.len(), 2);
    let pixels = textures[0].rgba().as_chunks::<4>().0;
    assert_eq!(pixels[0], [0, 0, 0, 255]);
    assert_eq!(pixels[1][3], 255);
    assert!(
        (0..3).all(|channel| pixels[1][channel] > 0 && pixels[1][channel] < pixels[2][channel])
    );
    assert_eq!(pixels[2], [180, 120, 60, 255]);
    assert_eq!(
        textures[1].rgba().as_chunks::<4>().0[1][3],
        0,
        "the later mask must not dim the base twice"
    );
}

#[test]
fn same_texel_last_writer_owns_visibility_and_mask_is_cached() {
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
                y: 1,
                height: 2,
                blocked: false,
            },
        ],
    };
    let mut map = Minimap::new(&terrain);
    let overlap = map
        .raster
        .owners
        .iter()
        .position(|owner| *owner == 2)
        .unwrap();
    let view = FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 2,
        height: 2,
        cells: vec![2, 0, 0, 0].into(),
    };
    let first = map.fog_mask(&view);
    assert_eq!(
        first.rgba().as_chunks::<4>().0[overlap][3],
        255,
        "hidden last writer must not expose its terrain"
    );
    assert!(Arc::ptr_eq(&first, &map.fog_mask(&view.clone())));
    let visible = FogView {
        cells: vec![0, 0, 0, 2].into(),
        ..view
    };
    assert_eq!(
        map.fog_mask(&visible).rgba().as_chunks::<4>().0[overlap][3],
        0
    );

    // Textured terrain can overlap at elevated cells as well. Its final
    // colour and visibility must both belong to the same last writer.
    let tile = || engine_render_proto::terrain_art::TileImage {
        indices: None,
        ramp: None,
        width: 1,
        height: 1,
        offset_x: 0,
        offset_y: 0,
        rgba: vec![0; 4],
        depth: vec![0],
    };
    let art = engine_render_proto::terrain_art::TerrainArt {
        palette: None,
        cells: vec![0, 1],
        tiles: vec![tile(), tile()],
    };
    map.raster = terrain::texture(
        &terrain,
        &art,
        &[[[200, 0, 0]; 2], [[0, 0, 200]; 2]],
        [-30.0, -30.0],
        [60.0, 60.0],
    )
    .unwrap();
    map.fog_mask = None;
    let overlap = map
        .raster
        .owners
        .iter()
        .position(|owner| *owner == 2)
        .unwrap();
    assert_eq!(
        map.raster.image.rgba().as_chunks::<4>().0[overlap],
        [0, 0, 100, 255]
    );
    let hidden = FogView {
        cells: vec![2, 0, 0, 0].into(),
        ..visible
    };
    assert_eq!(
        map.fog_mask(&hidden).rgba().as_chunks::<4>().0[overlap][3],
        255
    );
}

#[test]
fn visible_emissions_choose_history_and_radar_without_leaking_hidden_coordinates() {
    use crate::window::{controls::EventHistory, display::collect_events};
    use std::time::Instant;
    let base = engine_schema::compile_ini("rules", "[Entity:Hit]\n@PublicBinding=yes\n").unwrap();
    let fire = base.symbols.template("Hit").unwrap().0;
    let frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[2, 1, 0])),
        frame: 3,
        ..Default::default()
    };
    let cues = [0, 1, 2].map(|x| Cue {
        frame: 3,
        sequence: 0,
        kind: CueKind::Emitted {
            template: fire,
            entity: Handle(17),
            pose: Pose {
                position: Point {
                    x: x << 32,
                    y: 0,
                    z: 0,
                },
                surface_id: 0,
                layer: Layer::Ground,
            },
        },
    });
    for (keys, remember, pulse) in [
        ("LocateEvent=Hit", true, false),
        ("RadarEvent=Hit", false, true),
        ("LocateEvent=Hit\nRadarEvent=Hit", true, true),
        ("Name.Hit=Explosion", false, false),
    ] {
        let text = format!("[TacticalFeedback]\n{keys}\n");
        let config = VisualConfig::compile("hud", &text, &base.rules, &base.symbols).unwrap();
        let style = config.tactical.as_ref();
        let mut history = EventHistory::default();
        let filtered = collect_events(
            &mut history,
            &frame,
            &frame,
            &base.rules,
            style,
            None,
            &cues,
        );
        let mut map = sample_map();
        map.observe_events(frame.frame, &filtered, &frame, style);
        assert_eq!(map.pulses.len(), usize::from(pulse));
        assert_eq!(filtered.len(), usize::from(pulse));
        assert_eq!(history.cycle(Instant::now()), remember.then_some([0., 0.]));
        let mut changed = frame.clone();
        changed.observer = Some(1);
        assert!(
            collect_events(
                &mut history,
                &frame,
                &changed,
                &base.rules,
                style,
                None,
                &cues
            )
            .is_empty()
        );
        assert!(history.cycle(Instant::now()).is_none());
        let mut offline = frame.clone();
        offline.radar_enabled = false;
        let filtered = collect_events(
            &mut history,
            &frame,
            &offline,
            &base.rules,
            style,
            None,
            &cues,
        );
        map.observe_events(frame.frame, &filtered, &offline, style);
        assert!(map.pulses.is_empty());
        assert_eq!(history.cycle(Instant::now()).is_some(), remember);
    }
}

#[test]
fn offline_and_observer_changes_clear_pulses_and_hide_live_dots() {
    let mut map = sample_map();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [300.0, 100.0],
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
    let mut frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[2, 1, 0])),
        entities: vec![entity],
        frame: 1,
        ..Default::default()
    };
    let pulse = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::BlueprintPlaced {
            factory: None,
            entity: Handle(1),
            template: 0,
            pose: Pose {
                position: Point { x: 0, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            },
        },
    };
    map.observe(
        &CueFrame {
            frame: 1,
            cues: vec![pulse],
            ..Default::default()
        },
        &frame,
        None,
    );
    assert_eq!(map.pulses.len(), 1);
    frame.fog = Some(view(0, &[1, 1, 0]));
    let hidden_pulse = map.draws(
        [0.0, 0.0, 300.0, 100.0],
        [0.0, 0.0, 300.0, 100.0],
        [0.0; 4],
        &camera,
        &frame,
    );
    assert!(
        !hidden_pulse.iter().any(
            |draw| matches!(draw, SidebarDraw::Rect {color,..} if *color == [1.0,0.75,0.1,1.0])
        )
    );
    frame.radar_enabled = false;
    let rect = [0.0, 0.0, 300.0, 100.0];
    let offline = map.draws(rect, rect, [0.0; 4], &camera, &frame);
    assert_eq!(offline.len(), 1);
    assert!(map.pulses.is_empty());
    map.observe(
        &CueFrame {
            frame: 2,
            cues: vec![pulse],
            ..Default::default()
        },
        &frame,
        None,
    );
    assert!(map.pulses.is_empty());
    frame.radar_enabled = true;
    frame.observer = Some(1);
    frame.fog = Some(view(1, &[1, 1, 0]));
    map.observe(
        &CueFrame {
            frame: 3,
            ..Default::default()
        },
        &frame,
        None,
    );
    assert!(map.pulses.is_empty());
    let draws = map.draws(rect, rect, [0.0; 4], &camera, &frame);
    assert!(!draws.iter().any(
        |draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == map.house_colors[0])
    ));
    frame.fog = Some(view(0, &[2, 2, 2]));
    let mismatched = map.draws(rect, rect, [0.0; 4], &camera, &frame);
    assert!(
        matches!(mismatched.as_slice(), [SidebarDraw::Rect { color, .. }] if *color == [0.0,0.0,0.0,1.0])
    );
}

#[test]
fn fog_budget_exhaustion_is_black_and_offline_reserves_only_one_quad() {
    use crate::ui_canvas::budget::HudBudget;
    let mut map = sample_map();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [300.0, 100.0],
    };
    let mut frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[0, 1, 2])),
        ..Default::default()
    };
    let rect = [0.0, 0.0, 300.0, 100.0];
    let mut budget = HudBudget::new(1);
    let rects = || MinimapRects {
        outer: rect,
        content: rect,
        tactical: [0.0; 4],
    };
    let fallback = map.draws_budgeted(rects(), &camera, &frame, &mut budget, None);
    assert!(
        matches!(fallback.as_slice(), [SidebarDraw::Rect {color,..}] if *color == [0.0,0.0,0.0,1.0])
    );
    assert!(map.fog_mask.is_none());
    frame.entities = vec![
        Entity {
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
            teleport_seq: None
        };
        20_000
    ];
    let mut budget = HudBudget::new(10);
    let fallback = map.draws_budgeted(rects(), &camera, &frame, &mut budget, None);
    assert!(
        matches!(fallback.as_slice(), [SidebarDraw::Rect {color,..}] if *color == [0.0,0.0,0.0,1.0])
    );
    assert!(map.fog_mask.is_none());
    frame.radar_enabled = false;
    let mut budget = HudBudget::new(2);
    assert_eq!(
        map.draws_budgeted(rects(), &camera, &frame, &mut budget, None)
            .len(),
        1
    );
    assert_eq!(budget.remaining(), 1);
    assert!(map.fog_mask.is_none());
}

#[test]
fn visible_enemy_building_becomes_only_a_fog_memory_dot() {
    use crate::window::visuals::{SceneVisuals, runtime_tests::Practice};
    let compiled = engine_schema::compile_ini(
        "rules",
        "[Entity:Building]\nFootprint=Offset(0,0),Offset(7,0)\n",
    )
    .unwrap();
    let config = VisualConfig::compile("visuals", "[Visual:Building]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nDepthMode=Building\n", &compiled.rules, &compiled.symbols).unwrap();
    let entity = Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(1),
        template_id: compiled.symbols.template("Building").unwrap().0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    };
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[2, 0, 0])),
        entities: vec![entity],
        frame: 1,
        ..Default::default()
    };
    scene.update(&frame, &[], &[]).unwrap();
    frame.frame = 2;
    frame.entities.clear();
    frame.fog = Some(view(0, &[1, 0, 0]));
    scene.update(&frame, &[], &[]).unwrap();
    assert_eq!(scene.remembered_buildings().count(), 1);
    let mut map = sample_map();
    let rect = [0.0, 0.0, 300.0, 100.0];
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [300.0, 100.0],
    };
    let draws = map.draws_with_memory(rect, rect, [0.0; 4], &camera, &frame, Some(&scene));
    let mut dim = map.house_colors[1];
    for channel in &mut dim[..3] {
        *channel *= 0.5;
    }
    assert!(
        draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Rect {color,..} if *color == dim))
    );
    frame.fog = Some(view(0, &[0, 0, 0]));
    let hidden = map.draws_with_memory(rect, rect, [0.0; 4], &camera, &frame, Some(&scene));
    assert!(
        !hidden.iter().any(
            |draw| matches!(draw, SidebarDraw::Rect {color,..} if *color == map.house_colors[1])
        )
    );
    frame.radar_enabled = false;
    assert_eq!(
        map.draws_with_memory(rect, rect, [0.0; 4], &camera, &frame, Some(&scene))
            .len(),
        1
    );
}

#[test]
fn configured_offline_color_resets_on_reload() {
    let compiled = engine_schema::compile_ini("rules", "").unwrap();
    let mut map = sample_map();
    let configured = VisualConfig::compile(
        "visuals",
        "[FogOfWar]\nRadarOfflineColor=824020\n",
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    map.set_house_colors(Some(&configured));
    let changed = map.offline_color;
    map.set_house_colors(None);
    assert_ne!(changed, map.offline_color);
    let c = |value: f32| {
        if value <= 0.003_130_8 {
            value * 12.92
        } else {
            1.055 * value.powf(1.0 / 2.4) - 0.055
        }
    };
    assert!((c(map.offline_color[0]) * 255.0 - 16.0).abs() < 0.1);
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_minimap_fog_and_offline_gpu_pixels() {
    use crate::{
        geometry::{CacheStats, Geometry, StaticGeometry},
        gpu::render_offscreen,
        sidebar_render::append_sidebar,
        sprite::SpriteScene,
    };
    let mut map = sample_map();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [300.0, 100.0],
    };
    let rect = [0.0, 0.0, 300.0, 100.0];
    let mut frame = RenderFramePacket {
        observer: Some(0),
        fog: Some(view(0, &[0, 1, 2])),
        ..Default::default()
    };
    let scene = SpriteScene::default();
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let render = |draws: Vec<SidebarDraw>| {
        let mut geometry = Geometry::empty(&scene);
        append_sidebar(&mut geometry, &camera, &draws);
        pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap()
    };
    let mut draws = map.draws(rect, rect, [0.0; 4], &camera, &frame);
    assert!(matches!(draws.pop(), Some(SidebarDraw::Texture { .. })));
    // Simulate the renderer declining the later mask material.
    let pixels = render(draws);
    fn sample(pixels: &[u8], x: usize) -> &[u8] {
        &pixels[(50 * 300 + x) * 4..(50 * 300 + x) * 4 + 4]
    }
    assert_eq!(sample(&pixels, 50), [0, 0, 0, 255]);
    let dim = sample(&pixels, 150);
    let bright = sample(&pixels, 250);
    assert!(dim[0] > 0 && dim[0] < bright[0]);
    frame.radar_enabled = false;
    let offline = render(map.draws(rect, rect, [0.0; 4], &camera, &frame));
    for x in [50, 150, 250] {
        assert!(
            sample(&offline, x)
                .iter()
                .zip([16, 24, 32, 255])
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
    }
}
