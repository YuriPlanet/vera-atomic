// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A shared-target line is live, authorized state. A transient weapon cue,
//! the presence of an aircraft or a private order alone is insufficient.
mod charge;
mod temporal;
use super::*;

fn marks(w: &World) -> usize {
    w.visuals
        .frame_beams
        .iter()
        .filter(|(_, style, _)| style.marker > 0)
        .count()
}

fn marked_parts(w: &World, target: EntityId) -> usize {
    let mut sprites = w.visuals.sprites.clone();
    w.visuals
        .target_marks
        .apply(w.visuals.config().unwrap(), &mut sprites, w.frame.frame);
    let mut count = 0;
    for part in &sprites.instances {
        if part.color_mask != [0; 3] {
            assert_eq!(part.entity, Handle(target.to_wire()));
            assert_eq!(part.color_mask, [192, 0, 0]);
            assert!(!part.frame.darken() && !part.frame.unlit && !part.frame.depth_only);
            count += 1;
        }
    }
    count
}

fn sample(w: &mut World) {
    w.visuals
        .update_with_terrain(
            &w.frame,
            &w.frame.transient_fx.cues,
            &[],
            Some(&w.index),
            Some(&w.host),
        )
        .unwrap();
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_shared_aim_uses_live_muzzle_and_withdraws_on_stop() {
    let mut w = battlefield();
    let target = place(&mut w, "NAPOWR", [4, 3]);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let source = spawn(&mut w, "BORIS", OPPONENT, [10, 5]);
    let team = w.host.symbols().template("BPLN").unwrap();
    let order = Command::ForceAttack {
        house: OPPONENT,
        entities: vec![source],
        target: AbilityTarget::Entity(target),
    };
    focus(&mut w, target);
    w.camera.center[0] += 64.;
    w.camera.center[1] += 36.;
    let mut wave = 0;
    for tick in 0..25 {
        w.host
            .step(if tick == 0 {
                std::slice::from_ref(&order)
            } else {
                &[]
            })
            .unwrap();
        w.frame = w.host.snapshot_for(OPPONENT, None);
        sample(&mut w);
        let n = w
            .host
            .sim()
            .entities()
            .filter(|&id| w.host.sim().template(id) == Some(team))
            .count();
        assert_eq!(
            marks(&w),
            usize::from(n > 0),
            "tick {tick}, {n} committed members"
        );
        assert_eq!(
            marked_parts(&w, target) > 0,
            n > 0,
            "target tint at tick {tick}"
        );
        wave = wave.max(n);
    }
    assert_eq!(wave, 2);
    let &(line, style, _) = w
        .visuals
        .frame_beams
        .iter()
        .find(|(_, style, _)| style.marker > 0)
        .unwrap();
    assert_eq!(style.core, [255, 25, 25]);
    assert_eq!(
        (style.solid, style.width, style.marker, style.drift),
        (true, 1, 4, 15)
    );
    let sim = w.host.sim();
    let center = sim.footprint_center_position(target).unwrap();
    let p = sim.position(source).unwrap();
    let one = |x: i64| (x as f64 / 4_294_967_296.) as f32;
    assert_eq!(
        line.to[..2],
        [one(center.x.to_bits()), one(center.y.to_bits())]
    );
    assert!(
        ((line.from[0] - one(p.x.to_bits())).hypot(line.from[1] - one(p.y.to_bits()))
            - 100. / 256.)
            .abs()
            < 0.001
    );
    assert_eq!(
        line.from[2],
        one(sim.spatial_pose(source).unwrap().z.to_bits()) + 100. / 256.
    );
    let on = w.draw("live_effects", "designation");
    let lines = std::mem::take(&mut w.visuals.frame_beams);
    let off = w.render_scene();
    // Compare the *same* camera, layer stack, animation frames and lighting
    // without a line, before looking at any laser or reticle pixels.
    let parts = marked_parts(&w, target);
    assert!(parts > 1, "body and attachments must both be marked");
    let tints = std::mem::take(&mut w.visuals.target_marks);
    let plain = w.render_scene();
    w.visuals.target_marks = tints;
    let red = off
        .as_chunks::<4>()
        .0
        .iter()
        .zip(plain.as_chunks::<4>().0)
        .filter(|(lit, raw)| lit[0] >= 189 && lit[0] > raw[0].saturating_add(64))
        .count();
    assert!(
        red > 1500,
        "only {red} tinted building pixels with the beam removed"
    );
    capture::png(
        "live_effects",
        "designation_base",
        w.camera.size.map(|v| v as u32),
        &plain,
    );
    capture::png(
        "live_effects",
        "designation_tint",
        w.camera.size.map(|v| v as u32),
        &off,
    );
    println!("target parts={parts}, high-red pixels without beam={red}");
    w.visuals.frame_beams = lines;
    let count = on
        .as_chunks::<4>()
        .0
        .iter()
        .zip(off.as_chunks::<4>().0.iter())
        .filter(|(lit, base)| lit != base && lit[0] > 180 && lit[1] < 72 && lit[2] < 72)
        .count();
    let flat = on
        .as_chunks::<4>()
        .0
        .iter()
        .zip(off.as_chunks::<4>().0.iter())
        .filter(|(lit, base)| lit != base && lit[..3] == [255, 25, 25])
        .count();
    assert!(flat > 10, "missing authored red core");
    let [x, y] = w
        .camera
        .screen(crate::project(line.to[0], line.to[1], line.to[2]));
    let near = on
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            let width = w.camera.size[0] as usize;
            let r = 6. * w.camera.zoom;
            ((i % width) as f32 - x).abs() < r
                && ((i / width) as f32 - y).abs() < r
                && c[..3] == [255, 25, 25]
        })
        .count();
    assert!(near >= 4, "missing reticle at {x} {y}, found {near}");
    assert!(count > 40, "only {count} visible red pixels");
    for hide in [source, target] {
        w.frame = w.host.snapshot_for(OPPONENT, None);
        w.frame
            .entities
            .retain(|e| e.handle != Handle(hide.to_wire()));
        sample(&mut w);
        assert_eq!(marks(&w), 0);
        assert_eq!(marked_parts(&w, target), 0);
    }
    w.frame = w.host.snapshot_for(OPPONENT, None);
    w.frame
        .entities
        .iter_mut()
        .find(|e| e.handle == Handle(target.to_wire()))
        .unwrap()
        .identity = engine_render_proto::Identity::Appearance {
        house: None,
        manual_attack: false,
    };
    sample(&mut w);
    assert_eq!(marks(&w), 0);
    assert_eq!(marked_parts(&w, target), 0);
    w.frame = w.host.snapshot_for(OPPONENT, None);
    sample(&mut w);
    assert_eq!(marks(&w), 1);
    w.host
        .step(&[Command::Stop {
            house: OPPONENT,
            entities: vec![source],
        }])
        .unwrap();
    w.frame = w.host.snapshot_for(OPPONENT, None);
    sample(&mut w);
    assert!(
        w.host
            .sim()
            .entities()
            .any(|id| w.host.sim().template(id) == Some(team))
    );
    assert_eq!(
        marks(&w),
        0,
        "an airborne child cannot keep a cancelled line alive"
    );
    assert_eq!(marked_parts(&w, target), 0);
    w.draw("live_effects", "designation_cancelled");
    println!("designation active=1 members={wave} red_pixels={count} hidden=0 stopped=0");
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_linked_target_brightness_uses_ticks_and_stops_without_a_tail() {
    let mut w = battlefield();
    let target = place(&mut w, "NAPOWR", [4, 3]);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let source = spawn(&mut w, "BORIS", OPPONENT, [10, 5]);
    focus(&mut w, target);
    w.camera.center[0] += 64.;
    w.camera.center[1] += 36.;
    let handle = Handle(target.to_wire());
    let record = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for tick in -9_i32..175 {
        let cmd = match tick {
            0 => Some(Command::ForceAttack {
                house: OPPONENT,
                entities: vec![source],
                target: AbilityTarget::Entity(target),
            }),
            159 => Some(Command::Stop {
                house: OPPONENT,
                entities: vec![source],
            }),
            _ => None,
        };
        w.host.step(cmd.as_slice()).unwrap();
        w.frame = w.host.snapshot_for(OPPONENT, None);
        sample(&mut w);
        let expected = match tick {
            0..6 => 1. + tick as f32 / 6.,
            6..10 => 2.,
            10..30 => 2. - (tick - 10) as f32 / 20.,
            30..94 => 1. + (tick - 30) as f32 / 64.,
            94..158 => 2. - (tick - 94) as f32 / 64.,
            _ => 1.,
        };
        let mut sprites = w.visuals.sprites.clone();
        for part in &mut sprites.instances {
            part.lighting = [1.; 4];
        }
        w.visuals
            .target_marks
            .apply(w.visuals.config().unwrap(), &mut sprites, w.frame.frame);
        let body = sprites
            .instances
            .iter()
            .find(|p| p.entity == handle && p.primary)
            .unwrap();
        assert!(
            (body.lighting[3] - expected).abs() < 0.0001,
            "tick {tick}, {:?}",
            body.lighting
        );
        assert_eq!(
            body.color_mask[0],
            if (0..159).contains(&tick) { 192 } else { 0 },
            "tick {tick}"
        );
        if record {
            let pixels = w.render_scene();
            capture::png(
                "target_tint",
                &format!("frame{:03}", tick + 9),
                w.camera.size.map(|v| v as u32),
                &pixels,
            );
        }
    }
}

