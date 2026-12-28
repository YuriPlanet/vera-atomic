// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn bounded_loop_and_reverse_clock() {
    let (config, ..) = fixture(&CONFIG.replace(
        "Frames=2",
        "Frames=2\nLoopEnd=1\nLoopCount=3\nPlayback=Reverse",
    ));
    let clip = &config.animations.clips[0];
    assert_eq!(clip.duration(), 4);
    assert_eq!(
        (0..5).map(|i| clip.stage(i)).collect::<Vec<_>>(),
        [1, 1, 1, 0, 1]
    );
    let c = compile_ini("r", RULES).unwrap();
    for extra in [
        "LoopEnd=3",
        "LoopStart=1\nLoopEnd=1",
        "LoopCount=0",
        "LoopCount=257",
    ] {
        assert!(
            VisualConfig::compile(
                "v",
                &CONFIG.replace("Frames=2", &format!("Frames=2\n{extra}")),
                &c.rules,
                &c.symbols
            )
            .is_err()
        );
    }
}

#[test]
fn directional_strips_end_at_an_independent_tail() {
    let c = compile_ini("r", RULES).unwrap();
    let cfg = VisualConfig::compile("v", include_str!("burn.ini"), &c.rules, &c.symbols).unwrap();
    let clip = &cfg.animations.clips[0];
    for d in 0..8 {
        let (stage, start) = clip.sample(0, d, [0.; 3]);
        assert_eq!(stage, d as u64 * 6);
        assert_eq!(clip.sample(17, d, [0.; 3]).0, stage + 5);
        let (stage, end) = clip.sample(36, d, [0.; 3]);
        assert_eq!(stage, 49);
        assert_ne!(start, end);
        assert_eq!(clip.sample(clip.duration() - 1, d, [0.; 3]), (107, end));
    }
}

