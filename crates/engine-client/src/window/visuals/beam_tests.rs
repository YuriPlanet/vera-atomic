// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    Camera,
    geometry::{self, CacheStats, FogRender, StaticGeometry},
    gpu::TestRenderer,
    sprite::SpriteScene,
};
use engine_render_proto::{
    Cell, RenderFramePacket, TerrainPacket,
    fog::{FogMode, FogView},
};
use std::collections::BTreeSet;

#[path = "beam_capacity_tests.rs"]
mod capacity;

fn style(kind: BeamKind) -> BeamStyle {
    BeamStyle {
        solid: false,
        marker: 0,
        target_tint: None,
        drift: 0,
        lift: 0,
        end_opacity: 100,
        edge_opacity: 0,
        contact: [0; 16],
        target_height: 0,
        target_muzzle: None,
        supported_width: None,
        follow: false,
        house_color: false,
        tapered: false,
        cycles: 3,
        tint: 0,
        kind,
        color: [255, 0, 0],
        core: [255, 255, 255],
        spread: [0; 3],
        strands: 3,
        spacing: 64,
        wavelength: 180,
        displacement: 23,
        coupling: 102,
        fork: [255, 0, 0],
        delay: 0,
        fade: true,
        alternate: None,
        ticks: 12,
        width: 3,
        segments: 8,
        amplitude: 0,
        ground_radius: 1,
        ground_ticks: 30,
        ground_color: [0, 255, 0],
        ground_opacity: 50,
    }
}

#[test]
fn radiation_first_frame_is_a_straight_half_bright_mono_pulse() {
    let sprites = SpriteScene::default();
    let mut g = Geometry::empty(&sprites);
    let mut pulse = style(BeamKind::Radiation);
    pulse.amplitude = 40;
    pulse.color = [0, 255, 0];
    pulse.core = pulse.color;
    pulse.ticks = 15;
    draw(&mut g, [0.; 3], [4., 0., 0.], pulse, 23, 0, 1.);
    assert!(!g.vertices.is_empty());
    for v in &g.vertices {
        assert_eq!(v.color, [0., 0.5, 0., 1.]);
    }
}

#[test]
fn midpoint_paths_are_seeded_bounded_and_end_at_target() {
    let a = midpoint_offsets(8, 10.0, 7);
    assert_eq!(a, midpoint_offsets(8, 10.0, 7));
    assert_ne!(a, midpoint_offsets(8, 10.0, 8));
    assert_eq!((a[0], a[8]), (0.0, 0.0));
    assert!(a.iter().all(|v| v.abs() <= 20.0));
    assert!(polyline([0.0; 3], [0.0; 3], style(BeamKind::Electric), 1, 0, 0).is_empty());
}

#[test]
fn electric_strands_and_laser_lifetime_change_geometry() {
    let sprites = SpriteScene::default();
    let mut single = Geometry::empty(&sprites);
    let mut triple = Geometry::empty(&sprites);
    let mut electric = style(BeamKind::Electric);
    electric.amplitude = 8;
    electric.strands = 1;
    draw(&mut single, [0.0; 3], [3.0, 0.0, 0.0], electric, 2, 0, 1.0);
    electric.strands = 3;
    draw(&mut triple, [0.0; 3], [3.0, 0.0, 0.0], electric, 2, 0, 1.0);
    assert_eq!(triple.vertices.len(), single.vertices.len() * 3);
    let laser = style(BeamKind::Laser);
    let mut fresh = Geometry::empty(&sprites);
    let mut faded = Geometry::empty(&sprites);
    draw(&mut fresh, [0.0; 3], [3.0, 3.0, 0.0], laser, 2, 0, 1.0);
    draw(&mut faded, [0.0; 3], [3.0, 3.0, 0.0], laser, 2, 0, 0.25);
    let spread = |geometry: &Geometry<'_>| {
        geometry
            .vertices
            .iter()
            .map(|v| v.position[0].abs())
            .fold(0.0_f32, f32::max)
    };
    assert!(spread(&fresh) > spread(&faded));
    assert!(
        fresh
            .vertices
            .iter()
            .any(|v| v.color[..3] == [1.0, 1.0, 1.0])
    );
    assert!(
        fresh
            .vertices
            .iter()
            .any(|v| v.color[..3] == [1.0, 0.0, 0.0])
    );
}

