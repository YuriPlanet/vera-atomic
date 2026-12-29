// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::Shape;

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_skirmish_sweeping_laser_rotates_through_acquisition_charge_and_discharge() {
    let (mut w, body) = duel_at("DISK", [9, 5], |_| {});
    w.camera.center[1] -= 27.;
    w.camera.zoom = 2.25;
    let caster = EntityId::from_wire(body.0).unwrap();
    let laser = w.host.symbols().ability("DiskLaser").unwrap();
    let mut target = None;
    let mut shots = Vec::new();
    let mut windup = Vec::new();
    let mut headings = Vec::new();
    let mut samples = Vec::new();
    let mut hit_pixels = 0;
    let mut last = None;
    let mut hp = None;
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for i in 0..165 {
        if i == 36 {
            target = Some(spawn(&mut w, "SMCV", OPPONENT, [14, 5]));
        } else {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let f = &w.frame;
        let charging = w.host.sim().charge_elapsed(caster, laser);
        let fired = f.transient_fx.cues.iter().any(|c| {
            matches!(c.kind,
            CueKind::WeaponFired{source,ability,..} if source==body && ability==laser.0)
        });
        w.visuals
            .update_with_terrain(f, &f.transient_fx.cues, &[], Some(&w.index), Some(&w.host))
            .unwrap();
        let observed = w.visuals.animation.visible(body).unwrap();
        let turn = observed.turret_facing.unwrap();
        if let Some(angle) = last {
            assert_eq!(turn.wrapping_sub(angle), 2048);
        }
        last = Some(turn);
        if i < 32 {
            headings.push(turn);
        }
        if let Some(age) = charging {
            if age == 0 {
                windup.push(i);
            }
            let n = w.visuals.frame_beams.len();
            assert!(
                n > 0 && n <= 16 && n.is_multiple_of(2),
                "t={i} elapsed={age}: {n}"
            );
        } else {
            assert!(w.visuals.frame_beams.is_empty());
        }
        if let Some(t) = target {
            let next = w.host.sim().health(t).unwrap().0;
            if let Some(old) = hp {
                assert_eq!(next < old, fired, "t={i} {old}->{next}");
            }
            hp = Some(next);
        }
        if fired {
            assert_eq!(windup.last().copied(), Some(i - 16));
            let (from, to) = w
                .visuals
                .effects
                .iter()
                .find_map(|effect| match effect.shape {
                    Shape::StyledBeam {
                        from, to, style, ..
                    } if style.core == [216, 0, 184] => {
                        assert_eq!(style.color, [80, 0, 88]);
                        assert_eq!(effect.duration, 15);
                        Some((from, to))
                    }
                    _ => None,
                })
                .expect("committed beam");
            assert!((from[0] - observed.x as f32 / crate::Q32 as f32 - 240. / 256.).abs() < 0.001);
            assert!(to[0] > from[0]);
            shots.push(i);
        }
        assert!(
            !w.visuals
                .animation_pool
                .take_sounds()
                .iter()
                .any(|e| e.start && e.name == "XGRYMED1")
        );
        if (recording && i < 95) || i < 32 || fired || charging == Some(0) {
            let pixels = w.render_scene();
            if recording && i < 95 {
                capture::png("disk", &format!("{i:03}"), [800, 568], &pixels);
            }
            if i < 32 {
                samples.push(
                    pixels
                        .iter()
                        .copied()
                        .fold(0_u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))),
                );
            }
            if fired {
                let effects = std::mem::take(&mut w.visuals.effects);
                let plain = w.render_scene();
                hit_pixels = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(plain.as_chunks::<4>().0)
                    .filter(|(a, b)| a != b)
                    .count();
                w.visuals.effects = effects;
                assert!(hit_pixels > 100);
            }
        } else if charging.is_some() {
            w.observe_view();
        }
    }
    samples.sort_unstable();
    samples.dedup();
    headings.sort_unstable();
    headings.dedup();
    eprintln!(
        "poses {}, different frames {}, charge {windup:?}, fire {shots:?}, visible beam {hit_pixels}",
        headings.len(),
        samples.len()
    );
    assert_eq!(headings.len(), 32);
    assert!(samples.len() >= 16);
    assert_eq!(shots.len(), 2);
    assert_eq!(shots[1] - shots[0], 80);
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_disk_drain_layer_tracks_only_the_live_channel() {
    let mut w = World::match_view(BATTLE, "SMCV", "SMCV_Deploy", "NACNST");
    w.host.enable_presentation();
    let target = super::super::beams::place(&mut w, "NAPOWR", [4, 3]);
    let disk = spawn(&mut w, "DISK", OPPONENT, [4, 3]);
    let cell = w.host.sim().position(target).unwrap().cell_floor();
    w.camera.center = project_cell(cell.x, cell.y, w.index.height(cell.x, cell.y));
    w.camera.center[1] -= 50.;
    w.camera.zoom = 2.;
    w.camera.size = [620., 400.];
    for tick in 0..=10 {
        let cmd = match tick {
            1 => vec![Command::Attack {
                house: OPPONENT,
                entities: vec![disk],
                target,
            }],
            10 => vec![Command::Stop {
                house: OPPONENT,
                entities: vec![disk],
            }],
            _ => vec![],
        };
        w.host.step(&cmd).unwrap();
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        w.draw_sample(
            "disk_drain",
            &format!("f{tick:02}"),
            matches!(tick, 0 | 4 | 10),
        );
        let e = actor(&w, disk);
        let linked = (1..10).contains(&tick);
        assert_eq!(
            w.host.sim().sustained_target(Some(PLAYER), disk).is_some(),
            linked
        );
        let drawn = (0..8).any(|age| layer(&mut w, e, "Layer_Drain", age).is_some());
        assert_eq!(drawn, linked, "frame {tick}");
    }
}

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_disk_fall_keeps_a_visible_body_and_one_landing_report() {
    let (mut w, body) = duel_at("DISK", [9, 5], |_| {});
    let disk = EntityId::from_wire(body.0).unwrap();
    let wreck = w.host.symbols().template("Disc_Wreck").unwrap().0;
    let cell = w.host.sim().position(disk).unwrap().cell_floor();
    w.camera.center = project_cell(cell.x, cell.y, w.index.height(cell.x, cell.y));
    w.camera.center[1] -= 48.;
    w.camera.zoom = 2.;
    let guns = [[5, 5], [6, 5]].map(|at| spawn(&mut w, "YTNK", PLAYER, at));
    w.host
        .step(&[Command::ForceAttack {
            house: PLAYER,
            entities: guns.to_vec(),
            target: AbilityTarget::Entity(disk),
        }])
        .unwrap();
    for _ in 0..900 {
        if !w.host.sim().is_alive(disk) {
            break;
        }
        w.host.step(&[]).unwrap();
    }
    assert!(!w.host.sim().is_alive(disk));
    let mut arrivals = vec![];
    let mut reports = vec![];
    let mut heights = Vec::new();
    for age in 0..=55 {
        if age > 0 {
            w.host.step(&[]).unwrap();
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
        if let Some(e) = w.frame.entities.iter().find(|e| e.template_id == wreck) {
            heights.push(e.z);
            assert!(
                w.visuals
                    .sprites
                    .instances
                    .iter()
                    .any(|s| s.entity == e.handle && s.primary && s.pick_through && s.opacity > 0.)
            );
        }
        for cue in &w.frame.transient_fx.cues {
            if matches!(cue.kind, CueKind::ProjectileArrived { template, .. } if template == wreck)
            {
                arrivals.push(age);
            }
        }
        for sound in w.visuals.animation_pool.take_sounds() {
            if sound.start && sound.name == "EXPLOMED" {
                reports.push(age);
            }
        }
        if matches!(age, 1 | 25 | 49 | 51) {
            let pixels = w.render_scene();
            capture::png("disk_fall", &format!("f{age:02}"), [800, 568], &pixels);
        }
    }
    assert_eq!(arrivals, [50]);
    assert_eq!(reports, [50]);
    assert_eq!(heights.len(), 50);
    assert!(heights.windows(2).all(|h| h[0] > h[1]));
}
