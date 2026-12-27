// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Same-binary 20k comparison through ordinary cue and presentation paths.
use super::*;
use crate::{
    lighting::Lighting,
    window::visuals::{SceneLighting, append_effects_interpolated},
};
use engine_render_proto::{
    Handle, Layer, RenderFramePacket,
    fx::{Cue, CueKind, Point, Pose},
};

const COUNT: usize = 20_000;
const BEAMS: usize = 8;
const IMPACTS: usize = 4;
const TRAILS: usize = 8;
const SAMPLES: usize = 60;

fn scene(
    config: VisualConfig,
    first: &RenderFramePacket,
    frame: &RenderFramePacket,
    cues: &[Cue],
    index: &TerrainIndex,
    bounds: Option<engine_map::CellBounds>,
) -> SceneVisuals {
    let mut visual = SceneVisuals::load(config, &Practice, bounds).unwrap();
    visual
        .update_with_terrain(first, &[], &[], Some(index), None)
        .unwrap();
    visual
        .update_with_terrain(frame, cues, &[], Some(index), None)
        .unwrap();
    visual
}

#[test]
#[ignore = "requires GPU; profiles configured beams, impact lights, flashes and trails"]
fn gpu_twenty_thousand_beam_impact_and_trail_gpu_abba() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::Cell;
    use engine_render_proto::fog::{FogMode, FogView};
    use std::time::Instant;
    let rules = compile_ini(
        "fx-scale",
        "[Locomotor:Move]\nMode=Ground\nSpeedPerTick=0.015625\n[Entity:Unit]\nAbilities=Gun\nLocomotor=Move\n[Entity:Rocket]\nLocomotor=Move\n[Ability:Gun]\n",
    )
    .unwrap();
    let unit = rules.symbols.template("Unit").unwrap().0;
    let rocket = rules.symbols.template("Rocket").unwrap().0;
    let gun = rules.symbols.ability("Gun").unwrap().0;
    let base = "[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Visual:Rocket]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let configured = "[BeamVisual:Electric]\nKind=Electric\nColor=509CFF\nCoreColor=FFFFFF\nTicks=8\nWidth=2\nSpacingLeptons=64\nDisplacement=23\nStrands=3\n[Visual:Unit]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFireFLH.Gun=0,0,0\nFireEffect.Gun=Electric\n[Visual:Rocket]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nTrail.Color=D8D8FF\nTrail.Ticks=12\nTrail.Width=2\nTrail.Spacing=64\nLight.Trigger=ProjectileArrived\nLight.Radius=256\nLight.Ticks=4\nLight.Color=FFB450\nLight.Intensity=15\nFlash.Trigger=ProjectileArrived\nFlash.Color=FFB450\nFlash.Ticks=2\nFlash.Strength=4\n";
    let compile =
        |text| VisualConfig::compile("fx-scale.ini", text, &rules.rules, &rules.symbols).unwrap();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [1920.0, 1080.0],
    };
    let cell = TerrainCell {
        height: 0,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (-64..64)
            .flat_map(|y| (-64..64).map(move |x| (CellCoord { x, y }, cell)))
            .collect(),
    )
    .unwrap();
    let terrain = TerrainPacket {
        cells: map
            .cells()
            .map(|(coord, c)| Cell {
                x: coord.x,
                y: coord.y,
                height: c.height,
                blocked: c.blocked,
            })
            .collect(),
    };
    let index = TerrainIndex::new(&terrain);
    let entities: Vec<_> = (0..COUNT)
        .map(|i| {
            let sx = 64.0 + (i % 200) as f32 * 9.0 - camera.size[0] / 2.0;
            let sy = 44.0 + (i / 200) as f32 * 10.0 - camera.size[1] / 2.0;
            let x = (sx / HALF_WIDTH + sy / HALF_HEIGHT) / 2.0;
            let y = (sy / HALF_HEIGHT - sx / HALF_WIDTH) / 2.0;
            entity(
                i as u64 + 1,
                if i < TRAILS { rocket } else { unit },
                (f64::from(x) * 4_294_967_296.0) as i64,
                (f64::from(y) * 4_294_967_296.0) as i64,
            )
        })
        .collect();
    let fog = FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [-64, -64],
        width: 128,
        height: 128,
        cells: vec![2; 128 * 128].into(),
    };
    let mut first = packet(1, &entities);
    first.observer = Some(0);
    first.fog = Some(fog.clone());
    let mut moved = entities.clone();
    for projectile in moved.iter_mut().take(TRAILS) {
        projectile.x += 1_i64 << 30;
    }
    let mut frame = packet(2, &moved);
    frame.observer = Some(0);
    frame.fog = Some(fog.clone());
    let pose = |entity: &engine_render_proto::Entity| Pose {
        position: Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let mut cues = Vec::new();
    for (i, entity) in moved.iter().skip(TRAILS).take(BEAMS).enumerate() {
        let from = pose(entity);
        let mut aim = from;
        aim.position.x += 2_i64 << 32;
        cues.push(Cue {
            frame: 2,
            sequence: i as u32,
            kind: CueKind::WeaponFired {
                burst_index: 0,
                port: None,
                source: entity.handle,
                source_template: unit,
                ability: gun,
                source_pose: from,
                facing: 0,
                target: None,
                aim,
            },
        });
    }
    for (i, entity) in moved.iter().take(IMPACTS).enumerate() {
        cues.push(Cue {
            frame: 2,
            sequence: (BEAMS + i) as u32,
            kind: CueKind::ProjectileArrived {
                contact_land: None,
                projectile: Handle(entity.handle.0),
                template: rocket,
                pose: pose(entity),
                target: None,
            },
        });
    }
    let started = Instant::now();
    let before = scene(compile(base), &first, &frame, &cues, &index, map.bounds());
    let scene_a = started.elapsed();
    let started = Instant::now();
    let after = scene(
        compile(configured),
        &first,
        &frame,
        &cues,
        &index,
        map.bounds(),
    );
    let scene_b = started.elapsed();
    assert_eq!(before.sprites.instances.len(), COUNT);
    assert_eq!(after.sprites.instances.len(), COUNT);
    let mut sprites_a = before.sprites.clone();
    let mut sprites_b = after.sprites.clone();
    let mut terrain_a = StaticGeometry::new(&terrain, &CacheStats::default());
    let mut terrain_b = StaticGeometry::new(&terrain, &CacheStats::default());
    let mut light_a = SceneLighting::new(Lighting::default());
    let mut light_b = SceneLighting::new(Lighting::default());
    // Establish the initial light grid before measuring dirty-region updates.
    light_a.update(&first, before.config());
    light_a.relight(&mut terrain_a, &terrain);
    light_b.update(&first, after.config());
    light_b.relight(&mut terrain_b, &terrain);
    let lamps_a = before.impact_lights(&frame);
    let lamps_b = after.impact_lights(&frame);
    assert_eq!(lamps_a.len(), 0);
    assert_eq!(lamps_b.len(), IMPACTS);
    let started = Instant::now();
    if light_a.update_transient(&frame, before.config(), lamps_a) {
        light_a.relight_changed(&mut terrain_a, &terrain);
    }
    light_a.apply(&index, &mut sprites_a);
    let light_a_time = started.elapsed();
    let started = Instant::now();
    if light_b.update_transient(&frame, after.config(), lamps_b) {
        assert!(
            !light_b.relight_changed(&mut terrain_b, &terrain).is_empty(),
            "impact lights must update actual terrain vertices"
        );
    } else {
        panic!("impact lights must change the baseline light grid");
    }
    light_b.apply(&index, &mut sprites_b);
    let light_b_time = started.elapsed();
    let selected = BTreeSet::new();
    let started = Instant::now();
    let mut a = geometry::build_with_sprites(
        &camera,
        &index,
        &terrain_a,
        (&frame, &[], &sprites_a),
        &selected,
        None,
        &[],
    );
    append_effects_interpolated(&mut a, &camera, &index, &before, frame.frame, 1.0);
    before.append_trails(&mut a, frame.frame);
    let tactical = [0.0, 0.0, camera.size[0], camera.size[1]];
    before.append_impact_flash(&mut a, &camera, tactical, &frame);
    a.set_fog(Some(crate::geometry::FogRender::new(
        fog.clone(),
        [0, 0, 0],
        0.5,
    )));
    let geometry_a_time = started.elapsed();
    let started = Instant::now();
    let mut b = geometry::build_with_sprites(
        &camera,
        &index,
        &terrain_b,
        (&frame, &[], &sprites_b),
        &selected,
        None,
        &[],
    );
    append_effects_interpolated(&mut b, &camera, &index, &after, frame.frame, 1.0);
    after.append_trails(&mut b, frame.frame);
    after.append_impact_flash(&mut b, &camera, tactical, &frame);
    b.set_fog(Some(crate::geometry::FogRender::new(fog, [0, 0, 0], 0.5)));
    let geometry_b_time = started.elapsed();
    println!(
        "single_setup_sample_ms disabled scene={:.3} lighting={:.3} geometry={:.3}; enabled scene={:.3} lighting={:.3} geometry={:.3}",
        scene_a.as_secs_f64() * 1000.0,
        light_a_time.as_secs_f64() * 1000.0,
        geometry_a_time.as_secs_f64() * 1000.0,
        scene_b.as_secs_f64() * 1000.0,
        light_b_time.as_secs_f64() * 1000.0,
        geometry_b_time.as_secs_f64() * 1000.0
    );
    assert!(
        b.vertices.len() > a.vertices.len(),
        "configured effect geometry must be emitted"
    );
    let profile = |terrain, geometry| {
        pollster::block_on(profile_offscreen(&camera, terrain, geometry, SAMPLES)).unwrap()
    };
    let a1 = profile(&terrain_a, &a);
    let b1 = profile(&terrain_b, &b);
    let b2 = profile(&terrain_b, &b);
    let a2 = profile(&terrain_a, &a);
    assert_ne!(a1.rgba, b1.rgba, "configured effects must change pixels");
    let adapter = a1.adapter_name.clone();
    let backend = a1.backend.clone();
    for (name, result) in [
        ("disabled-a1", a1),
        ("enabled-b1", b1),
        ("enabled-b2", b2),
        ("disabled-a2", a2),
    ] {
        assert_eq!(result.adapter_name, adapter);
        assert_eq!(result.backend, backend);
        assert_eq!(result.sprite_counts.requested, COUNT);
        assert_eq!(result.sprite_counts.omitted, 0);
        let mut times: Vec<_> = result
            .frame_times
            .iter()
            .map(|t| t.as_secs_f64() * 1000.0)
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "scenario={name} adapter={} backend={} resolution=1920x1080 samples={SAMPLES} sprites={COUNT} beams={BEAMS} impacts={IMPACTS} trails={TRAILS} draws={:?} p50_ms={:.3} p95_ms={:.3} max_ms={:.3}",
            result.adapter_name, result.backend, result.draw_calls, times[29], times[56], times[59]
        );
    }
    println!(
        "timing=CPU wall through GPU completion; scene update, light-grid relight, geometry construction and readback excluded; single scene setup includes INI compile, asset load and two updates"
    );
}
