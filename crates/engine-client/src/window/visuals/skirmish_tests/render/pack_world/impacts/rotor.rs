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
    let laser = w.host.symbols().ability("DISKPrimary").unwrap();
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
                .any(|e| e.start && e.name == "ArtXGRYMED1")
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
