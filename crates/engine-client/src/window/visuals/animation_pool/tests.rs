// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::*;
use super::*;
use engine_assets::{AssetError, SharedBytes};
use engine_map::{StaticMap, TerrainCell};
use engine_render_proto::{Layer, fx::Pose};
use engine_schema::compile_ini;
use std::sync::Arc;

struct Source;
impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = match name {
            "anim.pal" => vec![63; 768],
            "anim.shp" => {
                let mut bytes: Vec<u8> = [0_u16, 1, 1, 2]
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                for offset in [56_u32, 57] {
                    bytes.extend([0_u16, 0, 1, 1].into_iter().flat_map(u16::to_le_bytes));
                    bytes.extend_from_slice(&[0; 12]);
                    bytes.extend_from_slice(&offset.to_le_bytes());
                }
                bytes.extend([1, 2]);
                bytes
            }
            _ => return Ok(None),
        };
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

const RULES: &str = "[Entity:Tank]\nAbilities=Gun\nFootprint=Rect(2,1)\n[Entity:Shell]\n[Ability:Gun]\n[Ability:Silent]\n[Warhead:Blast]\n";
const CONFIG: &str = "[Animation:Hit]\nImage=anim.shp\nPalette=anim.pal\nFrames=2\nTicksPerFrame=1\nOpacity=75\n\
[AnimationBinding:Hit]\nTrigger=ProjectileArrived\nSubject=Shell\nAnimList=Hit\n";