#[test]
fn maximum_ini_beam_load_respects_shared_frame_budget_and_preserves_hud() {
    use crate::visuals::VisualConfig;
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Tank]\n").unwrap();
    let ini = "[BeamVisual:Storm]\nKind=Electric\nStrands=8\nSpacingLeptons=8\nWidth=16\nDisplacement=128\n";
    let config = VisualConfig::compile("visuals.ini", ini, &rules.rules, &rules.symbols).unwrap();
    let style = config.beam_styles["storm"];
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [1600.0, 900.0],
    };
    let sprites = SpriteScene::default();
    let mut geometry = Geometry::empty(&sprites);
    geometry.audit_effects(&camera);
    for seed in 0..2048 {
        draw_in_view(
            &mut geometry,
            &camera,
            ([0.0; 3], [4.0, 0.0, 0.0]),
            style,
            seed,
            0,
            1.0,
        );
    }
    assert_eq!(
        geometry.world_effect_vertices,
        crate::geometry::MAX_WORLD_EFFECT_VERTICES
    );
    assert_eq!(
        geometry.vertices.len(),
        crate::geometry::MAX_WORLD_EFFECT_VERTICES
    );
    assert_eq!(geometry.fog_markers.len(), geometry.vertices.len());
    let last = geometry.vertices.len();
    let (batches, beams) = geometry.effect_refusals();
    assert_eq!(batches, 0);
    assert!((1..=2048).contains(&beams));
    let vertex = Vertex {
        position: [0.0; 2],
        color: [1.0; 4],
        depth: 0.0,
    };
    geometry.append_world_surface_effect(&[vertex; 6], &[[0.0; 2]; 6]);
    assert_eq!(geometry.vertices.len(), last);
    assert_eq!(geometry.effect_refusals(), (1, beams));
    geometry.append_overlay(&[vertex; 3]);
    assert_eq!(
        geometry.vertices.len(),
        last + 3,
        "HUD must not share the effect quota"
    );
    assert_eq!(
        Geometry::empty(&sprites).world_effect_remaining(),
        crate::geometry::MAX_WORLD_EFFECT_VERTICES
    );
}

#[test]
fn offscreen_beams_and_stains_do_not_exhaust_visible_work() {
    let sprites = SpriteScene::default();
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [100.0; 2],
    };
    let mut geometry = Geometry::empty(&sprites);
    let electric = style(BeamKind::Electric);
    for seed in 0..2048 {
        draw_in_view(
            &mut geometry,
            &camera,
            ([100.0, 0.0, 0.0], [101.0, 0.0, 0.0]),
            electric,
            seed,
            0,
            1.0,
        );
    }
    assert!(geometry.vertices.is_empty());
    let moved_camera = Camera {
        center: project(100.5, 0.0, 0.0),
        ..camera
    };
    draw_in_view(
        &mut geometry,
        &moved_camera,
        ([100.0, 0.0, 0.0], [101.0, 0.0, 0.0]),
        electric,
        0,
        0,
        1.0,
    );
    assert!(!geometry.vertices.is_empty());
    let terrain = TerrainIndex::new(&TerrainPacket {
        cells: [0, 100]
            .into_iter()
            .map(|x| Cell {
                x,
                y: 0,
                height: 0,
                blocked: false,
            })
            .collect(),
    });
    let mut geometry = Geometry::empty(&sprites);
    let mut visited = 0;
    for _ in 0..1100 {
        ground(
            &mut geometry,
            &camera,
            &terrain,
            (100, 0),
            style(BeamKind::Radiation),
            1.0,
            &mut visited,
        );
    }
    assert_eq!(visited, 0);
    ground(
        &mut geometry,
        &camera,
        &terrain,
        (0, 0),
        style(BeamKind::Radiation),
        1.0,
        &mut visited,
    );
    assert_eq!(visited, 1);
    assert!(!geometry.vertices.is_empty());
}

