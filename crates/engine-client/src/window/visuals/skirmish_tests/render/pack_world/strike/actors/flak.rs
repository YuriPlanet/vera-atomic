// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! rulesmd.ini [FlakTProj]/[FlakProj], [FlakTWH]/[FlakWH] and
//! src/bullet.cpp BulletClass::Draw_It. Visibility of the round and
//! visibility of its explosion are independent.
use super::*;
use crate::window::visuals::world;

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_flak_ground_rounds_are_visible_and_air_bursts_have_no_body() {
    let mut w = World::match_view(
        "[Settings]\nGameMode=FreeForAll\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    w.camera.size = [240., 176.];
    w.camera.zoom = 3.;

    let flyer = beams::spawn(&mut w, "JUMPJET", OPPONENT, [5, 4]);
    for _ in 0..32 {
        w.host.step(&[]).unwrap();
    }
    inspect(&mut w);
    let track = beams::spawn(&mut w, "HTK", PLAYER, [6, 4]);
    shot(
        &mut w,
        track,
        flyer,
        "FlakTrackAAGun",
        "Combat_FlakAirShell",
        true,
    );

    for (unit, weapon, round) in [
        ("FLAKT", "FlakGuyGun", "FlakGuyGun_Projectile"),
        ("FV", "CRFlakGuyGun", "CRFlakGuyGun_Projectile"),
    ] {
        let actor = beams::spawn(&mut w, unit, PLAYER, [5, 4]);
        if unit == "FV" {
            board_flak(&mut w, actor);
        }
        inspect(&mut w);
        let victim = beams::spawn(&mut w, "SMCV", OPPONENT, [8, 4]);
        shot(&mut w, actor, victim, weapon, round, false);
    }
}

fn board_flak(w: &mut World, carrier: EntityId) {
    let guest = beams::spawn(w, "FLAKT", PLAYER, [6, 4]);
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: guest.into(),
            ability: w.host.symbols().ability("Ability_EmbarkCarrier").unwrap(),
        }])
        .unwrap();
    w.host
        .step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: guest.into(),
            cast: w.host.sim().cast_sessions(guest)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(carrier),
        }])
        .unwrap();
    for _ in 0..12 {
        w.host.step(&[]).unwrap();
    }
    assert_eq!(
        w.host
            .sim()
            .container_templates(carrier)
            .collect::<Vec<_>>(),
        [w.host.symbols().template("FLAKT").unwrap()]
    );
}