fn fixture(text: &str) -> (VisualConfig, VisualAssets, CellBounds, u32, u32) {
    let compiled = compile_ini("rules.ini", RULES).unwrap();
    let config =
        VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols).unwrap();
    let assets = VisualAssets::load(&config, &Source, AssetLimits::default()).unwrap();
    let map = StaticMap::from_cells(
        (-2..=3)
            .flat_map(|x| {
                (-2..=3).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let shell = compiled.symbols.template("Shell").unwrap().0;
    let tank = compiled.symbols.template("Tank").unwrap().0;
    (config, assets, map.bounds().unwrap(), shell, tank)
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

#[test]
fn authored_stepped_opacity_drives_sprite_and_rejects_invalid_value() {
    let text = CONFIG.replace("Opacity=75", "Opacity=100\nOpacityFade=Steps");
    let (config, mut assets, bounds, shell, _) = fixture(&text);
    let mut pool = animation_pool::Pool::default();
    let cue = Cue {
        frame: 4,
        sequence: 0,
        kind: CueKind::ProjectileArrived {
            projectile: Handle(10),
            template: shell,
            pose: pose(0, 0),
            target: None,
        },
    };
    for (frame_number, cues, expected) in [(4, vec![cue], 1.0), (5, vec![], 0.5)] {
        let frame = RenderFramePacket {
            frame: frame_number,
            ..Default::default()
        };
        let mut scene = SpriteScene::default();
        pool.update(
            &config,
            &mut assets,
            &mut scene,
            Input {
                frame: &frame,
                cues: &cues,
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        assert_eq!(scene.instances[0].opacity, expected);
    }
    assert_eq!(
        (
            opacity(100, true, 0, 13),
            opacity(100, true, 3, 13),
            opacity(100, true, 6, 13),
            opacity(100, true, 8, 13)
        ),
        (1.0, 0.75, 0.5, 0.25)
    );
    assert_eq!(opacity(75, false, 8, 13), 0.75);
    let rules = compile_ini("rules.ini", RULES).unwrap();
    let bad = text.replace("OpacityFade=Steps", "OpacityFade=invalid");
    let err = VisualConfig::compile("visuals.ini", &bad, &rules.rules, &rules.symbols).unwrap_err();
    assert!(err.to_string().contains("OpacityFade must be Steps"));
}

#[test]
fn arrivals_targeted_and_untargeted_start_and_expire_once() {
    let (config, mut assets, bounds, shell, _) = fixture(CONFIG);
    let mut pool = animation_pool::Pool::default();
    let mut scene = SpriteScene::default();
    let frame = RenderFramePacket {
        frame: 4,
        ..Default::default()
    };
    let cues: Vec<_> = [Some(Handle(42)), None]
        .into_iter()
        .enumerate()
        .map(|(sequence, target)| Cue {
            frame: 4,
            sequence: sequence as u32,
            kind: CueKind::ProjectileArrived {
                projectile: Handle(10 + sequence as u64),
                template: shell,
                pose: pose(sequence as i64, 0),
                target,
            },
        })
        .collect();
    assert_eq!(
        pool.update(
            &config,
            &mut assets,
            &mut scene,
            Input {
                frame: &frame,
                cues: &cues,
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds)
            },
        )
        .unwrap(),
        0
    );
    assert_eq!(scene.instances.len(), 2);
    assert!(cues.iter().all(|cue| pool.replaces(cue)));
    assert_eq!(
        pool.take_sounds()
            .iter()
            .filter(|event| event.start)
            .count(),
        2
    );
    let mut scene = SpriteScene::default();
    let frame = RenderFramePacket {
        frame: 6,
        ..Default::default()
    };
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert!(scene.instances.is_empty());
    assert_eq!(
        pool.take_sounds()
            .iter()
            .filter(|event| !event.start)
            .count(),
        2
    );
}

#[test]
fn animation_config_rejects_ignored_fields_and_unobservable_warhead_at_field_line() {
    let compiled = compile_ini("rules.ini", RULES).unwrap();
    for (text, line) in [
        (CONFIG.replace("Frames=2", "Frames=2\nDepthMode=Flat"), 5),
        (CONFIG.replace("Frames=2", "Frames=2\nDepthBias=1"), 5),
        (CONFIG.replace("Frames=2", "Frames=2\nTiles=2"), 5),
        (
            CONFIG.replace("AnimList=Hit", "AnimList=Hit\nDelayStep=1"),
            11,
        ),
        (
            CONFIG.replace("AnimList=Hit", "AnimList=Hit\nWarhead=Blast"),
            11,
        ),
        (
            CONFIG.replace("AnimList=Hit", "AnimList=Hit\nFollow=no"),
            11,
        ),
        (
            CONFIG.replace("AnimList=Hit", "AnimList=Hit\nFollow=yes"),
            11,
        ),
    ] {
        let error = VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols)
            .unwrap_err();
        assert_eq!(error.line, line, "{text}: {error}");
    }
    let attached = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=Attached\nSubject=Tank",
    );
    assert!(
        VisualConfig::compile("visuals.ini", &attached, &compiled.rules, &compiled.symbols).is_ok()
    );
    for value in ["yes", "no"] {
        let text = attached.replace("AnimList=Hit", &format!("AnimList=Hit\nFollow={value}"));
        let error = VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols)
            .unwrap_err();
        assert_eq!(
            (error.line, error.message.as_str()),
            (11, "Follow requires WeaponFired")
        );
    }
    let fired = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=WeaponFired\nSubject=Gun",
    );
    for value in ["yes", "no"] {
        let text = fired.replace("AnimList=Hit", &format!("AnimList=Hit\nFollow={value}"));
        assert!(
            VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols).is_ok()
        );
    }
    let text = fired.replace("AnimList=Hit", "AnimList=Hit\nFollow=invalid");
    let error = VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols)
        .unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (11, "Follow must be yes or no")
    );
}