#[test]
fn flight_trail_uses_previous_position_once_then_outlives_handle() {
    use crate::window::visuals::runtime_tests::entity;
    let text = include_str!("smoke.ini")
        .replace("smokey2", "anim")
        .replace("Frames=20", "Frames=2");
    let (cfg, mut assets, bounds, id, _) = fixture(&text);
    let mut pool = Pool::default();
    for (now, key, x, n) in [
        (1, 1, 0, 0),
        (2, 1, 1, 1),
        (2, 1, 1, 1),
        (3, 0, 0, 1),
        (4, 2, 1, 0),
        (5, 2, 0, 0),
        (6, 2, 1, 1),
        (7, 2, 2, 0),
        (8, 3, 1, 0),
        (9, 3, 10, 0),
        (10, 3, 0, 0),
    ] {
        let frame = RenderFramePacket {
            observer: Some(u32::from(now >= 7)),
            frame: now,
            entities: if key == 0 {
                vec![]
            } else {
                vec![entity(key, id, x << 32, 0)]
            },
            ..Default::default()
        };
        let mut scene = SpriteScene::default();
        let observation = pool.begin(&cfg, &frame, None);
        pool.update(
            &cfg,
            &mut assets,
            &mut scene,
            Input {
                observation,
                cues: &[],
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        assert_eq!(scene.instances.len(), n, "frame {now}");
        if n > 0 {
            assert_eq!(scene.instances[0].position, [0., 0., 0.25]);
        }
    }
    let c = compile_ini("r", RULES).unwrap();
    for cmd in ["Interval=0", "Interval=601", "Interval=-1"] {
        assert!(
            VisualConfig::compile("v", &text.replace("Interval=2", cmd), &c.rules, &c.symbols)
                .is_err()
        );
    }
}

#[test]
#[ignore = "requires original SHP and palette files"]
fn retail_animated_run_and_trail_resolve_each_frame() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    let rules = compile_ini("r", RULES).unwrap();
    for text in [include_str!("smoke.ini"), include_str!("burn.ini")] {
        let cfg = VisualConfig::compile("v", text, &rules.rules, &rules.symbols).unwrap();
        let mut assets = VisualAssets::load(&cfg, &source, AssetLimits::default()).unwrap();
        let clip = &cfg.animations.clips[0];
        for tick in 0..clip.duration() {
            for d in 0..8 {
                let (stage, _) = clip.sample(tick, d, [0.; 3]);
                assets.animation_frame(&cfg, 0, stage).unwrap();
            }
        }
    }
}

#[test]
fn death_substitution_is_exclusive_and_does_not_change_additive_bindings() {
    let effect = "[AnimationBinding:Extra]\nTrigger=EntityDestroyed\nSubject=Tank\nWarhead=Blast\nAnimList=Hit\n";
    for replace in [false, true] {
        let mut text =
            format!("{CONFIG}{effect}[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\n");
        if replace {
            text.push_str("DeathWarhead.Blast=Animation(Hit)\n");
        }
        let (cfg, mut assets, bounds, _, id) = fixture(&text);
        let warhead = cfg.animations.bindings.iter().find_map(|b| b.warhead);
        assert_eq!(
            cfg.animations.death_replacement(id, warhead).is_some(),
            replace
        );
        assert!(cfg.animations.death_replacement(id, None).is_none());
        let mut pool = Pool::default();
        for now in 1..=3 {
            let cue = Cue {
                frame: now,
                sequence: 0,
                kind: CueKind::EntityDestroyed {
                    contact_source: None,
                    template: id,
                    entity: Handle(now),
                    warhead,
                    ability: None,
                    pose: Some(pose(0, 0)),
                },
            };
            let mut scene = SpriteScene::default();
            let frame = RenderFramePacket {
                frame: now,
                ..Default::default()
            };
            let input = Input {
                observation: pool.begin(&cfg, &frame, None),
                cues: std::slice::from_ref(&cue),
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            };
            assert_eq!(
                pool.update(&cfg, &mut assets, &mut scene, input).unwrap(),
                0
            );
            assert_eq!(scene.instances.len(), now.min(2) as usize);
            assert!(pool.replaces(&cue));
        }
    }
}

#[test]
fn sheet_fragment_emits_once_per_tick_and_replaces_itself_on_landing() {
    for birth in [0_u64, 1] {
        let text = format!(
            "{CONFIG}[FragmentMotion:Pop]\nSpread=Axes\nHorizontal=1\nVertical=2,2\nGravity=1.4\nLift=10\nTicks=300\n[FragmentSet:Bits]\nHit=Pop,1,1,Hit,Hit,2\n\
        [VisualEffects:Tank]\nDebris.Trigger=EntityDestroyed\nDebris.Set=Bits\nDebris.MinCount=1\nDebris.Count=1\n"
        );
        let (cfg, _, bounds, _, tank) = fixture(&text);
        let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
        let terrain = TerrainIndex::new(&engine_render_proto::TerrainPacket {
            cells: vec![engine_render_proto::Cell {
                x: 1,
                y: 1,
                height: 0,
                blocked: false,
            }],
        });
        let mut center = pose(1, 1);
        center.position.x += 1 << 31;
        center.position.y += 1 << 31;
        let cue = Cue {
            frame: birth,
            sequence: 1,
            kind: CueKind::EntityDestroyed {
                contact_source: None,
                template: tank,
                entity: Handle(7),
                ability: None,
                warhead: None,
                pose: Some(center),
            },
        };
        let mut entry_tick = None;
        // Launch z=10, velocity=2, per-tick gravity=1.4. Landing is tick five.
        for (now, count) in [
            (0, 1),
            (1, if birth == 0 { 1 } else { 2 }),
            (2, 2),
            (2, 2),
            (3, 2),
            (4, 2),
            (5, if birth == 0 { 2 } else { 1 }),
            (5, if birth == 0 { 2 } else { 1 }),
            (6, 1),
            (7, 0),
        ] {
            let frame = RenderFramePacket {
                frame: birth + now,
                ..Default::default()
            };
            let cues = if now == 0 {
                std::slice::from_ref(&cue)
            } else {
                &[]
            };
            let dropped = view
                .update_with_terrain(&frame, cues, &[], Some(&terrain), None)
                .unwrap();
            assert_eq!(dropped, 0);
            let starts = view
                .animation_pool
                .take_sounds()
                .into_iter()
                .filter(|e| e.start)
                .count();
            let trail = (1..5).contains(&now) && (birth + now).is_multiple_of(2) && cues.is_empty();
            let expected = usize::from((now == 5 || trail) && entry_tick != Some(now));
            assert_eq!(starts, expected, "start {now}");
            entry_tick = Some(now);
            assert_eq!(view.sprites.instances.len(), count, "tick {now}");
            assert_eq!(
                view.sprites
                    .instances
                    .iter()
                    .filter(|s| s.position[2] == 0.)
                    .count(),
                usize::from(matches!(now, 5 | 6)),
                "landing tick {now}"
            );
        }
        assert_eq!(view.debris.count(), 0);
        assert_eq!(view.animation_pool.len(), 0);
    }
}

#[test]
fn rate_table_validates_all_cadences_and_bounds_landing_lifetime() {
    let text = CONFIG.replace("TicksPerFrame=1", "TicksByRate=1,1,1,1,1,2");
    let (cfg, _, bounds, ..) = fixture(&text);
    let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
    for (rate, expected) in [(15, 2), (60, 4), (30, 2)] {
        view.set_animation_rate(rate);
        let clip = &view.assets.as_ref().unwrap().0.animations.clips[0];
        assert_eq!(clip.duration(), expected);
        assert_eq!(clip.stage(1), u64::from(rate != 60));
    }
    let compiled = compile_ini("r", RULES).unwrap();
    let overlong = format!("{text}[FragmentMotion:Pop]\nSpread=Axes\nHorizontal=1\nVertical=2,2\nGravity=1.4\nLift=10\nTicks=300\n[FragmentSet:Bits]\nHit=Pop,1,1,Hit\n")
        .replace("1,1,1,1,1,2", "1,2,3,4,5,301");
    assert!(VisualConfig::compile("v", &overlong, &compiled.rules, &compiled.symbols).is_err());
    for bad in [
        "TicksByRate=1,2",
        "TicksByRate=1,2,3,4,0,6",
        "TicksByRate=1,2,3,4,5,601",
        "TicksByRate=1,2,3,4,5,6\nTicksPerFrame=1",
    ] {
        let base = CONFIG.replace("TicksPerFrame=1", bad);
        assert!(
            VisualConfig::compile("v", &base, &compiled.rules, &compiled.symbols).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn fixed_host_uses_aim_for_directional_offset_and_flash_is_optional() {
    let rules = compile_ini("r", RULES).unwrap();
    let gun = rules.symbols.ability("Gun").unwrap().0;
    let body = "[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nAnchor=0,0\nFireFLH.Gun=64,0,0\n";
    let ring = "[AnimationBinding:Ring]\nTrigger=WeaponFired\nSubject=Gun\nSelection=Facing\nAnimList=Hit,Hit,Hit,Hit,Hit,Hit,Hit,Hit\n";
    let (cfg, _, bounds, _, template) = fixture(&format!("{CONFIG}{body}{ring}"));
    let cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: Handle(1),
            source_template: template,
            ability: gun,
            source_pose: pose(0, 0),
            facing: 0,
            target: None,
            aim: pose(0, 1),
        },
    };
    let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
    view.update(
        &RenderFramePacket {
            frame: 1,
            ..Default::default()
        },
        std::slice::from_ref(&cue),
        &[],
    )
    .unwrap();
    assert_eq!(view.sprites.instances[0].position, [0., 0.25, 0.]);
    let target =
        "[AnimationBinding:Impact]\nTrigger=WeaponFired\nSubject=Gun\nOrigin=Aim\nAnimList=Hit\n";
    let (cfg, ..) = fixture(&format!("{CONFIG}{body}{target}"));
    let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
    view.update(
        &RenderFramePacket {
            frame: 1,
            ..Default::default()
        },
        std::slice::from_ref(&cue),
        &[],
    )
    .unwrap();
    assert_eq!(view.sprites.instances[0].position, [0., 1., 0.]);
    assert!(
        VisualConfig::compile(
            "v",
            &format!("{CONFIG}{target}Follow=yes\n"),
            &rules.rules,
            &rules.symbols
        )
        .is_err()
    );
    for (key, n) in [("", 1), ("FallbackFlash=yes", 1), ("FallbackFlash=no", 0)] {
        let (cfg, ..) = fixture(&format!("{CONFIG}{body}{key}\n"));
        let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
        view.update(
            &RenderFramePacket {
                frame: 1,
                ..Default::default()
            },
            std::slice::from_ref(&cue),
            &[],
        )
        .unwrap();
        assert_eq!(view.effects.len(), n);
    }
    assert!(
        VisualConfig::compile(
            "v",
            &format!("{body}FallbackFlash=maybe\n"),
            &rules.rules,
            &rules.symbols
        )
        .is_err()
    );
}

#[test]
fn sheet_landing_uses_live_rate_and_does_not_reuse_obsolete_clip_ids() {
    let text = format!(
        "{CONFIG}[FragmentMotion:Pop]\nSpread=Axes\nHorizontal=1\nVertical=2,2\nGravity=1.4\nLift=10\nTicks=300\n[FragmentSet:Bits]\nHit=Pop,1,1,Hit\n\
         [VisualEffects:Tank]\nDebris.Trigger=EntityDestroyed\nDebris.Set=Bits\n\
         Debris.MinCount=1\nDebris.Count=1\n"
    )
    .replace("TicksPerFrame=1", "TicksByRate=1,1,1,1,1,2");
    let (cfg, _, bounds, _, tank) = fixture(&text);
    let mut view = SceneVisuals::load(cfg.clone(), &Source, Some(bounds)).unwrap();
    let cue = Cue {
        frame: 0,
        sequence: 3,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            template: tank,
            entity: Handle(7),
            ability: None,
            warhead: None,
            pose: Some(pose(1, 1)),
        },
    };
    view.update(&RenderFramePacket::default(), &[cue], &[])
        .unwrap();
    view.set_animation_rate(60);
    let mut compatible = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
    compatible.copy_transients(&view);
    let mut removed = SceneVisuals::new(Some(bounds));
    removed.copy_transients(&view);
    assert_eq!(removed.debris.count(), 0);
    for now in 1..=9 {
        if now == 8 {
            // The landing animation already reached frame two at tick 7.
            let last = compatible.sprites.instances[0].frame.clone();
            compatible.set_animation_rate(15);
            compatible
                .update(
                    &RenderFramePacket {
                        frame: 7,
                        ..Default::default()
                    },
                    &[],
                    &[],
                )
                .unwrap();
            assert!(std::sync::Arc::ptr_eq(
                &last,
                &compatible.sprites.instances[0].frame
            ));
            compatible.set_animation_rate(60);
        }
        compatible
            .update(
                &RenderFramePacket {
                    frame: now,
                    ..Default::default()
                },
                &[],
                &[],
            )
            .unwrap();
        if (5..9).contains(&now) {
            assert_eq!(compatible.sprites.instances[0].position[2], 0.);
        }
        assert_eq!(
            compatible.debris.count(),
            usize::from(now < 9),
            "tick {now}"
        );
    }
}

#[test]
fn trail_candidates_advance_once_per_emission_slot() {
    use crate::window::visuals::runtime_tests::entity;
    let text = "[Animation:A]\nImage=anim.shp\nPalette=anim.pal\nFrames=1\n\
        [Animation:B]\nImage=anim.shp\nPalette=anim.pal\nFrames=1\n\
        [AnimationBinding:Smoke]\nTrigger=FlightTrail\nSubject=Shell\nInterval=2\nAnimList=A,B\n";
    let (cfg, mut assets, bounds, id, _) = fixture(text);
    let mut pool = Pool::default();
    let mut clips = Vec::new();
    for now in [1, 2, 2, 3, 4, 5, 6] {
        let frame = RenderFramePacket {
            frame: now,
            entities: vec![entity(2, id, ((now % 2) as i64) << 32, 0)],
            ..Default::default()
        };
        let observation = pool.begin(&cfg, &frame, None);
        pool.update(
            &cfg,
            &mut assets,
            &mut SpriteScene::default(),
            Input {
                observation,
                cues: &[],
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        if now % 2 == 0 {
            assert_eq!(pool.len(), 1);
            clips.push(pool.instances[0].clip);
        }
    }
    assert_eq!(clips[0], clips[1]);
    assert_ne!(clips[1], clips[2]);
    assert_eq!(clips[0], clips[3]);
}

#[test]
fn switching_animation_rate_preserves_visible_stage_and_terminal_tick() {
    let text = CONFIG.replace("TicksPerFrame=1", "TicksByRate=1,1,1,1,1,2");
    let (cfg, _, bounds, _, _) = fixture(&text);
    let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
    view.set_animation_rate(15);
    view.animation_pool.emit(0, 0, [1., 1., 0.], 0);
    let mut draw = |frame, rate| {
        view.set_animation_rate(rate);
        view.update(
            &RenderFramePacket {
                frame,
                ..Default::default()
            },
            &[],
            &[],
        )
        .unwrap();
        view.sprites.instances.first().map(|i| i.frame.clone())
    };
    let first = draw(0, 15).unwrap();
    let second = draw(1, 15).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&first, &second));
    for (tick, rate) in [(1, 60), (1, 15), (1, 60), (2, 60)] {
        assert!(
            std::sync::Arc::ptr_eq(&second, &draw(tick, rate).unwrap()),
            "{tick} at {rate}"
        );
    }
    assert!(draw(3, 60).is_none());
}

#[test]
fn animation_display_layer_is_independent_of_projection_and_rejects_typos() {
    use crate::sprite::DisplayBand::*;
    for (fields, expected) in [
        ("", Air),
        ("Mode=Flat", Ground),
        ("DisplayLayer=Ground", Ground),
        ("DisplayLayer=Surface", Surface),
        ("DisplayLayer=Top", Top),
    ] {
        let (cfg, mut assets, ..) =
            fixture(&CONFIG.replace("Frames=2", &format!("Frames=2\n{fields}")));
        let mut scene = SpriteScene::default();
        let mut pool = Pool::default();
        pool.emit(0, 0, [0.; 3], 0);
        pool.draw_from(0, 0, &cfg, &mut assets, &mut scene).unwrap();
        let s = &scene.instances[0];
        assert_eq!(s.band, expected);
        assert!(s.pick_through && !s.frame.writes_depth());
    }
    let c = compile_ini("r", RULES).unwrap();
    assert!(
        VisualConfig::compile(
            "test",
            &CONFIG.replace("Frames=2", "Frames=2\nDisplayLayer=Sky"),
            &c.rules,
            &c.symbols
        )
        .is_err()
    );
}
