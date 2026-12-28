// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Entity, Layer,
    fx::{CueKind, Pose},
};

fn config(extra: &str) -> (VisualConfig, u32) {
    let rules = engine_schema::compile_ini("rules", "[Entity:Rocket]\n").unwrap();
    let text = format!("[Visual:Rocket]\nKind=SHP\nImage=rocket.shp\nPalette=unit.pal\n{extra}");
    let id = rules.symbols.template("Rocket").unwrap().0;
    (
        VisualConfig::compile("visuals.ini", &text, &rules.rules, &rules.symbols).unwrap(),
        id,
    )
}

fn bounds() -> Option<CellBounds> {
    engine_map::StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        engine_map::TerrainCell {
            height: 0,
            ramp: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        },
    )])
    .unwrap()
    .bounds()
}

fn entity(template_id: u32) -> Entity {
    Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Air,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}

fn arrived(template: u32) -> Cue {
    Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::ProjectileArrived {
            contact_land: None,
            projectile: Handle(1),
            template,
            pose: Pose {
                position: Point { x: 0, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            },
            target: None,
        },
    }
}

#[test]
fn ini_is_opt_in_and_rejects_invalid_bounds() {
    let (base, id) = config("");
    assert!(base.definition(id).unwrap().flash.is_none());
    assert!(base.definition(id).unwrap().trail.is_none());
    let rules = engine_schema::compile_ini("rules", "[Entity:Rocket]\n").unwrap();
    for invalid in [
        "ImpactShake=1",
        "Impact.Radians=1",
        "Impact.Trigger=ProjectileArrived\nImpact.ShakeX=4..3",
        "Impact.Trigger=ProjectileArrived\nImpact.ShakeY=0..33",
        "Impact.Trigger=ProjectileArrived\nImpact.ShakeX=10\nImpact.Period=0",
        "Impact.Trigger=ProjectileArrived\nImpact.Radians=NaN",
        "Impact.Trigger=ProjectileArrived\nImpact.Radians=1\nImpact.Cells=9",
        "Impact.Trigger=ProjectileArrived\nImpact.Radians=1\nImpact.Minimum=1.1",
        "Flash.Strength=101",
        "Flash.Ticks=0",
        "Trail.Spacing=0",
        "Trail.Width=17",
        "Light.Trigger=ProjectileArrived\nLight.Intensity=201",
        "Light.Trigger=ProjectileArrived\nLight.Origin=Aim",
        "Light.Trigger=ProjectileArrived\nLight.Size=20",
        "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=5\nLight.Color=000000",
        "Light.Trigger=ProjectileArrived\nLight.Curve=20",
        "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=0,0",
        "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=65",
        "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=1,1\nLight.Ticks=2",
        "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1",
        "Flash.PulseAt=2",
        "Flash.PulseColor=FFFFFF\nFlash.PulseAt=3\nFlash.PulseTicks=2",
    ] {
        let text = format!(
            "[Visual:Rocket]\nKind=SHP\nImage=rocket.shp\nPalette=unit.pal\nFlash.Trigger=ProjectileArrived\n{invalid}\n"
        );
        assert!(
            VisualConfig::compile("v", &text, &rules.rules, &rules.symbols).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn flash_pulse_is_one_shot_then_returns_to_fading_base() {
    let (warm_config, template) = config(
        "Flash.Trigger=ProjectileArrived\nFlash.Color=FFB450\nFlash.Ticks=5\nFlash.Strength=25\nFlash.PulseColor=FFFFFF\nFlash.PulseAt=0\nFlash.PulseTicks=1\nFlash.PulseStrength=100\n",
    );
    let mut frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let mut state = Impacts::default();
    state.update(&frame, &[arrived(template)], Some(&warm_config), bounds());
    let sprites = crate::sprite::SpriteScene::default();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let mut draws = Geometry::empty(&sprites);
    state.append_flash(&mut draws, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(draws.vertices.len(), 6);
    assert_eq!(draws.vertices[0].color, [1.0; 4]);
    frame.frame = 2;
    let mut later = Geometry::empty(&sprites);
    state.append_flash(&mut later, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(later.vertices.len(), 6);
    assert!(later.vertices[0].color[0] > later.vertices[0].color[2]);
    assert!(later.vertices[0].color[3] < draws.vertices[0].color[3]);
    let (storm, template) = config(
        "Flash.Trigger=ProjectileArrived\nFlash.Color=204080\nFlash.Ticks=5\nFlash.PulseColor=C0D8FF\nFlash.PulseAt=2\nFlash.PulseTicks=1\n",
    );
    let mut state = Impacts::default();
    frame.frame = 1;
    state.update(&frame, &[arrived(template)], Some(&storm), bounds());
    let mut before = Geometry::empty(&sprites);
    state.append_flash(&mut before, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(before.vertices.len(), 6);
    frame.frame = 3;
    let mut pulse = Geometry::empty(&sprites);
    state.append_flash(&mut pulse, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(pulse.vertices.len(), 6);
    assert!(pulse.vertices[0].color[2] > pulse.vertices[0].color[0]);
    frame.frame = 4;
    let mut after = Geometry::empty(&sprites);
    state.append_flash(&mut after, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(after.vertices.len(), 6);
}

#[test]
fn overlapping_flash_pulses_composite_in_cue_order_with_one_quad() {
    let (config, template) = config(
        "Flash.Trigger=ProjectileArrived\nFlash.Color=FF0000\nFlash.Ticks=5\nFlash.Strength=50\nFlash.PulseColor=0000FF\nFlash.PulseAt=0\nFlash.PulseTicks=1\nFlash.PulseStrength=50\n",
    );
    let frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let first = arrived(template);
    let mut second = first;
    second.sequence = 1;
    let mut state = Impacts::default();
    state.update(&frame, &[first, second], Some(&config), bounds());
    let sprites = crate::sprite::SpriteScene::default();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    let mut draws = Geometry::empty(&sprites);
    state.append_flash(&mut draws, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert_eq!(draws.vertices.len(), 6);
    assert_eq!(draws.commands.len(), 1);
    let color = draws.vertices[0].color;
    assert!((color[0] - 1.0 / 3.0).abs() < 0.00001);
    assert_eq!(color[1], 0.0);
    assert!((color[2] - 2.0 / 3.0).abs() < 0.00001);
    assert!((color[3] - 15.0 / 16.0).abs() < 0.00001);
    let mut expected = [0.2, 0.4, 0.6];
    for rgb in [
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    ] {
        for axis in 0..3 {
            expected[axis] = rgb[axis] * 0.5 + expected[axis] * 0.5;
        }
    }
    for axis in 0..3 {
        let actual = color[axis] * color[3] + [0.2, 0.4, 0.6][axis] * (1.0 - color[3]);
        assert!((actual - expected[axis]).abs() < 0.00001);
    }
}

#[test]
fn wide_trail_edges_sample_fog_on_both_sides_of_cell_boundary() {
    let mut trails = Impacts::default();
    let point = |y, z| Sample {
        point: Point {
            x: (9_i64 << 32) / 10,
            y,
            z,
        },
        frame: 0,
    };
    trails.trails.insert(
        Handle(1),
        Trail {
            style: crate::visuals::TrailStyle {
                color: [255, 160, 80],
                ticks: 10,
                width: 16,
                spacing: 64,
                depth_bias: 0,
            },
            samples: VecDeque::from([point(1_i64 << 30, 0), point(3_i64 << 30, 0)]),
            teleport_seq: None,
        },
    );
    let sprites = crate::sprite::SpriteScene::default();
    let mut draws = Geometry::empty(&sprites);
    trails.append_trails(&mut draws, 0);
    assert_eq!(draws.vertices.len(), 6);
    assert_eq!(draws.fog_markers.len(), 6);
    assert!(draws.fog_markers.iter().any(|fog| fog[0] < 1.0));
    assert!(draws.fog_markers.iter().any(|fog| fog[0] > 1.0));
    assert_eq!(draws.vertices[0].depth, draws.vertices[1].depth);
    assert_eq!(draws.vertices[2].depth, draws.vertices[4].depth);
    assert_ne!(draws.vertices[0].depth, draws.vertices[2].depth);
}

#[test]
fn cue_light_and_flash_expire_and_fail_closed_under_fog() {
    let (config, template) = config(
        "Flash.Trigger=ProjectileArrived\nFlash.Color=80AFFF\nFlash.Ticks=3\nFlash.Strength=25\nLight.Trigger=ProjectileArrived\nLight.Color=80AFFF\nLight.Ticks=3\n",
    );
    let mut frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let cue = arrived(template);
    let mut state = Impacts::default();
    state.update(&frame, &[cue], Some(&config), bounds());
    assert_eq!(state.impacts.len(), 1);
    assert_eq!(state.lights(&frame).len(), 1);
    state.update(&frame, &[cue], Some(&config), bounds());
    assert_eq!(state.impacts.len(), 1);
    frame.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: engine_render_proto::fog::FogMode::ShroudAndFog,
        min: [0, 0],
        width: 1,
        height: 1,
        cells: vec![0].into(),
    });
    assert!(state.lights(&frame).is_empty());
    let sprites = crate::sprite::SpriteScene::default();
    let mut draws = Geometry::empty(&sprites);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [100.0, 100.0],
    };
    state.append_flash(&mut draws, &camera, [0.0, 0.0, 80.0, 100.0], &frame);
    assert!(draws.vertices.is_empty());
    frame.fog = None;
    frame.frame = 4;
    state.update(&frame, &[], Some(&config), bounds());
    assert!(state.impacts.is_empty());
}

#[test]
fn trail_interpolates_and_does_not_bridge_observation_gaps() {
    let (config, template) = config("Trail.Color=FF8040\nTrail.Ticks=12\nTrail.Spacing=64\n");
    let mut entity = entity(template);
    let mut frame = RenderFramePacket {
        frame: 1,
        entities: vec![entity],
        ..Default::default()
    };
    let mut state = Impacts::default();
    state.update(&frame, &[], Some(&config), bounds());
    entity.x = 1_i64 << 32;
    frame.frame = 2;
    frame.entities[0] = entity;
    state.update(&frame, &[], Some(&config), bounds());
    let samples = &state.trails[&entity.handle].samples;
    assert_eq!(samples.len(), 5);
    assert_eq!(samples[1].point.x, 1_i64 << 30);
    frame.frame = 4;
    frame.entities[0].x = 2_i64 << 32;
    state.update(&frame, &[], Some(&config), bounds());
    assert_eq!(state.trails[&entity.handle].samples.len(), 1);
    frame.frame = 20;
    frame.entities.clear();
    state.update(&frame, &[], Some(&config), bounds());
    assert!(state.trails.is_empty());
}

#[test]
fn smoothing_retains_endpoints_and_teleport_breaks_history() {
    let sample = |x, y| Sample {
        point: Point { x, y, z: 0 },
        frame: 0,
    };
    let samples = VecDeque::from([sample(0, 0), sample(4, 0), sample(4, 4)]);
    assert_eq!(smooth(&samples, 0), samples[0].point);
    assert_eq!(smooth(&samples, 1), Point { x: 3, y: 1, z: 0 });
    assert_eq!(smooth(&samples, 2), samples[2].point);
    let (config, template) = config("Trail.Color=FF8040\n");
    let mut frame = RenderFramePacket {
        frame: 1,
        entities: vec![entity(template)],
        ..Default::default()
    };
    let mut state = Impacts::default();
    state.update(&frame, &[], Some(&config), bounds());
    frame.frame = 2;
    frame.entities[0].x = 1_i64 << 32;
    frame.entities[0].teleport_seq = Some(1);
    state.update(&frame, &[], Some(&config), bounds());
    assert_eq!(state.trails[&frame.entities[0].handle].samples.len(), 1);
}

#[test]
fn trail_samples_and_impact_cues_are_globally_bounded() {
    let (config, template) = config(
        "Trail.Color=FF8040\nTrail.Ticks=120\nTrail.Spacing=1\nFlash.Trigger=ProjectileArrived\n",
    );
    let mut frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    frame.entities = (0..3000)
        .map(|id| {
            let mut e = entity(template);
            e.handle = Handle(id);
            e
        })
        .collect();
    let cues: Vec<_> = (0..400)
        .map(|sequence| {
            let mut cue = arrived(template);
            cue.sequence = sequence;
            cue
        })
        .collect();
    let mut state = Impacts::default();
    state.update(&frame, &cues, Some(&config), bounds());
    assert_eq!(state.impacts.len(), MAX_CUES);
    assert_eq!(
        state
            .trails
            .values()
            .map(|trail| trail.samples.len())
            .sum::<usize>(),
        MAX_SAMPLES
    );
    assert_eq!(state.trails.len(), MAX_SAMPLES);
    assert!(!state.trails.contains_key(&Handle(MAX_SAMPLES as u64)));
    frame.frame = 2;
    for e in &mut frame.entities {
        e.x = 1_i64 << 32;
    }
    state.update(&frame, &[], Some(&config), bounds());
    assert_eq!(state.trails.len(), MAX_SAMPLES);
    assert_eq!(
        state.trails[&Handle(0)].samples.back().unwrap().point.x,
        1_i64 << 32
    );
    assert!(!state.trails.contains_key(&Handle(MAX_SAMPLES as u64)));
    assert!(
        state
            .trails
            .values()
            .map(|trail| trail.samples.len())
            .sum::<usize>()
            <= MAX_SAMPLES
    );
    frame.frame = 123;
    frame.entities = vec![{
        let mut e = entity(template);
        e.handle = Handle(MAX_SAMPLES as u64);
        e
    }];
    state.update(&frame, &[], Some(&config), bounds());
    assert_eq!(state.trails.len(), 1);
    assert!(state.trails.contains_key(&Handle(MAX_SAMPLES as u64)));
}

#[test]
fn visible_directional_impulses_are_surface_local_weighted_and_one_shot() {
    let (config, template) = config(
        "Impact.Trigger=ProjectileArrived\nImpact.Radians=0.06\nImpact.Cells=3\nImpact.Minimum=0.01\nImpact.Limit=0.05\nImpact.CenterOffset=0.0390625\nImpact.Falloff=0.16\nImpact.ShakeX=10\nImpact.ShakeY=10..20\nImpact.Ticks=8\nImpact.Period=3\nImpact.Decay=1.25",
    );
    let cue = arrived(template);
    let mut frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let mut state = Impacts::default();
    let mut grid = super::super::reaction::Grid::default();
    let mut receiver = entity(template);
    receiver.layer = Layer::Ground;
    for n in 0..3 {
        state.update(&frame, &[cue, cue], Some(&config), bounds());
        let prior = Entity {
            x: -(1 << 30),
            ..receiver
        };
        assert_eq!(grid.index(&state.feedback, |_| Some(prior)), 0);
        if n == 0 {
            let (_, camera, _) = state.feedback.shakes().next().unwrap();
            assert_eq!(camera.amplitude, [[10, 10], [10, 20]]);
            assert_eq!((camera.ticks, camera.period, camera.decay), (8, 3, 1.25));
            let [peak, zero] = grid.impulse(&receiver, 1.);
            assert_eq!(zero, 0.);
            assert!((peak - 0.05 * 65536. / std::f32::consts::TAU).abs() < 0.001);
            receiver.x = -(2 << 32);
            let heavy = grid.impulse(&receiver, 3.5)[0];
            assert!(heavy < 0. && heavy.abs() < peak);
            assert!((3.5 * heavy - grid.impulse(&receiver, 1.)[0]).abs() < 0.01);
            receiver.surface_id = 1;
            assert_eq!(grid.impulse(&receiver, 1.), [0.; 2]);
            receiver.surface_id = 0;
            receiver.x = 4 << 32;
            assert_eq!(grid.impulse(&receiver, 1.), [0.; 2]);
            receiver.x = 0;
        } else {
            assert_eq!(state.feedback.shakes().count(), 0);
            assert_eq!(grid.impulse(&receiver, 1.), [0.; 2]);
        }
        if n == 1 {
            state.reset();
            frame.fog = Some(FogView {
                observer: 0,
                allied_houses: 1,
                mode: engine_render_proto::fog::FogMode::ShroudAndFog,
                min: [0; 2],
                width: 1,
                height: 1,
                cells: vec![1].into(),
            });
        }
    }
}

#[test]
fn skirmish_heat_ray_red_pulse_uses_aim_and_expires_under_fog() {
    use crate::app::skirmish::pack::{scenario_file, session};
    let session = session();
    let host = &session.host;
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let pose = |x| Pose {
        position: Point { x, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let fire = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::WeaponFired {
            source: Handle(1),
            source_template: host.symbols().template("MGTK").unwrap().0,
            ability: host.symbols().ability("MirageGun").unwrap().0,
            source_pose: pose(0),
            facing: 0,
            burst_index: 0,
            port: None,
            target: Some(Handle(2)),
            aim: pose(1 << 32),
        },
    };
    for (name, weapons, color) in [
        ("MGTK", ["MirageGun", "MirageGunE"], [255, 0, 0]),
        ("SREF", ["Comet", "SuperComet"], [255; 3]),
    ] {
        for (weapon, peak) in weapons.into_iter().zip([25, 37]) {
            let mut shot = fire.kind;
            let CueKind::WeaponFired {
                source_template,
                ability,
                ..
            } = &mut shot
            else {
                unreachable!()
            };
            *source_template = host.symbols().template(name).unwrap().0;
            *ability = host.symbols().ability(weapon).unwrap().0;
            let light = config.light(&shot).unwrap();
            let crate::visuals::LightShape::Mask {
                curve,
                color: actual,
            } = light.shape
            else {
                panic!("expected pulse")
            };
            assert_eq!((curve[2], actual, light.ticks), (peak, color, 10));
        }
    }
    let mut frame = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let mut state = Impacts::default();
    state.update(&frame, &[fire], Some(&config), bounds());
    let scene = crate::sprite::SpriteScene::default();
    let draw = |f: &RenderFramePacket| {
        let mut g = Geometry::empty(&scene);
        state.stamp(&mut g, f, [-200.; 2], [200.; 2]);
        g.light_stamps
    };
    frame.frame = 3;
    let stamps = draw(&frame);
    assert_eq!(stamps.len(), 1);
    let pulse = &stamps[0];
    assert_eq!(pulse.color, [255, 0, 0]);
    let p = project(1., 0., 0.);
    assert_eq!(
        pulse.origin,
        std::array::from_fn(|i| p[i] as i32 - pulse.size[i] as i32 / 2)
    );
    frame.fog = Some(FogView {
        observer: 0,
        allied_houses: 1,
        mode: engine_render_proto::fog::FogMode::ShroudAndFog,
        min: [0; 2],
        width: 2,
        height: 1,
        cells: vec![2, 1].into(),
    });
    assert!(draw(&frame).is_empty());
    frame.fog = None;
    frame.frame = 11;
    assert!(draw(&frame).is_empty());
}

#[test]
fn contact_size_overrides_require_mounted_weapon_and_complete_mask() {
    let defs = engine_schema::compile_ini(
        "r",
        "[Entity:Tank]\nAbilities=Shot\n[Ability:Shot]\n[Ability:Other]\n",
    )
    .unwrap();
    let compile = |name: &str, size: u16, base: &str| {
        VisualConfig::compile(
            "v",
            &format!("[VisualEffects:Tank]\n{base}\nLight.Size.{name}={size}\n"),
            &defs.rules,
            &defs.symbols,
        )
    };
    let mask = "Light.Trigger=WeaponFired\nLight.Size=20\nLight.Curve=15,63";
    assert!(compile("Shot", 37, mask).is_ok());
    for (name, size, base) in [
        ("Unknown", 37, mask),
        ("Other", 37, mask),
        ("Shot", 0, mask),
        ("Shot", 64, mask),
        ("Shot", 20, "Light.Trigger=WeaponFired\nLight.Ticks=3"),
        (
            "Shot",
            20,
            "Light.Trigger=ProjectileArrived\nLight.Size=20\nLight.Curve=5",
        ),
    ] {
        assert!(compile(name, size, base).is_err(), "{name} {size} {base}");
    }
}

#[test]
fn light_detail_hides_pulses_without_changing_independent_area_lights() {
    let mask = "Light.Trigger=ProjectileArrived\nLight.Size=40\nLight.Curve=1,4,0";
    let grid = "Light.Trigger=ProjectileArrived\nLight.Color=80AFFF\nLight.Ticks=3";
    let red = format!("{mask}\nLight.Color=FF0000");
    for (quality, white, colored) in [
        ("Level=2\nCombatMinimum=2", true, true),
        ("Level=1\nCombatMinimum=2", false, true),
        (
            "Level=0\nCombatMinimum=1\nCombatMinimum.ApplyColored=yes",
            false,
            false,
        ),
        ("Level=2\nCombatMinimum=1\nHideFlashes=yes", false, false),
    ] {
        for (style, visible) in [(mask, white), (grid, true), (&red, colored)] {
            let (defs, id) = config(&format!("{style}\n[LightDetail]\n{quality}"));
            assert_eq!(defs.light(&arrived(id).kind).is_some(), visible);
        }
    }
}
