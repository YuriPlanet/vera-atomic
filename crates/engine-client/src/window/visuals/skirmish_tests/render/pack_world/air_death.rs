// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::CueKind;
use std::sync::Arc;

fn inspect(w: &mut World) {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let hash = w.host.sim().state_hash();
    let refused = w
        .visuals
        .update_with_terrain(
            &w.frame,
            &w.frame.transient_fx.cues,
            &[],
            Some(&w.index),
            Some(&w.host),
        )
        .unwrap();
    assert_eq!(refused, 0, "frame {}", w.frame.frame);
    assert_eq!(hash, w.host.sim().state_hash());
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_jumpjet_flak_kill_lands_before_start_strip_ends() {
    const LEPTON: i64 = 1 << 24;
    let mut w = World::match_view(
        "[Settings]\nGameMode=FreeForAll\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    let flyer = beams::spawn(&mut w, "JUMPJET", OPPONENT, [5, 4]);
    for _ in 0..32 {
        w.host.step(&[]).unwrap();
    }
    let flak = beams::spawn(&mut w, "HTK", PLAYER, [6, 4]);
    inspect(&mut w);
    let handle = Handle(flyer.to_wire());
    let e = *w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == handle && e.identity.identified())
        .expect("AA crew sees the airborne target");
    let operation = w.host.symbols().ability("FlakTrackAAGun").unwrap();
    let attack = [Command::ForceAttack {
        house: PLAYER,
        entities: vec![flak],
        target: AbilityTarget::Entity(flyer),
    }];
    let mut fired = false;
    let mut destroyed = None;
    for tick in 0..250 {
        if tick != 0 {
            w.host.step(if tick == 1 { &attack } else { &[] }).unwrap();
            inspect(&mut w);
        }
        for cue in &w.frame.transient_fx.cues {
            match cue.kind {
                CueKind::WeaponFired {
                    source,
                    ability,
                    target: Some(t),
                    ..
                } if source == Handle(flak.to_wire()) && ability == operation.0 && t == handle => {
                    fired = true
                }
                CueKind::EntityDestroyed {
                    entity,
                    pose: Some(pose),
                    warhead: Some(_),
                    ..
                } if entity == handle => destroyed = Some(pose),
                _ => {}
            }
        }
        if destroyed.is_some() {
            break;
        }
    }
    assert!(fired, "no authorized AA discharge");
    let pose = destroyed.expect("no observed lethal hit");
    assert_eq!(pose.layer, engine_render_proto::Layer::Air);
    let origin = pose.position;
    let (_, floor) = w
        .host
        .sim()
        .surface_below(
            engine_sim::Position {
                x: engine_math::SimFixed::from_bits(origin.x),
                y: engine_math::SimFixed::from_bits(origin.y),
            },
            engine_math::SimFixed::from_bits(origin.z),
        )
        .unwrap();
    assert_eq!(origin.z - floor.to_bits(), 500 * LEPTON);
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let clip = cfg
        .animations
        .clips
        .iter()
        .position(|c| c.name == "Anim_InfBlast")
        .unwrap();
    let first = assets.resolve_animation(cfg, clip, 0).unwrap();
    assert_eq!(
        w.visuals
            .sprites
            .instances
            .iter()
            .filter(|s| Arc::ptr_eq(&s.frame, &first.frame))
            .count(),
        1
    );
    for age in 0..=38 {
        if age > 0 {
            w.host.step(&[]).unwrap();
            inspect(&mut w);
        }
        assert!(w.host.sim().template(flyer).is_none());
        assert!(w.frame.entities.iter().all(|e| e.handle != handle));
        let mut bodies = w
            .visuals
            .sprites
            .instances
            .iter()
            .filter(|s| s.entity == handle && !s.frame.darken());
        if age == 38 {
            assert!(
                w.visuals
                    .sprites
                    .instances
                    .iter()
                    .all(|s| s.entity != handle)
            );
            break;
        }
        let sprite = bodies.next().expect("missing airborne death body");
        assert!(bodies.next().is_none());
        assert!(!sprite.primary && !sprite.pickable && !sprite.ignore_fog);
        let index = if age < 20 {
            340 + age / 3
        } else {
            349 + (age - 20) / 3
        };
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let expected = assets
            .resolve_frame(cfg, &e, crate::visuals::VisualPose::Frame { index })
            .unwrap();
        assert!(
            Arc::ptr_eq(&expected.frame, &sprite.frame),
            "age {age}, expected {index}"
        );
        let z = origin.z - i64::from(age.min(20)) * 25 * LEPTON;
        assert_eq!(sprite.position[2], (z as f64 / crate::Q32) as f32);
    }
}
