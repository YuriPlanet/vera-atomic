// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod actors;
mod battering;
use super::*;
use engine_render_proto::fx::CueKind;
use std::sync::Arc;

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
fn retail_animation_inventory_both_modes_observe_deployment_and_release() {
    for mode in ["Battle", "FreeForAll"] {
        let mut w = World::match_view(
            &format!(
                "[Settings]\nGameMode={mode}\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n"
            ),
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
        );
        w.host.enable_presentation();
        let mobile = beams::spawn(&mut w, "DESO", PLAYER, [5, 4]);
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        sample(&mut w);
        let discharge = w.host.symbols().tag("Radiation_RadEruptionWeapon").unwrap();
        let mut emitted = Vec::new();
        let mut deployed = None;
        for tick in 0u32..399 {
            let cast = match tick {
                0 => Some((mobile, "DESO_Deploy")),
                380 => Some((deployed.expect("deployed form"), "DESO_Undeploy")),
                _ => None,
            }
            .map(|(caster, ability)| Command::RequestAbility {
                house: PLAYER,
                caster: caster.into(),
                ability: w.host.symbols().ability(ability).unwrap(),
            });
            w.host.step(cast.as_slice()).unwrap();
            if w.host.sim().notices(PLAYER).any(|n| n.tag == discharge) {
                emitted.push(tick);
            }
            if (32..345).contains(&tick) {
                continue;
            }
            w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
            sample(&mut w);
            if tick == 0 {
                deployed = Some(one(&w.host, PLAYER, "DESO_FormDeployed"));
            }
            if (15..380).contains(&tick) {
                let id = Handle(deployed.unwrap().to_wire());
                let entity = w.frame.entities.iter().find(|e| e.handle == id).unwrap();
                let expected = if tick < 22 {
                    292 + tick - 15
                } else if emitted.len() > 1 {
                    292 + (tick - emitted[1]).min(6)
                } else {
                    298
                };
                let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
                let image = assets
                    .resolve_frame(
                        cfg,
                        entity,
                        crate::visuals::VisualPose::Frame { index: expected },
                    )
                    .unwrap();
                let actual = w
                    .visuals
                    .sprites
                    .instances
                    .iter()
                    .find(|p| p.entity == id && p.primary)
                    .unwrap();
                assert!(
                    Arc::ptr_eq(&actual.frame, &image.frame),
                    "{mode} tick {tick} should draw deso.shp {expected}, notices {emitted:?}"
                );
                assert!(w.visuals.frame_beams.is_empty(), "IsRadEruption=no");
            }
            if tick == 395 {
                let returned = one(&w.host, PLAYER, "DESO");
                assert_ne!(returned, mobile);
                assert!(
                    w.visuals
                        .sprites
                        .instances
                        .iter()
                        .any(|p| p.primary && p.entity == Handle(returned.to_wire()))
                );
            }
        }
        assert_eq!(emitted, [0, 360], "field replenishment schedule in {mode}");
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_battering_plays_one_ground_death_for_one_actual_kill() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    let (config, assets) = w.visuals.assets.as_mut().unwrap();
    let id = config
        .animations
        .clips
        .iter()
        .position(|c| c.name == "Anim_InfBattering")
        .unwrap();
    let mark = config.animations.clips[id].smudge.as_ref().unwrap();
    assert_eq!(
        (mark.frame, mark.style.ticks, mark.max_height),
        (30, 0, Some(30))
    );
    let mark_name = mark.art.clone();
    let art = (0..60)
        .map(|n| assets.animation_frame(config, id, n).unwrap().frame)
        .collect::<Vec<_>>();
    let attacker = beams::spawn(&mut w, "BRUTE", PLAYER, [5, 4]);
    let land = [6, 4];
    let death = battering::Battering { art, mark_name };
    use battering::Case;
    // Keep the same tile for the negative and positive controls, then
    // challenge the existing burn with another kill on that exact site.
    death.fight(&mut w, attacker, land, Case::Dog);
    let first = death.fight(&mut w, attacker, land, Case::Open);
    battering::promote(&mut w, attacker);
    death.fight(&mut w, attacker, land, Case::Burned(first + 30));
    let ore = battering::ore(&w);
    let other = beams::spawn(&mut w, "BRUTE", PLAYER, [ore[0] - 1, ore[1]]);
    death.fight(&mut w, other, ore, Case::Ore);
}
