// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod beach;
mod flak;
mod psychic;
mod seal;

fn shows(w: &mut World, id: EntityId, name: &str) -> bool {
    body_showing(w, id, name, None).is_some()
}

fn body_showing(
    w: &mut World,
    id: EntityId,
    name: &str,
    stage: Option<(u32, u32)>,
) -> Option<usize> {
    let handle = Handle(id.to_wire());
    let entity = w.frame.entities.iter().find(|e| e.handle == handle)?;
    let (index, body) = w
        .visuals
        .sprites
        .instances
        .iter()
        .enumerate()
        .find(|(_, p)| p.entity == handle && p.primary)
        .unwrap();
    let (config, assets) = w.visuals.assets.as_mut().unwrap();
    let seq = config
        .definition(entity.template_id)
        .unwrap()
        .infantry
        .as_ref()
        .unwrap();
    let action = seq.action(name).unwrap();
    let layout = seq.layout(action).unwrap();
    let phases = match stage {
        Some((start, phase)) => {
            assert_eq!(layout.start, start, "{name} first frame");
            assert!(phase < layout.frames, "{name} phase {phase}");
            phase..phase + 1
        }
        None => 0..layout.frames,
    };
    (0..u32::from(layout.facings))
        .any(|facing| {
            phases.clone().any(|phase| {
                let index = layout.start + layout.facing_stride * facing + phase;
                let image = assets
                    .resolve_frame(config, entity, crate::visuals::VisualPose::Frame { index })
                    .unwrap();
                Arc::ptr_eq(&image.frame, &body.frame)
            })
        })
        .then_some(index)
}