#[test]
fn weapon_cue_creates_configured_beam_and_independent_ground_lifetime() {
    use super::super::{
        SceneVisuals,
        runtime_tests::{Practice, packet},
    };
    use crate::visuals::VisualConfig;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::{
        Handle, Layer,
        fx::{Cue, CueKind, Point, Pose},
    };
    let rules =
        engine_schema::compile_ini("rules.ini", "[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n")
            .unwrap();
    let ini = "[BeamVisual:Ray]\nKind=Radiation\nTicks=2\nGroundRadius=1\nGroundTicks=5\n[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFireEffect.Gun=Ray\n";
    let config = VisualConfig::compile("visuals.ini", ini, &rules.rules, &rules.symbols).unwrap();
    let cell = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(vec![
        (CellCoord { x: 0, y: 0 }, cell),
        (CellCoord { x: 1, y: 0 }, cell),
    ])
    .unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, map.bounds()).unwrap();
    let template = rules.symbols.template("Tank").unwrap().0;
    let ability = rules
        .symbols
        .iter()
        .find(|s| s.name == "Gun" && s.kind == engine_schema::RuleKind::Ability)
        .unwrap()
        .id;
    let pose = |x| Pose {
        position: Point { x, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let cue = Cue {
        frame: 1,
        sequence: 4,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: Handle(1),
            source_template: template,
            ability,
            source_pose: pose(0),
            facing: 0,
            target: None,
            aim: pose(1_i64 << 32),
        },
    };
    scene.update(&packet(1, &[]), &[cue], &[]).unwrap();
    assert!(scene.effects().iter().any(|effect| matches!(
        effect.shape,
        super::super::effects::Shape::StyledBeam { .. }
    )));
    assert!(scene.effects().iter().any(|effect| matches!(
        effect.shape,
        super::super::effects::Shape::GroundTint { .. }
    )));
    scene.update(&packet(3, &[]), &[], &[]).unwrap();
    assert!(!scene.effects().iter().any(|effect| matches!(
        effect.shape,
        super::super::effects::Shape::StyledBeam { .. }
    )));
    assert!(scene.effects().iter().any(|effect| matches!(
        effect.shape,
        super::super::effects::Shape::GroundTint { .. }
    )));
    scene.update(&packet(6, &[]), &[], &[]).unwrap();
    assert!(scene.effects().is_empty());
    let ini =
        "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFireBeam.Gun=yes\n";
    let config = VisualConfig::compile("visuals.ini", ini, &rules.rules, &rules.symbols).unwrap();
    let mut legacy_scene = SceneVisuals::load(config, &Practice, map.bounds()).unwrap();
    legacy_scene.update(&packet(1, &[]), &[cue], &[]).unwrap();
    assert!(
        legacy_scene
            .effects()
            .iter()
            .any(|effect| matches!(effect.shape, super::super::effects::Shape::Beam { .. }))
    );
}

#[test]
fn old_beams_and_ground_tints_clear_on_observer_change_or_rewind() {
    use super::super::{
        SceneVisuals,
        runtime_tests::{Practice, packet},
    };
    use crate::visuals::VisualConfig;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::{
        Handle, Layer,
        fx::{Cue, CueKind, Point, Pose},
    };
    let rules =
        engine_schema::compile_ini("rules.ini", "[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n")
            .unwrap();
    let ini = "[BeamVisual:Ray]\nKind=Radiation\nTicks=20\nGroundRadius=1\nGroundTicks=3600\n[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFireEffect.Gun=Ray\n";
    let config = VisualConfig::compile("visuals.ini", ini, &rules.rules, &rules.symbols).unwrap();
    let cell = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(vec![
        (CellCoord { x: 0, y: 0 }, cell),
        (CellCoord { x: 1, y: 0 }, cell),
    ])
    .unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, map.bounds()).unwrap();
    let template = rules.symbols.template("Tank").unwrap().0;
    let ability = rules
        .symbols
        .iter()
        .find(|s| s.name == "Gun" && s.kind == engine_schema::RuleKind::Ability)
        .unwrap()
        .id;
    let pose = |x| Pose {
        position: Point { x, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let mut cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: Handle(1),
            source_template: template,
            ability,
            source_pose: pose(0),
            facing: 0,
            target: None,
            aim: pose(1_i64 << 32),
        },
    };
    let observation = |number, observer| {
        let mut frame = packet(number, &[]);
        frame.observer = Some(observer);
        frame.fog = Some(FogView {
            observer,
            allied_houses: 1 << observer,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 2,
            height: 1,
            cells: vec![2, 2].into(),
        });
        frame
    };
    scene.update(&observation(1, 0), &[cue], &[]).unwrap();
    assert_eq!(scene.effects().len(), 2);
    let mut reloaded =
        SceneVisuals::load(scene.config().unwrap().clone(), &Practice, map.bounds()).unwrap();
    reloaded.copy_transients(&scene);
    scene = reloaded;
    scene.update(&observation(2, 1), &[], &[]).unwrap();
    assert!(
        scene.effects().is_empty(),
        "old observation must not leak into equally explored terrain"
    );
    cue.frame = 3;
    scene.update(&observation(3, 1), &[cue], &[]).unwrap();
    assert_eq!(scene.effects().len(), 2);
    scene.update(&observation(2, 1), &[], &[]).unwrap();
    assert!(
        scene.effects().is_empty(),
        "rewind must clear the prior transient effects"
    );
}