fn shot(w: &mut World, actor: EntityId, victim: EntityId, weapon: &str, name: &str, air: bool) {
    let gun = w.host.symbols().ability(weapon).unwrap().0;
    let round = w.host.symbols().template(name).unwrap().0;
    let source_id = Handle(actor.to_wire());
    let target_id = Handle(victim.to_wire());
    let order = [Command::ForceAttack {
        house: PLAYER,
        entities: vec![actor],
        target: AbilityTarget::Entity(victim),
    }];
    let (clip, image) = if air {
        ("Anim_FlakAirImpact", "smkpuff.shp")
    } else {
        ("Anim_FlakGroundImpact", "htrkpuff.shp")
    };
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    // Even if an instant AA round arrives in its launch tick, the pack must
    // intentionally hide it rather than loading a transparent cannon shell.
    assert_eq!(cfg.hidden_body[round as usize], air);
    if !air {
        let body = cfg.definition(round).unwrap();
        assert_eq!(body.image, "120mm.shp");
        assert_eq!(body.anchor, [12, 12]);
    }
    let id = cfg
        .animations
        .clips
        .iter()
        .position(|c| c.name == clip)
        .unwrap();
    assert_eq!(cfg.animations.clips[id].visual.image, image);
    let puff = assets.animation_frame(cfg, id, 0).unwrap().frame;
    let mut fired = None;
    let mut launch = None;
    let mut seen = 0;
    let mut pixels = 0;
    for tick in 0..60 {
        if tick > 0 {
            w.host
                .step(if tick == 1 && fired.is_none() {
                    &order
                } else {
                    &[]
                })
                .unwrap();
        }
        inspect(w);
        let mut contact = None;
        for cue in &w.frame.transient_fx.cues {
            match cue.kind {
                CueKind::WeaponFired {
                    source,
                    ability,
                    target,
                    ..
                } if source == source_id => {
                    assert_eq!((ability, target), (gun, Some(target_id)));
                    assert!(fired.replace(cue.frame).is_none());
                }
                CueKind::ProjectileLaunched {
                    source,
                    template,
                    projectile,
                    ..
                } if source == source_id => {
                    assert_eq!(template, round);
                    assert!(launch.replace((projectile, cue.frame)).is_none());
                }
                CueKind::ProjectileArrived {
                    projectile,
                    template,
                    pose,
                    ..
                } if template == round => {
                    assert!(contact.replace((projectile, pose.position)).is_none());
                }
                _ => {}
            }
        }
        let starts: Vec<_> = w
            .visuals
            .animation_pool
            .take_sounds()
            .into_iter()
            .filter(|s| s.start && s.name == clip)
            .map(|s| s.frame)
            .collect();
        let expected = contact.map(|_| w.frame.frame);
        assert_eq!(
            starts,
            expected.as_slice(),
            "{weapon} puff must start on contact"
        );
        let Some((projectile, release)) = launch else {
            continue;
        };
        assert_eq!(fired, Some(release));
        let sprites = &w.visuals.sprites.instances;
        let parts: Vec<_> = sprites
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (s.entity == projectile).then_some(i))
            .collect();
        if let Some((arrived, at)) = contact {
            assert_eq!(arrived, projectile);
            assert!(parts.is_empty(), "{weapon} left a spent projectile");
            let mut matches = sprites
                .iter()
                .enumerate()
                .filter(|(_, s)| Arc::ptr_eq(&s.frame, &puff));
            let (index, impact) = matches.next().expect("missing retail puff");
            assert!(matches.next().is_none());
            assert!(!impact.primary && !impact.pickable && !impact.ignore_fog);
            assert_eq!(
                impact.position,
                world(at),
                "{weapon} contact, including scatter"
            );
            let hit_pixels = visible(w, index);
            eprintln!(
                "{weapon} flight samples={seen} body pixels={pixels}, {image} pixels={hit_pixels}"
            );
            assert!(hit_pixels > 0);
            assert_eq!(pixels > 0, !air);
            // Leave no second salvo or lingering smoke for the next pairing.
            w.host
                .step(&[
                    Command::Despawn { entity: actor },
                    Command::Despawn { entity: victim },
                ])
                .unwrap();
            for _ in 0..20 {
                w.host.step(&[]).unwrap();
            }
            inspect(w);
            return;
        }
        seen += 1;
        let entity = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == projectile)
            .unwrap();
        assert_eq!(entity.template_id, round);
        assert_eq!(w.visuals.hidden_entities().contains(&projectile), air);
        if air {
            assert!(parts.is_empty());
            continue;
        }
        let [body] = parts.as_slice() else {
            panic!("{weapon} requires one round without a shadow")
        };
        let sprite = &sprites[*body];
        assert!(sprite.primary && !sprite.pickable && sprite.pick_through);
        assert!(sprite.opacity > 0. && !sprite.ignore_fog);
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let art = assets
            .resolve_frame(
                cfg,
                entity,
                crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
            )
            .unwrap();
        assert!(art.shadow.is_none() && Arc::ptr_eq(&sprite.frame, &art.frame));
        if seen >= 3 && pixels == 0 {
            pixels = visible(w, *body);
        }
    }
    panic!("{weapon} did not arrive: fired={fired:?} launch={launch:?}");
}

fn visible(w: &mut World, index: usize) -> usize {
    let [x, y, z] = w.visuals.sprites.instances[index].position;
    w.camera.center = project(x, y, z);
    let full = w.render_scene();
    let audit = w.visuals.audit.take();
    let old = std::mem::replace(&mut w.visuals.sprites.instances[index].opacity, 0.);
    let masked = w.render_scene();
    w.visuals.sprites.instances[index].opacity = old;
    w.visuals.audit = audit;
    full.as_chunks::<4>()
        .0
        .iter()
        .zip(masked.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count()
}