fn inspect(w: &mut World) {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    sample(w);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_air_and_secondary_strips_follow_real_orders() {
    let mut w = World::match_view(
        "[Settings]\nGameMode=FreeForAll\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    for (unit, gun, victim, at, action, immediate) in [
        ("JUMPJET", "20mm", "ENGINEER", [6, 4], "FireFly", false),
        ("TANY", "DoublePistols", "ENGINEER", [6, 4], "FireUp", false),
        ("TANY", "Sapper", "HTNK", [5, 5], "SecondaryFire", true),
        ("TANY", "Sapper", "SMCV", [10, 5], "SecondaryFire", false),
    ] {
        let actor = beams::spawn(&mut w, unit, PLAYER, [5, 4]);
        for _ in 0..32 {
            w.host.step(&[]).unwrap();
        }
        inspect(&mut w);
        if unit == "JUMPJET" {
            assert!(shows(&mut w, actor, "Hover"));
        }
        let operation = w.host.symbols().ability(gun).unwrap();
        if immediate {
            // At contact range the automatic attack can kill on the spawn tick.
            beams::spawn_now(&mut w, victim, OPPONENT, at);
            let events = w.host.sim().presentation_events();
            let hit = events
                .iter()
                .find_map(|ev| match ev {
                    engine_sim::PresentationEvent::WeaponFired {
                        source,
                        ability,
                        target,
                        ..
                    } if *source == actor && *ability == operation => *target,
                    _ => None,
                })
                .expect("no contact shot");
            let expected = w.host.symbols().template(victim).unwrap();
            assert!(events.iter().any(|ev| matches!(ev,
                engine_sim::PresentationEvent::EntityDestroyed { entity, template, .. }
                if *entity == hit && *template == expected
            )));
            // No snapshot ever authorized the victim. Do not borrow its
            // simulation handle to force a targeted animation through the fog.
            inspect(&mut w);
            assert!(!w.frame.transient_fx.cues.iter().any(|cue| match cue.kind {
                CueKind::WeaponFired {
                    target: Some(id), ..
                }
                | CueKind::EntityDestroyed { entity: id, .. } => id == Handle(hit.to_wire()),
                _ => false,
            }));
            w.host.step(&[Command::Despawn { entity: actor }]).unwrap();
            continue;
        }
        let target = beams::spawn(&mut w, victim, OPPONENT, at);
        let command = [Command::ForceAttack {
            house: PLAYER,
            entities: vec![actor],
            target: AbilityTarget::Entity(target),
        }];
        let mut committed = None;
        let mut returned = false;
        for tick in 0..160 {
            if tick != 0 {
                w.host
                    .step(if tick == 1 && committed.is_none() {
                        &command
                    } else {
                        &[]
                    })
                    .unwrap();
            }
            inspect(&mut w);
            if w.frame.transient_fx.cues.iter().any(|cue| {
                matches!(cue.kind, CueKind::WeaponFired {source, ability, ..}
                    if source == Handle(actor.to_wire()) && ability == operation.0)
            }) {
                committed = Some(tick);
                assert!(
                    shows(&mut w, actor, action),
                    "missing {unit} {gun} {action} at {tick}"
                );
            }
            if committed.is_some_and(|start| tick >= start + 6) {
                assert!(!shows(&mut w, actor, action), "stale {action} at {tick}");
                if unit == "JUMPJET" {
                    assert!(shows(&mut w, actor, "Hover"));
                }
                returned = true;
                break;
            }
        }
        assert!(
            returned,
            "no completed {gun} against {victim}, last shot {committed:?}"
        );
        for id in [actor, target] {
            if w.host.sim().template(id).is_some() {
                w.host.step(&[Command::Despawn { entity: id }]).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_grand_cannon_tracks_and_resets_between_actual_shots() {
    let mut w = World::match_view(
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    beams::place(&mut w, "GAPOWR", [-2, 0]);
    beams::place(&mut w, "GAPOWR", [-2, 2]);
    let actor = beams::place(&mut w, "GTGCAN", [5, 4]);
    let gun = Handle(actor.to_wire());
    for _ in 0..85 {
        w.host.step(&[]).unwrap();
    }
    inspect(&mut w);
    let target = beams::spawn(&mut w, "SMCV", OPPONENT, [12, 4]);
    let orders = [
        Command::Move {
            house: OPPONENT,
            entities: vec![target],
            target: cell(w.anchor.x + 12, w.anchor.y + 9),
            append: false,
        },
        Command::ForceAttack {
            house: PLAYER,
            entities: vec![actor],
            target: AbilityTarget::Entity(target),
        },
    ];
    let mut shots = Vec::new();
    let mut headings = std::collections::BTreeSet::new();
    let mut recovered = 0;
    for tick in 0u64..330 {
        if tick != 0 {
            w.host.step(if tick == 1 { &orders } else { &[] }).unwrap();
        }
        inspect(&mut w);
        let gun_pose = w.frame.entities.iter().find(|e| e.handle == gun).unwrap();
        headings.insert(gun_pose.turret_facing.unwrap());
        if w.frame
            .transient_fx
            .cues
            .iter()
            .any(|cue| matches!(cue.kind,CueKind::WeaponFired{source,..} if source==gun))
        {
            shots.push(w.frame.frame);
        }
        let mut parts = w.visuals.sprites.instances.iter().filter(|p| {
            p.entity == gun && !p.primary && !p.frame.darken() && !p.pick_through && p.opacity > 0.
        });
        let base = parts.next().unwrap();
        let barrel = parts.next().unwrap();
        assert!(parts.next().is_none());
        let shift = (base.position[0] - barrel.position[0])
            .hypot(base.position[1] - barrel.position[1])
            * 32.;
        let age = shots.last().map(|start| w.frame.frame - start);
        let travel = match age {
            Some(n @ 0..=3) => n as f32 * 8. / 3.,
            Some(4..=6) => 8.,
            Some(n @ 7..=46) => (46 - n) as f32 * 8. / 40.,
            _ => 0.,
        };
        assert!(
            (shift - travel).abs() < 0.001,
            "tick {tick} shots {shots:?}, shift {shift} expected {travel}"
        );
        if age == Some(46) {
            recovered += 1;
        }
        if recovered == 2 {
            break;
        }
    }
    assert!(headings.len() > 2, "moving target must rotate turret");
    assert_eq!(recovered, 2, "shots {shots:?}");
    assert!(shots[1] >= shots[0] + 120);
}
