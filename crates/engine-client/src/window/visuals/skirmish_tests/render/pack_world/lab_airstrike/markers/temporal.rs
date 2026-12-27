// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::CueKind;
use std::sync::Arc;

fn aim(source: EntityId, target: EntityId) -> Command {
    Command::ForceAttack {
        house: OPPONENT,
        entities: vec![source],
        target: AbilityTarget::Entity(target),
    }
}

fn observe(w: &mut World, commands: &[Command]) {
    w.host.step(commands).unwrap();
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    sample(w);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_displacement_two_sources_freeze_then_resume_the_actual_activity() {
    let mut w = battlefield();
    let target = place(&mut w, "NAPOWR", [4, 3]);
    let handle = Handle(target.to_wire());
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let first = spawn(&mut w, "CLEG", OPPONENT, [7, 5]);
    let second = spawn(&mut w, "CLEG", OPPONENT, [8, 5]);
    focus(&mut w, target);
    let parts = |w: &World| {
        w.visuals
            .sprites
            .instances
            .iter()
            .filter(|part| part.entity == handle && part.pickable)
            .map(|part| (part.frame.clone(), part.opacity))
            .collect::<Vec<_>>()
    };
    let mut frozen = None;
    let mut thaw = None;
    let mut resumed = false;
    let mut locked = 0usize;
    for tick in 0..55 {
        let commands = match tick {
            0 => vec![aim(first, target), aim(second, target)],
            20 => vec![Command::Despawn { entity: first }],
            35 => vec![Command::Despawn { entity: second }],
            _ => vec![],
        };
        observe(&mut w, &commands);
        let links = [first, second]
            .into_iter()
            .filter(|&source| {
                w.host
                    .sim()
                    .sustained_target(Some(PLAYER), source)
                    .is_some_and(|(_, e)| e == target)
            })
            .count();
        if (9..20).contains(&tick) {
            assert_eq!(links, 2);
        }
        if (20..35).contains(&tick) {
            assert_eq!(links, 1);
        }
        if tick >= 35 {
            assert_eq!(links, 0);
        }
        let sprites = parts(&w);
        let shown = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == handle)
            .unwrap();
        assert_eq!(sprites.len(), 2, "{tick}");
        if sprites[0].1 < 1. {
            assert!(!shown.identity.controlled_by(PLAYER.0));
            assert!(thaw.is_none());
            assert_eq!((sprites[0].1, sprites[1].1), (0.5, 0.25));
            let paused = frozen.get_or_insert_with(|| sprites[1].0.clone());
            assert!(
                Arc::ptr_eq(&sprites[1].0, paused),
                "activity advanced at {tick}"
            );
            let brightness = w.visuals.state_tints.snapshot(handle).brightness;
            let phase = locked % 12;
            let expected = 1.6 - phase.min(12 - phase) as f32 / 15.;
            assert!(
                (brightness - expected).abs() < 0.001,
                "renewal reset at {tick}: {brightness}"
            );
            locked += 1;
            sample(&mut w);
            assert_eq!(parts(&w), sprites, "same-frame redraw");
        } else if let Some(paused) = &frozen {
            assert!(shown.identity.controlled_by(PLAYER.0));
            let start = *thaw.get_or_insert(tick);
            if tick == start {
                assert!(
                    Arc::ptr_eq(&sprites[1].0, paused),
                    "resumed at a different stage"
                );
            }
            assert_eq!(sprites[1].1, 1.);
            resumed |= !Arc::ptr_eq(&sprites[1].0, paused);
        }
    }
    assert!(locked >= 25);
    assert!(matches!(thaw, Some(35..=38)) && resumed, "thaw at {thaw:?}");
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_displacement_finishes_with_one_warp_and_no_body_or_link() {
    let mut w = battlefield();
    let target = spawn(&mut w, "ENGINEER", PLAYER, [4, 3]);
    let handle = Handle(target.to_wire());
    let source = spawn(&mut w, "CLEG", OPPONENT, [7, 4]);
    let second = spawn(&mut w, "CLEG", OPPONENT, [7, 5]);
    let away = w.host.symbols().template("Specialist_WarpAway").unwrap().0;
    let commands = [aim(source, target), aim(second, target)];
    let mut destroys = 0;
    let mut effects = 0;
    for tick in 0..120 {
        observe(&mut w, if tick == 0 { &commands } else { &[] });
        for cue in &w.frame.transient_fx.cues {
            match cue.kind {
                CueKind::Emitted { template, .. } if template == away => effects += 1,
                CueKind::EntityDestroyed { entity, .. } if entity == handle => destroys += 1,
                _ => {}
            }
        }
        if destroys != 0 {
            assert!(
                w.visuals
                    .sprites
                    .instances
                    .iter()
                    .all(|p| p.entity != handle || !p.primary)
            );
            assert!(w.visuals.frame_beams.is_empty());
        }
    }
    assert_eq!((destroys, effects), (1, 1));
}