fn spark_art(w: &mut World) -> Vec<std::sync::Arc<crate::sprite::SpriteFrame>> {
    let (config, assets) = w.visuals.assets.as_mut().unwrap();
    let clip = config
        .animations
        .clips
        .iter()
        .position(|c| c.name == "Anim_ChronoSparkle")
        .unwrap();
    (0..13)
        .map(|stage| assets.animation_frame(config, clip, stage).unwrap().frame)
        .collect()
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_displacement_pulses_center_and_only_authorized_occupied_ports() {
    let mut w = battlefield();
    let target = place(&mut w, "NABNKR", [5, 4]);
    for _ in 0..80 {
        w.host.step(&[]).unwrap();
    }
    let passenger = spawn(&mut w, "E1", PLAYER, [5, 3]);
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: passenger.into(),
            ability: w.host.symbols().ability("Ability_EmbarkCarrier").unwrap(),
        }])
        .unwrap();
    w.host
        .step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: passenger.into(),
            stage: 0,
            attempt: 0,
            cast: w.host.sim().cast_sessions(passenger)[0].id,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
    for _ in 0..12 {
        w.host.step(&[]).unwrap();
    }
    assert_eq!(w.host.sim().seat_handle(target, 0), Some(passenger));
    let source = spawn(&mut w, "CLEG", OPPONENT, [8, 4]);
    focus(&mut w, target);
    w.host
        .step(&[Command::ForceAttack {
            house: OPPONENT,
            entities: vec![source],
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
    let art = spark_art(&mut w);
    let is_pulse = |s: &crate::sprite::SpriteInstance| {
        s.entity == Handle(target.to_wire()) && !s.primary && art.contains(&s.frame)
    };
    let sparks = |w: &World| {
        w.visuals
            .sprites
            .instances
            .iter()
            .filter(|s| is_pulse(s))
            .map(|s| (s.position, s.depth_offset))
            .collect::<Vec<_>>()
    };
    let mut pulses = 0;
    let mut samples = 0;
    for _ in 0..48 {
        w.host.step(&[]).unwrap();
        w.frame = w.host.snapshot_for(PLAYER, None);
        sample(&mut w);
        if w.host
            .sim()
            .sustained_target(Some(PLAYER), source)
            .is_none()
        {
            continue;
        }
        samples += 1;
        pulses += usize::from(w.frame.frame.is_multiple_of(6));
        let clips = sparks(&w);
        assert_eq!(
            clips.len(),
            2 * pulses,
            "clip count at tick {}: {clips:?}",
            w.frame.frame
        );
        sample(&mut w);
        assert_eq!(sparks(&w), clips, "paused redraw");
        if pulses == 3 {
            let to_cell = |q: i64| (q as f64 / 4_294_967_296.) as f32;
            let center = w.host.sim().footprint_center_position(target).unwrap();
            let base = w.host.sim().position(target).unwrap();
            let xy = [to_cell(center.x.to_bits()), to_cell(center.y.to_bits())];
            assert!(clips.iter().any(|(pt, _)| pt[..2] == xy));
            let origin = crate::project(
                to_cell(base.x.to_bits()),
                to_cell(base.y.to_bits()),
                clips[0].0[2],
            );
            assert!(
                clips.iter().any(|(pt, z)| {
                    let at = crate::project(pt[0], pt[1], pt[2]);
                    (at[0] - origin[0] - 5.).abs() < 0.001
                        && (at[1] - origin[1] - 3.).abs() < 0.001
                        && *z == 76.
                }),
                "one known occupant at [5,18] pixels from the first cell corner: {clips:?}"
            );
            let pixels = w.draw("live_effects", "displacement");
            let held = w.visuals.sprites.instances.clone();
            w.visuals.sprites.instances.retain(|s| !is_pulse(s));
            assert!(
                pixels != w.render_scene(),
                "sparkles hidden behind the building"
            );
            w.visuals.sprites.instances = held;
            break;
        }
    }
    assert!(samples >= 13 && pulses == 3, "no sustained erase");
    for _ in 0..6 {
        w.host.step(&[]).unwrap();
        w.frame = w.host.snapshot_for(OPPONENT, None);
        sample(&mut w);
    }
    assert_eq!(
        sparks(&w).len(),
        1,
        "an enemy cannot infer which seats are occupied"
    );
    w.host.step(&[Command::Despawn { entity: source }]).unwrap();
    for _ in 0..4 {
        w.host.step(&[]).unwrap();
        w.frame = w.host.snapshot_for(PLAYER, None);
        sample(&mut w);
    }
    assert!(sparks(&w).is_empty());
    println!(
        "displacement six ticks, {pulses} center+port bursts, one enemy-visible center and zero stale attachments"
    );
}

#[test]
#[ignore = "requires installed skirmish assets"]
fn retail_shared_aim_tracks_committed_source_through_release() {
    let mut w = battlefield();
    let target = place(&mut w, "NAPOWR", [4, 3]);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let source = spawn(&mut w, "BORIS", OPPONENT, [10, 5]);
    let team = w.host.symbols().template("BPLN").unwrap();
    let order = Command::ForceAttack {
        house: OPPONENT,
        entities: vec![source],
        target: AbilityTarget::Entity(target),
    };

    let t = w.host.symbols().template("BORIS").unwrap();
    let (_, relation, _, _) = w
        .visuals
        .config()
        .unwrap()
        .linked_styles(t.0)
        .next()
        .unwrap();
    let round = w.host.symbols().template("Mig_Projectile").unwrap();
    let mut first = None;
    let mut release = None;
    let mut clear = None;
    let mut destroyed = None;
    let mut left = None;
    for step in 0..1000 {
        w.host
            .step(if step == 0 {
                std::slice::from_ref(&order)
            } else {
                &[]
            })
            .unwrap();
        let sim = w.host.sim();
        let find = |template| sim.entities().any(|id| sim.template(id) == Some(template));
        if destroyed.is_none() && sim.template(target).is_none() {
            destroyed = Some(step)
        }
        let mark = sim.shared_aim_target(Some(OPPONENT), source, relation, &mut 1000);
        if mark.is_some() {
            assert_eq!(mark, Some(target));
            assert!(find(team));
            assert!(
                sim.shared_aim_target(Some(OPPONENT), source, relation, &mut 0)
                    .is_none()
            );
            if first.is_none() {
                first = Some(step)
            }
        } else if first.is_some() && clear.is_none() {
            clear = Some(step);
        }
        if release.is_none() && find(round) {
            release = Some(step);
        }
        if first.is_some() && !find(team) {
            left = Some(step);
            break;
        }
    }
    println!(
        "live source marker start={first:?} release={release:?} clear={clear:?} target_removed={destroyed:?} departure={left:?}"
    );
    assert!(first.unwrap() < release.unwrap());
    assert!(clear.unwrap() >= release.unwrap() && clear.unwrap() <= left.unwrap());
    if let Some(gone) = destroyed {
        assert!(clear.unwrap() <= gone);
    }
}