#[test]
fn muzzle_uses_displayed_pose_and_exact_expiry_frees_capacity() {
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=WeaponFired\nSubject=Gun",
    );
    let (config, mut assets, bounds, _, tank) = fixture(&text);
    let mut pool = Pool {
        instances: (0..MAX_ANIMATIONS)
            .map(|_| Instance {
                clip: 0,
                start: 0,
                position: [0.0; 3],
                owner: None,
                offset: [0.0; 3],
                attached: None,
                started: true,
                sequence: 0,
            })
            .collect(),
        ..Default::default()
    };
    let owner = super::super::runtime_tests::entity(7, tank, 0, 0);
    let frame = RenderFramePacket {
        frame: 2,
        entities: vec![owner],
        ..Default::default()
    };
    let rules = compile_ini("rules.ini", RULES).unwrap();
    let weapon = rules
        .symbols
        .iter()
        .find(|symbol| symbol.kind == engine_schema::RuleKind::Ability && symbol.name == "Gun")
        .unwrap()
        .id;
    let cue = Cue {
        frame: 2,
        sequence: 99,
        kind: CueKind::WeaponFired {
            source: owner.handle,
            source_template: tank,
            ability: weapon,
            source_pose: pose(0, 0),
            facing: 0,
            target: None,
            aim: pose(1, 1),
        },
    };
    let muzzle = Point {
        x: 1_i64 << 32,
        y: 1_i64 << 30,
        z: 0,
    };
    let mut scene = SpriteScene::default();
    let positions = BTreeMap::from([((2, 99), muzzle)]);
    assert_eq!(
        pool.update(
            &config,
            &mut assets,
            &mut scene,
            Input {
                frame: &frame,
                cues: &[cue],
                muzzles: &positions,
                bounds: Some(bounds)
            },
        )
        .unwrap(),
        0
    );
    assert_eq!(scene.instances.len(), 1);
    assert_eq!(scene.instances[0].position, [1.0, 0.25, 0.0]);
    assert!(pool.replaces(&cue));
    let mut outside = cue;
    outside.sequence = 100;
    if let CueKind::WeaponFired {
        ref mut source_pose,
        ..
    } = outside.kind
    {
        *source_pose = pose(20, 20);
    }
    scene.instances.clear();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[outside],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert!(!pool.replaces(&outside));
}

#[test]
fn muzzle_animation_binding_ignores_a_different_ability() {
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=WeaponFired\nSubject=Gun",
    );
    let (config, mut assets, bounds, _, tank) = fixture(&text);
    let rules = compile_ini("rules.ini", RULES).unwrap();
    let owner = super::super::runtime_tests::entity(7, tank, 0, 0);
    let frame = RenderFramePacket {
        frame: 2,
        entities: vec![owner],
        ..Default::default()
    };
    let cue = Cue {
        frame: 2,
        sequence: 1,
        kind: CueKind::WeaponFired {
            source: owner.handle,
            source_template: tank,
            ability: rules.symbols.ability("Silent").unwrap().0,
            source_pose: pose(0, 0),
            facing: 0,
            target: None,
            aim: pose(1, 1),
        },
    };
    let mut pool = Pool::default();
    let mut scene = SpriteScene::default();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[cue],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert!(scene.instances.is_empty());
    assert!(!pool.replaces(&cue));
}

#[test]
fn flat_tiled_and_attached_instances_have_bounded_lifetimes() {
    for (mode, extra, expected) in [("Flat", "", 1), ("Tiled", "Tiles=3\n", 3)] {
        let text = CONFIG.replace("Opacity=75", &format!("Opacity=75\nMode={mode}\n{extra}"));
        let (config, mut assets, bounds, shell, _) = fixture(&text);
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::ProjectileArrived {
                projectile: Handle(1),
                template: shell,
                pose: pose(0, 0),
                target: None,
            },
        };
        let mut pool = Pool::default();
        let mut scene = SpriteScene::default();
        let frame = RenderFramePacket {
            frame: 1,
            ..Default::default()
        };
        pool.update(
            &config,
            &mut assets,
            &mut scene,
            Input {
                frame: &frame,
                cues: &[cue],
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        assert_eq!(scene.instances.len(), expected);
        if expected == 3 {
            let positions: Vec<_> = scene
                .instances
                .iter()
                .map(|item| project(item.position[0], item.position[1], item.position[2])[1])
                .collect();
            assert!(positions[0] > positions[1] && positions[1] > positions[2]);
        }
    }
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=Attached\nSubject=Tank",
    );
    let (config, mut assets, bounds, _, tank) = fixture(&text);
    let mut pool = Pool::default();
    let mut scene = SpriteScene::default();
    let mut owner = super::super::runtime_tests::entity(7, tank, 0, 0);
    let mut frame = RenderFramePacket {
        frame: 1,
        entities: vec![owner],
        ..Default::default()
    };
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances.len(), 1);
    assert_eq!(
        pool.take_sounds()
            .iter()
            .filter(|event| event.start)
            .count(),
        1
    );
    owner.x = 1_i64 << 32;
    frame.frame = 2;
    frame.entities[0] = owner;
    scene.instances.clear();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances[0].position[0], 1.0);
    assert!(pool.take_sounds().is_empty());
    frame.frame = 3;
    frame.entities.clear();
    scene.instances.clear();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert!(scene.instances.is_empty());
    assert_eq!(
        pool.take_sounds()
            .iter()
            .filter(|event| !event.start)
            .count(),
        1
    );
}

