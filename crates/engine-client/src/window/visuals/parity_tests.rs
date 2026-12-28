// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Retail pack integration. Inspect projected sprites as well as the final composited pixels.
use super::*;
use crate::{
    geometry::{CacheStats, StaticGeometry},
    gpu::render_offscreen,
    session::SessionHost,
};
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{Layer, TerrainPacket, fx::Pose};
use engine_schema::{RuleSources, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position};
use std::{path::PathBuf, sync::Arc};
const RING: [(i64, i64); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
];

mod fragments;
mod rotational;

fn setup() -> (SessionHost, SceneVisuals) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let c = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let visual = VisualConfig::read(path.join("visuals.ini")).unwrap();
    let cfg = VisualConfig::compile("pack", &visual, &c.rules, &c.symbols).unwrap();
    let map = flat_map();
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    for (name, frames) in [
        ("gunfire", 4),
        ("smokey2", 20),
        ("twlt026", 17),
        ("twlt036", 17),
        ("dbrs10sm", 30),
        ("wrench", 7),
    ] {
        let bytes = source
            .read(&format!("{name}.shp"), 16 * 1024 * 1024)
            .unwrap()
            .unwrap();
        let art =
            engine_assets::shp_file::ShpFile::from_bytes_bounded(&bytes, 16 * 1024 * 1024).unwrap();
        assert_eq!(art.frames.len(), frames, "{name}");
    }
    let view = SceneVisuals::load(cfg, &source, map.bounds()).unwrap();
    let mut host = SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        Vec::new(),
    )
    .unwrap();
    host.enable_presentation();
    (host, view)
}

