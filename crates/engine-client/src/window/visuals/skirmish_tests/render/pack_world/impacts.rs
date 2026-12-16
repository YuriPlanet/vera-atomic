// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::beams::spawn;
use super::*;

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_skirmish_rhino_shell_contact() {
    let (mut w, actor) = duel("HTNK", |_| {});
    let shell = w.host.symbols().template("RhinoShell").unwrap().0;
    let mut fire = None;
    let mut impact = None;
    let mut target = None;
    let mut clip_frames = Vec::new();
    let mut visible = Vec::new();
    let mut reports = 0;
    let mut pulse = Vec::new();
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for i in 0..42 {
        if i == 5 {
            target = Some(spawn(&mut w, "SMCV", OPPONENT, [10, 5]))
        } else {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        for c in &w.frame.transient_fx.cues {
            match c.kind {
                CueKind::WeaponFired { source, .. } if source == actor => {
                    assert_eq!(fire.replace(i), None)
                }
                CueKind::ProjectileArrived { template, .. } if template == shell => {
                    assert!(impact.replace(i).is_none());
                }
                _ => (),
            }
        }
        let capture = recording || impact.is_some_and(|t| i - t < 13);
        w.visuals
            .update_with_terrain(
                &w.frame,
                &w.frame.transient_fx.cues,
                &[],
                Some(&w.index),
                Some(&w.host),
            )
            .unwrap();
        for s in w.visuals.animation_pool.take_sounds() {
            if s.name == "ShellImpact" && s.start {
                reports += 1;
                assert_eq!(Some(i), impact);
            }
        }
        if !capture {
            continue;
        }
        let pixels = w.render_scene();
        capture::png("rhino", &format!("{i:02}"), [800, 568], &pixels);
        if let Some(t) = impact
            && i - t < 13
        {
            let dark = w.render_with_lights(false);
            pulse.push(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dark.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count(),
            );
            let (config, assets) = w.visuals.assets.as_mut().unwrap();
            let clip = config
                .animations
                .clips
                .iter()
                .position(|c| c.name == "ShellImpact")
                .unwrap();
            let resolved = assets.resolve_animation(config, clip, i - t).unwrap();
            let sprites = w.visuals.sprites.instances.clone();
            let same = |s: &crate::sprite::SpriteInstance| {
                std::sync::Arc::ptr_eq(&s.frame, &resolved.frame)
            };
            let matched = sprites.iter().filter(|s| same(s)).count();
            clip_frames.push(matched);
            w.visuals.sprites.instances.retain(|s| !same(s));
            let without = w.render_scene();
            visible.push(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(without.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count(),
            );
            w.visuals.sprites.instances = sprites;
        }
    }
    let (hp, max) = w.host.sim().health(target.unwrap()).unwrap();
    assert_eq!((fire, impact), (Some(5), Some(19)));
    assert_eq!((hp, max), (910, 1000));
    eprintln!("lit pixels {pulse:?}, sprite diff {visible:?}");
    assert_eq!(&pulse[10..], &[0; 3]);
    assert!(pulse[2] > pulse[0] && pulse[2] > pulse[9]);
    assert!(visible.iter().all(|&n| n > 0));
    assert_eq!(reports, 1);
    assert_eq!(clip_frames, [1; 13]);
    assert!(visible.iter().max().copied().unwrap_or(0) > 500);
}

const BATTLE: &str = "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n";

fn duel(unit: &str, edit: impl FnOnce(&mut String)) -> (World, Handle) {
    let mut w = World::with_visuals(BATTLE, "SMCV", "DeploySoviet", "NACNST", edit);
    w.host.enable_presentation();
    let actor = Handle(spawn(&mut w, unit, PLAYER, [5, 5]).to_wire());
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let body = w.frame.entities.iter().find(|e| e.handle == actor).unwrap();
    w.camera.center = project(
        body.x as f32 / crate::Q32 as f32 + 2.5,
        body.y as f32 / crate::Q32 as f32,
        body.z as f32 / crate::Q32 as f32,
    );
    w.camera.center[1] -= 25.;
    w.camera.zoom = 3.;
    w.camera.size = [800., 568.];
    (w, actor)
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_skirmish_hit_infantry_clip() {
    use crate::window::visuals::Shape;
    let mut w = World::match_view(BATTLE, "SMCV", "DeploySoviet", "NACNST");
    w.host.enable_presentation();
    // The victim must have been observed *before* a lethal instant shot.
    spawn(&mut w, "SMCV", PLAYER, [11, 9]);
    let victim = Handle(spawn(&mut w, "ENGINEER", OPPONENT, [10, 5]).to_wire());
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let e = w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == victim)
        .unwrap();
    w.camera.center = project(
        e.x as f32 / crate::Q32 as f32 - 2.5,
        e.y as f32 / crate::Q32 as f32,
        e.z as f32 / crate::Q32 as f32,
    );
    let impact_center = project(
        e.x as f32 / crate::Q32 as f32,
        e.y as f32 / crate::Q32 as f32,
        e.z as f32 / crate::Q32 as f32,
    );
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    w.camera.center[1] -= 25.;
    w.camera.zoom = 3.;
    w.camera.size = [800., 568.];
    let mut deaths = 0;
    let mut visible = Vec::new();
    let mut logs = Vec::new();
    let mut spread = 0.;
    let mut gas_frames = 0;
    let mut delta = Vec::new();
    let mut death_frame = None;
    for i in 0..150 {
        if i == 5 {
            spawn(&mut w, "VIRUS", PLAYER, [5, 5]);
        } else {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        for c in &w.frame.transient_fx.cues {
            if let CueKind::EntityDestroyed { entity, .. } = c.kind
                && entity == victim
            {
                deaths += 1;
                death_frame = Some(i);
            }
        }
        let p = if recording || i < 41 || [77, 127].contains(&i) {
            w.draw("infantry-hit", &format!("{i:03}"))
        } else {
            w.visuals
                .update_with_terrain(
                    &w.frame,
                    &w.frame.transient_fx.cues,
                    &[],
                    Some(&w.index),
                    Some(&w.host),
                )
                .unwrap();
            vec![]
        };
        let gas = w
            .visuals
            .effects
            .iter()
            .filter_map(|effect| {
                let Shape::Particle {
                    origin,
                    motion: Some(ref state),
                    ..
                } = effect.shape
                else {
                    return None;
                };
                if state.key.0 != victim || w.frame.frame < effect.frame {
                    return None;
                }
                assert!((1050..=2098).contains(&effect.duration));
                Some(origin)
            })
            .collect::<Vec<_>>();
        if death_frame.is_some_and(|at| i >= at + 17) {
            assert_eq!(gas.len(), 3);
            gas_frames += 1;
            let dx = gas[1][0] - gas[0][0];
            let dy = gas[1][1] - gas[0][1];
            spread = f32::max(spread, dx.hypot(dy));
            if [37, 77, 127].contains(&i) {
                let (config, assets) = w.visuals.assets.as_mut().unwrap();
                let clip = config
                    .animations
                    .clips
                    .iter()
                    .position(|c| c.name == "VirusCloud")
                    .unwrap();
                let sprite = assets
                    .resolve_animation(config, clip, (i - death_frame.unwrap() - 17) % 80)
                    .unwrap();
                let saved = w.visuals.sprites.instances.clone();
                w.visuals
                    .sprites
                    .instances
                    .retain(|s| !std::sync::Arc::ptr_eq(&s.frame, &sprite.frame));
                assert_eq!(w.visuals.sprites.instances.len() + 3, saved.len());
                let diff = w.render_scene();
                w.visuals.sprites.instances = saved;
                delta.push(
                    p.as_chunks::<4>()
                        .0
                        .iter()
                        .zip(diff.as_chunks::<4>().0.iter())
                        .filter(|(a, b)| a != b)
                        .count(),
                );
            }
        } else {
            assert!(gas.is_empty())
        }

        for event in w.visuals.animation_pool.take_sounds() {
            if event.start {
                logs.push((i, event.name));
            }
        }
        if deaths > 0 && visible.len() < 35 {
            let (config, assets) = w.visuals.assets.as_mut().unwrap();
            let clip = config
                .animations
                .clips
                .iter()
                .position(|c| c.name == "InfVirus")
                .unwrap();
            let resolved = assets
                .resolve_animation(config, clip, visible.len() as u64)
                .unwrap();
            let sprites = w.visuals.sprites.instances.clone();
            w.visuals
                .sprites
                .instances
                .retain(|s| !std::sync::Arc::ptr_eq(&s.frame, &resolved.frame));
            assert_eq!(w.visuals.sprites.instances.len() + 1, sprites.len());
            let diff = w.render_scene();
            w.visuals.sprites.instances = sprites;
            visible.push(p != diff);
        }
        if recording && i % 15 == 0 {
            let close = w.camera;
            w.camera.center = impact_center;
            w.camera.zoom = 1.4;
            capture::png(
                "sequence",
                &format!("{i:04}"),
                [800, 568],
                &w.render_scene(),
            );
            w.camera = close;
        }
    }
    eprintln!("on death: {logs:?}, visible phases {visible:?}");
    eprintln!("gas ticks {gas_frames}, spread {spread}, changed pixels {delta:?}");
    assert!(
        gas_frames > 110 && delta.len() == 3 && delta.into_iter().all(|n| n > 0) && spread > 0.
    );

    assert_eq!(deaths, 1);
    assert_eq!(
        logs.iter().filter(|(_, name)| name == "InfVirus").count(),
        1
    );
    assert_eq!(visible.len(), 35);
    assert!(visible.iter().all(|&v| v));
    w.camera.center = impact_center;
    w.camera.zoom = 1.4;
    let mut active = 3;
    let mut transitions = Vec::new();
    for i in 150..=2145 {
        w.host.step(&[]).unwrap();
        if i % 15 != 0 {
            continue;
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        w.visuals
            .update_with_terrain(
                &w.frame,
                &w.frame.transient_fx.cues,
                &[],
                Some(&w.index),
                Some(&w.host),
            )
            .unwrap();
        let count = w
            .visuals
            .effects
            .iter()
            .filter(|e| matches!(&e.shape,Shape::Particle{motion:Some(m),..} if m.key.0==victim))
            .count();
        assert!(count <= active);
        if count != active {
            active = count;
            transitions.push((i, active));
        }
        if i < 1022 {
            assert_eq!(active, 3);
        }
        if recording {
            capture::png(
                "sequence",
                &format!("{i:04}"),
                [800, 568],
                &w.render_scene(),
            );
        }
        if active == 0 {
            break;
        }
    }
    eprintln!("live cloud count at 15 tick samples {transitions:?}");
    assert_eq!(active, 0);
}

// The live roster has no rail shot. Change only the visual binding of an
// observed hit in this fixture; the pack's weapon and damage stay untouched.
#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_skirmish_span_burst_is_tied_to_one_observed_shot() {
    use crate::window::visuals::Shape;
    let (mut w, _) = duel("SREF", |ini| {
        *ini = ini.replace(
            "FireEffect.SREFPrimary=PrismMobile",
            "FireEffect.SREFPrimary=Trace",
        );
        ini.push_str("[BeamVisual:Trace]\n@Preset=YRRailTrace\n[Emitter:SREF:Helix]\n@Preset=YRRailParticles\nOnBeam=Trace\n");
    });
    let mut shots = 0;
    let mut born = None;
    let count = |w: &World| {
        w.visuals
            .effects
            .iter()
            .filter(|e| matches!(e.shape, Shape::Particle { .. }))
            .count()
    };
    let limit = crate::window::visuals::MAX_ACTIVE_EFFECTS;
    let mut peak = 0;
    let mut largest_delta = 0;
    for i in 0..85 {
        if i == 5 {
            spawn(&mut w, "SMCV", OPPONENT, [10, 5]);
        } else {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        if w.frame
            .transient_fx
            .cues
            .iter()
            .any(|c| matches!(c.kind, CueKind::WeaponFired { .. }))
        {
            shots += 1;
            born.get_or_insert(i);
        }
        let pixels = w.draw("span", &format!("{i:02}"));
        peak = peak.max(count(&w));
        if let Some(t) = born {
            if i == t || i == t + 11 {
                let effects = w.visuals.effects.clone();
                w.visuals
                    .effects
                    .retain(|e| !matches!(e.shape, Shape::Particle { .. }));
                let without = w.render_scene();
                let delta = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(without.as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a != b)
                    .count();
                largest_delta = largest_delta.max(delta);
                w.visuals.effects = effects;
                assert!(delta > 0, "no visible dots at {i}");
            }
            if i == t + 70 {
                break;
            }
        }
    }
    eprintln!("helix {born:?}, peak {peak}, changed pixels {largest_delta}");
    assert_eq!(shots, 1);
    assert!(peak > 90 && peak < limit);
    assert_eq!(count(&w), 0);
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_skirmish_stream_and_gas_profiles() {
    use crate::window::visuals::Shape;
    let (mut w, _) = duel("SREF", |ini| {
        ini.push_str(
            r#"[Animation:Cloud]
@Preset=YRGasClip
[Animation:Stream]
@Preset=YRStreamClip
[Emitter:SMCV:Sample]
Mode=Point
Animation=Cloud
Period=600
Lifetime=112
Velocity=0,0,0
[Emitter:SREF:Sample]
@Preset=YRStream
Offset=0,0,128
Animation=Stream
"#,
        )
    });
    let source = one(&w.host, PLAYER, "SREF");
    let mut peak = 0;
    let mut painted = false;
    for i in 0..60 {
        match i {
            5 => {
                spawn(&mut w, "SMCV", PLAYER, [10, 5]);
            }
            6 => {
                w.host
                    .step(&[Command::ForceAttack {
                        house: PLAYER,
                        entities: vec![source],
                        target: AbilityTarget::Cell(cell(w.anchor.x + 10, w.anchor.y + 5)),
                    }])
                    .unwrap();
            }
            36 => {
                w.host
                    .step(&[Command::Stop {
                        house: PLAYER,
                        entities: vec![source],
                    }])
                    .unwrap();
            }
            _ => {
                w.host.step(&[]).unwrap();
            }
        };
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let pixels = w.draw("cloud", &format!("{i:02}"));
        let count=w.visuals.effects.iter().filter(|e|matches!(&e.shape,Shape::Particle{motion:Some(m),..}if m.spec.animation.is_some())).count();
        peak = peak.max(count);
        if i == 28 {
            let (config, assets) = w.visuals.assets.as_mut().unwrap();
            let clip = config
                .animations
                .clips
                .iter()
                .position(|c| c.name == "Cloud")
                .unwrap();
            let resolved = assets.resolve_animation(config, clip, 23).unwrap();
            let sprites = w.visuals.sprites.instances.clone();
            w.visuals
                .sprites
                .instances
                .retain(|s| !std::sync::Arc::ptr_eq(&s.frame, &resolved.frame));
            painted = w.render_scene() != pixels;
            w.visuals.sprites.instances = sprites;
        }
    }
    eprintln!("cloud painted={painted} peak={peak}");
    assert!(painted);
    assert!(peak >= 5);
}