#[test]
fn death_footprint_uses_known_warhead_and_delays_each_cell() {
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=EntityDestroyed\nSubject=Tank\nWarhead=Blast\nFootprint=yes\nDelayStep=1",
    );
    let (config, mut assets, bounds, _, tank) = fixture(&text);
    let rules = compile_ini("rules.ini", RULES).unwrap();
    let warhead = rules
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Warhead && s.name == "Blast")
        .unwrap()
        .id;
    let cue = Cue {
        frame: 2,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            entity: Handle(4),
            template: tank,
            pose: Some(pose(0, 0)),
            warhead: Some(warhead),
        },
    };
    let mut pool = Pool::default();
    let mut scene = SpriteScene::default();
    let mut frame = RenderFramePacket {
        frame: 2,
        ..Default::default()
    };
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[cue],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances.len(), 1);
    frame.frame = 3;
    scene.instances.clear();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances.len(), 2);
    assert_ne!(scene.instances[0].position, scene.instances[1].position);
    frame.frame = 4;
    scene.instances.clear();
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            frame: &frame,
            cues: &[],
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances.len(), 1);
}

#[test]
fn same_config_f5_keeps_animation_clock_and_audio_once() {
    let (config, _, bounds, shell, _) = fixture(CONFIG);
    let mut before = SceneVisuals::load(config.clone(), &Source, Some(bounds)).unwrap();
    let cue = Cue {
        frame: 4,
        sequence: 7,
        kind: CueKind::ProjectileArrived {
            projectile: Handle(9),
            template: shell,
            pose: pose(0, 0),
            target: None,
        },
    };
    let mut frame = RenderFramePacket {
        frame: 4,
        ..Default::default()
    };
    before.update(&frame, &[cue], &[]).unwrap();
    let compiled = compile_ini("rules.ini", RULES).unwrap();
    let audio = crate::presentation::audio::AudioConfig::compile("audio.ini", "[Sound:Begin]\nAsset=begin.wav\nDuration=1\n[Sound:End]\nAsset=end.wav\nDuration=1\n[AnimationSound:Hit]\nStart=Begin\nStop=End\n", &compiled.symbols).unwrap();
    let mut scheduler = crate::presentation::audio::AudioScheduler::new(audio.clone());
    let starts = before.take_animation_audio(Some(&audio), 4);
    assert_eq!(scheduler.advance_combined(4, &[], &starts).starts.len(), 1);
    let mut after = SceneVisuals::load(config, &Source, Some(bounds)).unwrap();
    after.copy_transients(&before);
    after.update(&frame, &[], &[]).unwrap();
    assert!(after.take_animation_audio(Some(&audio), 4).is_empty());
    frame.frame = 6;
    after.update(&frame, &[], &[]).unwrap();
    let stops = after.take_animation_audio(Some(&audio), 6);
    assert_eq!(scheduler.advance_combined(6, &[], &stops).starts.len(), 1);
    frame.frame = 7;
    after.update(&frame, &[], &[]).unwrap();
    assert!(after.take_animation_audio(Some(&audio), 7).is_empty());
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_flat_and_tiled_animations_draw_bounded_columns_offscreen() {
    use crate::{
        geometry::{self, CacheStats, StaticGeometry},
        terrain::TerrainIndex,
    };
    use engine_render_proto::TerrainPacket;
    let camera = Camera {
        center: [0.0; 2],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let terrain = TerrainPacket::default();
    let static_geometry = StaticGeometry::new(&terrain, &CacheStats::default());
    let index = TerrainIndex::new(&terrain);
    for (mode, extra, expected) in [("Flat", "", 1), ("Tiled", "Tiles=3\n", 3)] {
        let text = CONFIG.replace("Opacity=75", &format!("Opacity=75\nMode={mode}\n{extra}"));
        let (config, mut assets, bounds, shell, _) = fixture(&text);
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::ProjectileArrived {
                projectile: Handle(1),
                template: shell,
                pose: pose(0, 0),
                target: None,
            },
        };
        let frame = RenderFramePacket {
            frame: 1,
            ..Default::default()
        };
        let mut pool = Pool::default();
        let mut scene = SpriteScene::default();
        pool.update(
            &config,
            &mut assets,
            &mut scene,
            Input {
                frame: &frame,
                cues: &[cue],
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], &scene),
            &Default::default(),
            None,
            &[],
        );
        let pixels = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &geometry,
        ))
        .unwrap();
        let count = (8..=10)
            .filter(|&y| pixels[(y * 20 + 10) * 4] > 100)
            .count();
        assert_eq!(count, expected, "{mode}");
    }
}