fn render(name: &str, geom: &Geometry<'_>, center: [f32; 2], size: u32) -> Vec<u8> {
    let camera = Camera {
        center,
        zoom: 1.,
        size: [size as f32; 2],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels = pollster::block_on(render_offscreen(&camera, &terrain, geom)).unwrap();
    if let Some(path) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let path = PathBuf::from(path).join("m66d");
        std::fs::create_dir_all(&path).unwrap();
        let file = std::fs::File::create(path.join(format!("{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(file, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    pixels
}

fn pose(x: i64, y: i64) -> Pose {
    Pose {
        position: Point {
            x: x << 32,
            y: y << 32,
            z: 0,
        },
        layer: Layer::Ground,
        surface_id: 0,
    }
}

mod gunfire;

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_ifv_burst_origin_and_trail() {
    let (mut host, mut view) = setup();
    let spawn = |unit: &str, house, x| Command::Spawn {
        template: host.symbols().template(unit).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1i64 << 31)),
            y: SimFixed::from_bits((10i64 << 32) + (1i64 << 31)),
        },
    };
    let setup = [spawn("FV", 0, 10i64), spawn("MTNK", 1, 14i64)];
    let missile = host
        .symbols()
        .template("HoverMissile_Projectile")
        .unwrap()
        .0;
    let vehicle = host.symbols().template("FV").unwrap().0;
    let mut launches = Vec::new();
    for i in 0..31 {
        host.step(if i == 0 { &setup } else { &[] }).unwrap();
        let f = host.snapshot();
        let cues = &f.transient_fx.cues;
        view.update_with_terrain(&f, cues, &[], None, Some(&host))
            .unwrap();
        let mut geo = Geometry::empty(&view.sprites);
        view.append_trails(&mut geo, f.frame);
        for c in cues {
            if let CueKind::ProjectileLaunched { template, pose, .. } = c.kind
                && template == missile
            {
                let firing = cues.iter().find(|c| {
                    matches!(c.kind, CueKind::WeaponFired { source_template, .. } if source_template == vehicle)
                }).unwrap();
                let origin = view
                    .animation
                    .muzzle(&view.assets.as_ref().unwrap().0, firing, f.frame)
                    .unwrap();
                assert_eq!(world(origin), world(pose.position));
                launches.push((f.frame, world(origin)));
                assert!(view.effects.is_empty());
            }
        }
        if f.frame == 3 {
            let vertices = &geo.vertices;
            assert_eq!(vertices.len(), 6);
            // Two samples one tick apart. A fresh tip has strength 239,
            // the previous sample has faded one extra step.
            for (v, alpha) in vertices.iter().zip([223., 223., 239., 223., 239., 239.]) {
                assert_eq!(v.color, [216. / 255., 216. / 255., 1., alpha / 255.]);
            }
            let round = f
                .entities
                .iter()
                .find(|e| e.template_id == missile)
                .unwrap();
            let [x, y, z] = world(Point {
                x: round.x,
                y: round.y,
                z: round.z,
            });
            for (pair, expected) in [
                ([0, 1], project(10.75, 10.3125, 0.703125)),
                ([2, 5], project(x, y, z)),
            ] {
                for (axis, pos) in expected.into_iter().enumerate() {
                    let mid =
                        (vertices[pair[0]].position[axis] + vertices[pair[1]].position[axis]) * 0.5;
                    assert!((mid - pos).abs() < 0.001);
                }
            }
        }
        if f.frame == 28 {
            assert_eq!(geo.vertices.len(), 6);
            assert_eq!(geo.vertices[0].color[3], 0.);
            assert_eq!(geo.vertices[2].color[3], 15. / 255.);
        }
        if f.frame >= 29 {
            assert!(geo.vertices.is_empty());
        }
        if matches!(f.frame, 2 | 3 | 6 | 7) {
            let camera = Camera {
                center: project(12., 10., 0.),
                zoom: 1.,
                size: [256.; 2],
            };
            effects::append_effects(
                &mut geo,
                &camera,
                &TerrainIndex::new(&TerrainPacket::default()),
                &view,
                f.frame,
            );
            render(&format!("burst-{}", f.frame), &geo, camera.center, 256);
        }
    }
    assert_eq!(
        launches,
        [
            (2, [10.75, 10.3125, 0.703125]),
            (6, [10.75, 10.6875, 0.703125])
        ]
    );
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_plant_status_sale_and_debris() {
    use engine_sim::ScopeTarget;
    let (mut host, cfg, id) = super::building_event_tests::placed_building("GAPOWR", "GACNST", 0);
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let mut view = SceneVisuals::load(cfg, &source, host.map().bounds()).unwrap();
    view.set_animation_rate(30);
    let center = project(10.5, 5.5, 0.);
    let handle = Handle(id.to_wire());
    let template = host.sim().template(id).unwrap().0;
    let mut f = host.snapshot();
    f.entities.retain(|e| e.handle == handle);
    let start = f.frame;
    let mut builds = Vec::new();
    let first = f.transient_fx.cues.clone();
    for age in 0..=50 {
        f.frame = start + age;
        view.update_with_terrain(
            &f,
            if age == 0 { &first } else { &[] },
            &[],
            None,
            Some(&host),
        )
        .unwrap();
        if [0, 24, 49].contains(&age) {
            builds.push(render(
                &format!("build-{age}"),
                &Geometry::empty(&view.sprites),
                center,
                192,
            ));
        }
    }
    host.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: host.symbols().counter("Structure_RepairSwitch").unwrap(),
        delta: 1,
    }])
    .unwrap();
    for (i, hp) in [51, 50, 26, 25, 25, 25, 25, 25, 25, 25, 51]
        .into_iter()
        .enumerate()
    {
        f.frame += 1;
        f.entities[0].health = Some(engine_render_proto::Gauge {
            current: hp,
            maximum: 100,
        });
        view.update_with_terrain(&f, &[], &[], None, Some(&host))
            .unwrap();
        let parts = &view.sprites.instances;
        // Body and animated turbine each supply a real, non-pickable
        // shadow. Crossing half health adds two fires, never a third shadow.
        assert_eq!(parts.len(), if hp <= 50 { 7 } else { 5 });
        let shadows = parts.iter().filter(|part| {
            let pixels = part.frame.rgba().as_chunks::<4>().0;
            part.pick_through
                && !part.pickable
                && pixels.iter().any(|p| p[3] != 0)
                && pixels.iter().all(|p| p[3] == 0 || p[..3] == [0; 3])
        });
        assert_eq!(shadows.count(), 2, "power plant hp={hp}, tick {i}");
        let (cfg, assets) = view.assets.as_mut().unwrap();
        let icon = cfg
            .layers(template)
            .iter()
            .position(|l| l.name == "Layer_RepairIcon")
            .unwrap();
        let expected = assets
            .resolve_layer(
                cfg,
                &f.entities[0],
                icon,
                VisualPose::Idle {
                    elapsed_frames: f.frame % 9 * 6 / 8,
                },
            )
            .unwrap();
        assert!(
            Arc::ptr_eq(&expected.frame, &parts.last().unwrap().frame),
            "wrench tick {}",
            f.frame
        );
        if i < 3 || i == 10 {
            render(
                &format!("plant-{i}"),
                &Geometry::empty(&view.sprites),
                center,
                192,
            );
        }
    }
    host.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: host.symbols().counter("Structure_RepairSwitch").unwrap(),
        delta: -1,
    }])
    .unwrap();
    view.update_with_terrain(&f, &[], &[], None, Some(&host))
        .unwrap();
    assert_eq!(view.sprites.instances.len(), 4);
    let mut cue = Cue {
        frame: f.frame + 1,
        sequence: 1,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            entity: handle,
            template,
            pose: Some(Pose {
                position: Point {
                    x: f.entities[0].x,
                    y: f.entities[0].y,
                    z: f.entities[0].z,
                },
                layer: Layer::Ground,
                surface_id: 0,
            }),
            ability: Some(host.symbols().ability("Structure_Sell").unwrap().0),
            warhead: None,
        },
    };
    f.entities.clear();
    for age in 0..=50 {
        f.frame = cue.frame + age;
        view.update_with_terrain(
            &f,
            if age == 0 {
                std::slice::from_ref(&cue)
            } else {
                &[]
            },
            &[],
            None,
            Some(&host),
        )
        .unwrap();
        assert_eq!(view.debris.count(), 0);
        if [0, 24, 49].contains(&age) {
            let pixels = render(
                &format!("sale-{age}"),
                &Geometry::empty(&view.sprites),
                center,
                192,
            );
            assert!(pixels == builds.pop().unwrap(), "sale age {age}");
        } else if age == 50 {
            assert!(view.sprites.instances.is_empty());
        }
    }
    cue.frame = f.frame + 1;
    if let CueKind::EntityDestroyed {
        ability,
        pose: Some(at),
        ..
    } = &mut cue.kind
    {
        *ability = None;
        *at = pose(15, 15);
    }
    for age in 0..=100 {
        f.frame = cue.frame + age;
        view.update_with_terrain(
            &f,
            if age == 0 {
                std::slice::from_ref(&cue)
            } else {
                &[]
            },
            &[],
            None,
            Some(&host),
        )
        .unwrap();
        // A notification must not synthesize a second cloud of damaging fragments.
        assert_eq!(view.debris.count(), 0);
        if age == 0 {
            assert!(!view.sprites.instances.is_empty());
        }
        if age >= 85 {
            assert_eq!(view.debris.count(), 0);
            assert_eq!(view.animation_pool.len(), 0);
        }
        if [0, 17, 47, 63].contains(&age) {
            render(
                &format!("blast-{age}"),
                &Geometry::empty(&view.sprites),
                project(15., 15., 0.),
                384,
            );
        }
    }
}