#[test]
fn radiation_ground_is_per_cell_fades_and_honors_source_shroud() {
    let cells = (-1..=1)
        .flat_map(|y| {
            (-1..=1).map(move |x| Cell {
                x,
                y,
                height: 0,
                blocked: false,
            })
        })
        .collect();
    let terrain = TerrainIndex::new(&TerrainPacket { cells });
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [1000.0; 2],
    };
    let sprites = SpriteScene::default();
    let mut geometry = Geometry::empty(&sprites);
    let mut visited = 0;
    ground(
        &mut geometry,
        &camera,
        &terrain,
        (0, 0),
        style(BeamKind::Radiation),
        1.0,
        &mut visited,
    );
    let mut alpha: Vec<_> = geometry.vertices.iter().map(|v| v.color[3]).collect();
    alpha.sort_by(f32::total_cmp);
    assert!(!alpha.is_empty());
    assert!(alpha[0] < *alpha.last().unwrap());
    assert_eq!(visited, 5);
    assert!(
        geometry
            .commands
            .iter()
            .all(|command| matches!(command, geometry::Draw::WorldSurfaceEffect(_)))
    );
    let max = *alpha.last().unwrap();
    let mut faded = Geometry::empty(&sprites);
    ground(
        &mut faded,
        &camera,
        &terrain,
        (0, 0),
        style(BeamKind::Radiation),
        0.25,
        &mut 0,
    );
    assert!(
        (faded
            .vertices
            .iter()
            .map(|v| v.color[3])
            .fold(0.0_f32, f32::max)
            - max * 0.25)
            .abs()
            < 0.001
    );
    let mut hidden = Geometry::empty(&sprites);
    hidden.set_fog(Some(FogRender::new(
        FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 1,
            height: 1,
            cells: vec![0].into(),
        },
        [0; 3],
        0.5,
    )));
    ground(
        &mut hidden,
        &camera,
        &terrain,
        (0, 0),
        style(BeamKind::Radiation),
        1.0,
        &mut 0,
    );
    assert!(hidden.vertices.is_empty());
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_world_beam_is_clipped_per_fragment_by_shroud() {
    let gpu = TestRenderer::new();
    let terrain_packet = TerrainPacket {
        cells: (0..4)
            .map(|x| Cell {
                x,
                y: 0,
                height: 0,
                blocked: false,
            })
            .collect(),
    };
    let terrain = TerrainIndex::new(&terrain_packet);
    let cached = StaticGeometry::new(&terrain_packet, &CacheStats::default());
    let sprites = SpriteScene::default();
    let frame = RenderFramePacket::default();
    let camera = Camera {
        center: [45.0, 24.5],
        zoom: 1.0,
        size: [160.0, 90.0],
    };
    let view = FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 4,
        height: 1,
        cells: vec![2, 2, 0, 0].into(),
    };
    let render = |mode| {
        let mut geometry = geometry::build_with_sprites(
            &camera,
            &terrain,
            &cached,
            (&frame, &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        geometry.set_fog(Some(FogRender::new(view.clone(), [16, 32, 48], 0.5)));
        if mode == 1 {
            draw(
                &mut geometry,
                [0.5, 0.5, 1.0],
                [3.5, 0.5, 1.0],
                style(BeamKind::Laser),
                1,
                0,
                1.0,
            );
        } else if mode == 2 {
            legacy(
                &mut geometry,
                &camera,
                [0.5, 0.5, 1.0],
                [3.5, 0.5, 1.0],
                [1.0, 0.35, 0.14, 1.0],
            );
        }
        gpu.render(&camera, &cached, &geometry)
    };
    let baseline = render(0);
    for beam in [render(1), render(2)] {
        let changed = |start: usize, end: usize| {
            (0_usize..90)
                .flat_map(|y| (start..end).map(move |x| (y * 160 + x) * 4))
                .filter(|&i| baseline[i..i + 4] != beam[i..i + 4])
                .count()
        };
        assert!(changed(35, 75) > 0, "visible beam was not drawn");
        assert_eq!(changed(100, 150), 0, "beam leaked into unexplored terrain");
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_radiation_ground_covers_low_and_high_ramp_points() {
    let gpu = TestRenderer::new();
    use engine_render_proto::terrain_art::{TerrainArt, TileImage};
    let packet = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        cells: vec![0],
        palette: None,
        tiles: vec![TileImage {
            ramp: Some(crate::app::retail::tile_ramp(1)),
            width: 60,
            height: 30,
            offset_x: 0,
            offset_y: 0,
            rgba: [32, 32, 32, 255].repeat(60 * 30),
            depth: vec![15; 60 * 30],
            indices: None,
        }],
    };
    let terrain = TerrainIndex::with_art(&packet, &art).unwrap();
    let cached = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
    let sprites = SpriteScene::default();
    let frame = RenderFramePacket::default();
    let camera = Camera {
        center: crate::project_cell(0, 0, 0),
        zoom: 1.0,
        size: [100.0, 70.0],
    };
    let render = |show| {
        let mut geometry = geometry::build_with_sprites(
            &camera,
            &terrain,
            &cached,
            (&frame, &[], &sprites),
            &BTreeSet::new(),
            None,
            &[],
        );
        if show {
            ground(
                &mut geometry,
                &camera,
                &terrain,
                (0, 0),
                style(BeamKind::Radiation),
                1.0,
                &mut 0,
            );
        }
        gpu.render(&camera, &cached, &geometry)
    };
    let base = render(false);
    let tinted = render(true);
    for (x, y) in [(39, 27), (60, 27)] {
        let pixel = (y * 100 + x) * 4;
        assert!(
            tinted[pixel + 1] > base[pixel + 1],
            "ramp sample ({x}, {y}) missing tint"
        );
    }
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_styled_beam_modes_render_and_fade() {
    let gpu = TestRenderer::new();
    let packet = TerrainPacket::default();
    let terrain = StaticGeometry::new(&packet, &CacheStats::default());
    let sprites = SpriteScene::default();
    let camera = Camera {
        center: [45.0, 37.5],
        zoom: 1.0,
        size: [160.0, 90.0],
    };
    let render = |kind, opacity| {
        let mut geometry = Geometry::empty(&sprites);
        let mut current = style(kind);
        current.amplitude = 8;
        draw(
            &mut geometry,
            [0.5, 0.5, 0.0],
            [3.5, 0.5, 0.0],
            current,
            23,
            3,
            opacity,
        );
        gpu.render(&camera, &terrain, &geometry)
    };
    let electric = render(BeamKind::Electric, 1.0);
    let laser = render(BeamKind::Laser, 1.0);
    let radiation = render(BeamKind::Radiation, 1.0);
    assert_ne!(electric, laser);
    assert_ne!(radiation, laser);
    let faded = render(BeamKind::Laser, 0.25);
    let energy = |bytes: &[u8]| {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| u64::from(pixel[0]) + u64::from(pixel[1]) + u64::from(pixel[2]))
            .sum::<u64>()
    };
    assert!(energy(&faded) < energy(&laser));
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_world_effect_depth_interpolates_along_long_segment() {
    let gpu = TestRenderer::new();
    use crate::sprite::{SpriteFrame, SpriteInstance};
    use engine_render_proto::Handle;
    use std::sync::Arc;
    let packet = TerrainPacket::default();
    let terrain = StaticGeometry::new(&packet, &CacheStats::default());
    let sprite = SpriteInstance {
        entity: Handle(1),
        position: [2.0, 0.0, 0.0],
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
        frame: Arc::new(SpriteFrame::new(
            130,
            70,
            -60,
            -30,
            [255, 0, 0, 255].repeat(130 * 70),
            vec![15.0; 130 * 70],
        )),
    };
    let scene = SpriteScene {
        instances: vec![sprite],
    };
    let camera = Camera {
        center: [60.0, 30.0],
        zoom: 1.0,
        size: [160.0, 100.0],
    };
    let mut geometry = Geometry::empty(&scene);
    let mut laser = style(BeamKind::Laser);
    laser.segments = 1;
    laser.amplitude = 0;
    laser.color = [0, 255, 0];
    laser.core = [0, 255, 0];
    draw(&mut geometry, [0.0; 3], [4.0, 0.0, 0.0], laser, 0, 0, 1.0);
    assert!(geometry.vertices.iter().any(|vertex| vertex.depth == 0.0));
    assert!(geometry.vertices.iter().any(|vertex| vertex.depth == 60.0));
    let pixels = gpu.render(&camera, &terrain, &geometry);
    let color = |x: usize, y: usize| &pixels[(y * 160 + x) * 4..(y * 160 + x) * 4 + 4];
    let far = color(50, 35);
    let near = color(122, 71);
    assert_eq!(far[1], 0, "far segment must be occluded: {far:?}");
    assert!(
        near[1] > 32 && near[0] < 255,
        "near segment must blend over the occluder: {near:?}"
    );
}