#[test]
fn session_host_committed_weapon_and_arrival_start_authored_animations() {
    use crate::app::{
        scenario::SceneFile,
        session::{RuleLayerFile, ScenarioSession},
    };
    let cells = (-3..=5)
        .flat_map(|x| {
            (-3..=5).map(move |y| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let rules = RuleLayerFile::new(
        "combat.ini".into(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/combat.ini"
        ))
        .into(),
    );
    let scene = SceneFile::parse("scene.ini", "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n[Spawn:Target]\nTemplate=FlightTarget\nHouse=1\nCell=2,0\n").unwrap();
    let mut host = ScenarioSession::from_map_with_scene(map, Some(&rules), &scene)
        .unwrap()
        .host;
    host.enable_presentation();
    let text = "[Animation:Hit]\nImage=anim.shp\nPalette=anim.pal\nFrames=2\n[AnimationBinding:Impact]\nTrigger=ProjectileArrived\nSubject=CombatShell\nAnimList=Hit\n[AnimationBinding:Fire]\nTrigger=WeaponFired\nSubject=CombatFireShell\nAnimList=Hit\n";
    let config = VisualConfig::compile("visuals.ini", text, host.rules(), host.symbols()).unwrap();
    let mut visuals = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let spawn = engine_sim::Command::Spawn {
        template: host.symbols().template("CombatShooter").unwrap(),
        house: engine_sim::HouseId(0),
        position: engine_sim::Position {
            x: engine_math::SimFixed::from_bits(1 << 31),
            y: engine_math::SimFixed::from_bits(1 << 31),
        },
    };
    let mut fired = false;
    let mut arrived = false;
    for step in 0..30 {
        host.step(if step == 0 {
            std::slice::from_ref(&spawn)
        } else {
            &[]
        })
        .unwrap();
        let frame = host.snapshot();
        let matching: Vec<_> = frame
            .transient_fx
            .cues
            .iter()
            .filter(|cue| {
                matches!(
                    cue.kind,
                    CueKind::WeaponFired { .. } | CueKind::ProjectileArrived { .. }
                )
            })
            .copied()
            .collect();
        visuals.update(&frame, &matching, &[]).unwrap();
        for cue in &matching {
            if visuals.animation_pool.replaces(cue) {
                fired |= matches!(cue.kind, CueKind::WeaponFired { .. });
                arrived |= matches!(cue.kind, CueKind::ProjectileArrived { .. });
            }
        }
        if fired && arrived {
            break;
        }
    }
    assert!(
        fired && arrived,
        "real committed weapon and arrival cues must both match fired={fired} arrived={arrived}"
    );
}
