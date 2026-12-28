// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Disjoint real turret materials, sampled along one authorized cooldown.
use super::*;
use crate::visuals::VisualPose;
use engine_render_proto::fx::CueKind;
use std::sync::Arc;

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_prism_tank_uses_every_rearm_mount_and_returns_to_ready() {
    let mut w = World::match_view(
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    let tank = beams::spawn(&mut w, "SREF", PLAYER, [5, 5]);
    let handle = Handle(tank.to_wire());
    let gun = w.host.symbols().ability("Comet").unwrap();
    let mut fired = None;
    let mut samples = [0; 4];
    for time in 0..155 {
        if time == 1 {
            beams::spawn_now(&mut w, "SMCV", OPPONENT, [8, 5]);
        } else if time > 1 {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let now = w.frame.frame;
        let cues = &w.frame.transient_fx.cues;
        for cue in cues {
            if matches!(cue.kind, CueKind::WeaponFired{source,ability,..} if source == handle && ability == gun.0)
            {
                assert!(fired.replace(now).is_none());
                assert_eq!(
                    w.host.sim().ability_cooldown_until(tank, gun),
                    Some(now + 100)
                );
            }
        }
        assert_eq!(
            w.visuals
                .update_with_terrain(&w.frame, cues, &[], Some(&w.index), Some(&w.host))
                .unwrap(),
            0
        );
        let actor = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == handle)
            .unwrap();
        let age = fired.map(|start| now - start);
        let stage = match age {
            Some(0..=25) => 3,
            Some(26..=50) => 2,
            Some(51..=75) => 1,
            _ => 0,
        };
        let image = [
            "sreftur.vxl",
            "sreftur1.vxl",
            "sreftur2.vxl",
            "sreftur3.vxl",
        ][stage];
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let index = cfg
            .layers(actor.template_id)
            .iter()
            .position(|l| l.visual.image == image)
            .unwrap();
        let expected = assets
            .resolve_layer(cfg, actor, index, VisualPose::Idle { elapsed_frames: 0 })
            .unwrap();
        let mut mounts = w
            .visuals
            .sprites
            .instances
            .iter()
            .filter(|s| s.entity == handle && !s.primary && s.frame.voxel && !s.frame.darken());
        let turret = mounts.next().expect("visible turret");
        assert!(mounts.next().is_none() && turret.pickable);
        assert!(
            Arc::ptr_eq(&turret.frame, &expected.frame),
            "tick {now} age {age:?}, expected {image}"
        );
        if age.is_some() {
            samples[stage] += 1;
        }
        if matches!(age, Some(2 | 27 | 52 | 77)) {
            w.camera.center = crate::project_entity(actor);
            w.camera.zoom = 2.;
            let full = w.render_scene();
            let saved = w.visuals.sprites.clone();
            w.visuals
                .sprites
                .instances
                .retain(|s| s.entity != handle || s.primary || !s.frame.voxel || s.frame.darken());
            let without = w.render_scene();
            w.visuals.sprites = saved;
            let changed = full
                .as_chunks::<4>()
                .0
                .iter()
                .zip(without.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            assert!(changed > 0, "no visible pixels from {image}");
            eprintln!("prism rearm {age:?}: {image} pixels={changed}");
        }
        if age == Some(99) {
            break;
        }
    }
    assert_eq!(samples, [24, 25, 25, 26]);
}