fn flat_map() -> StaticMap {
    StaticMap::from_cells(
        (0..32)
            .flat_map(|x| {
                (0..32).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            blocked: false,
                            edges: 15,
                            height: 0,
                            ramp: 0,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_voxel_debris_tumbles_then_settles_without_fading_in_air() {
    let session = crate::app::skirmish::pack::feedback_session();
    let template = session.host.symbols().template("Test_Armor").unwrap().0;
    let cfg = crate::app::skirmish::pack::feedback_visuals(&session.host);
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let mut view = SceneVisuals::load(cfg, &source, flat_map().bounds()).unwrap();
    let cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            entity: Handle(1),
            template,
            pose: Some(pose(16, 16)),
            ability: None,
            warhead: None,
        },
    };
    let mut airborne = None;
    let mut landed = None;
    for tick in [1, 3, 31, 50, 136] {
        let frame = RenderFramePacket {
            frame: tick,
            ..Default::default()
        };
        view.update(
            &frame,
            if tick == 1 {
                std::slice::from_ref(&cue)
            } else {
                &[]
            },
            &[],
        )
        .unwrap();
        let parts = &view.sprites.instances;
        if tick == 136 {
            assert!(parts.is_empty());
            assert_eq!(view.debris.count(), 0);
            continue;
        }
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|s| s.opacity == 1. && !s.pickable));
        let pixels = render(
            &format!("voxel-{tick}"),
            &Geometry::empty(&view.sprites),
            project(16., 16., 0.),
            192,
        );
        assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
        match tick {
            1 => airborne = Some(parts[0].frame.clone()),
            3 => {
                assert!(parts.iter().all(|s| s.position[2] > 0.));
                assert_ne!(airborne.take().unwrap().rgba(), parts[0].frame.rgba());
            }
            _ => {
                assert!(parts.iter().all(|s| s.position[2] == 0.));
                if let Some(before) = &landed {
                    assert!(before == &pixels);
                } else {
                    landed = Some(pixels);
                }
            }
        }
    }
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_explosion_stages_and_damaged_activity() {
    let (host, mut view) = setup();
    view.set_animation_rate(30);
    let center = project(15., 15., 0.);
    for (i, hp) in [51, 50, 25, 51].into_iter().enumerate() {
        let mut f = RenderFramePacket {
            frame: i as u64 + 1,
            ..Default::default()
        };
        for (j, name) in ["GACNST", "GAPOWR", "NAPOWR"].into_iter().enumerate() {
            let dx = j as i64 * 3 - 3;
            let mut entity = runtime_tests::entity(
                20 + j as u64,
                host.symbols().template(name).unwrap().0,
                (15 + dx) << 32,
                (15 - dx) << 32,
            );
            entity.health = Some(engine_render_proto::Gauge {
                current: hp,
                maximum: 100,
            });
            f.entities.push(entity);
        }
        view.update(&f, &[], &[]).unwrap();
        let (cfg, assets) = view.assets.as_mut().unwrap();
        for (e, (start, delay)) in f.entities.iter().zip([(3, 4), (8, 4), (19, 3)]) {
            let active = if hp > 50 {
                "Layer_Activity"
            } else {
                "Layer_ActivityDamaged"
            };
            let layers = cfg.layers(e.template_id);
            let slot = layers.iter().position(|l| l.name == active).unwrap();
            assert_eq!(
                layers[slot].visual.idle.start,
                if hp > 50 { 0 } else { start }
            );
            let layout = layers[slot].visual.idle;
            // These host animations are not normalized. Changing the game
            // speed changes the wall time but never advances the strip early.
            assert_eq!(layout.ticks_per_frame, delay);
            assert!(layers[slot].state.ticks_by_rate.is_none());
            let time = f.frame;
            let expected = assets
                .resolve_layer(
                    cfg,
                    e,
                    slot,
                    VisualPose::Idle {
                        elapsed_frames: time,
                    },
                )
                .unwrap();
            assert!(
                view.sprites
                    .instances
                    .iter()
                    .any(|s| s.entity == e.handle && Arc::ptr_eq(&s.frame, &expected.frame)),
                "{active} {hp} {:?}",
                e.handle
            );
        }
        render(
            &format!("activity-{i}"),
            &Geometry::empty(&view.sprites),
            center,
            576,
        );
    }
    let list = [
        "Anim_InfBlast",
        "Anim_ShellImpact",
        "Anim_IFVImpact",
        "Anim_FlakGroundImpact",
        "Anim_FlakAirImpact",
        "Anim_RetailDeathExplosion",
        "Anim_twlt070",
        "Anim_s_bang48",
        "Anim_s_brnl58",
        "Anim_s_tumu60",
        "TWLT026",
        "TWLT036",
    ];
    let (cfg, assets) = view.assets.as_mut().unwrap();
    for part in 0..4 {
        let mut scene = SpriteScene::default();
        let mut pool = animation_pool::Pool::default();
        for (j, name) in list.iter().enumerate() {
            let index = cfg
                .animations
                .clips
                .iter()
                .position(|a| a.name == *name)
                .unwrap();
            let c = &cfg.animations.clips[index];
            let x = (j % 4) as f32 * 2. - 3.;
            let y = (j / 4) as f32 * 4. - 4.;
            assert_eq!(
                pool.emit(
                    index,
                    100 - (c.duration() * part).div_ceil(4),
                    [15. + x + y, 15. - x + y, 0.],
                    j as u32
                ),
                0
            );
        }
        pool.draw_from(0, 100, cfg, assets, &mut scene).unwrap();
        assert_eq!(scene.instances.len(), list.len());
        let expected = [1., 0.75, 0.5, 0.25][part as usize];
        for (sprite, name) in scene.instances.iter().zip(list) {
            assert_eq!(sprite.opacity, expected, "{name} quarter {part}");
        }
        render(
            &format!("effects-{part}"),
            &Geometry::empty(&scene),
            center,
            512,
        );
    }
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_no_extra_flash_without_a_muzzle_animation() {
    let (host, mut view) = setup();
    let mut f = RenderFramePacket {
        frame: 1,
        ..Default::default()
    };
    let mut cues = Vec::new();
    for (j, (unit, skill)) in [
        ("E2", "M1Carbine"),
        ("FV", "HoverMissile"),
        ("ORCA", "Maverick"),
        ("BEAG", "Maverick2"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 14 + j as i64 * 2;
        let y = 20 - j as i64 * 2;
        let id = host.symbols().template(unit).unwrap().0;
        let handle = 10 + j as u64;
        f.entities
            .push(runtime_tests::entity(handle, id, x << 32, y << 32));
        cues.push(Cue {
            frame: 1,
            sequence: j as u32,
            kind: CueKind::WeaponFired {
                burst_index: 0,
                port: None,
                source: Handle(handle),
                source_template: id,
                ability: host.symbols().ability(skill).unwrap().0,
                source_pose: pose(x, y),
                facing: 0,
                target: None,
                aim: pose(x + 2, y),
            },
        });
    }
    view.update(&f, &cues, &[]).unwrap();
    let camera = Camera {
        center: project(17., 17., 0.),
        zoom: 1.,
        size: [512.; 2],
    };
    let mut g = Geometry::empty(&view.sprites);
    effects::append_effects(
        &mut g,
        &camera,
        &TerrainIndex::new(&TerrainPacket::default()),
        &view,
        1,
    );
    render("no-fallback", &g, camera.center, 512);
    assert!(view.effects.is_empty());
}
