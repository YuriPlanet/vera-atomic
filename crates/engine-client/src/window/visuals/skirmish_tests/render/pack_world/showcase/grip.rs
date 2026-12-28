// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Arc;

#[test]
#[ignore = "requires installed naval sprites, a retail map and a GPU adapter"]
fn retail_visible_ship_plays_one_status_attachment_until_released() {
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    );
    w.host.enable_presentation();
    clear_sim(&mut w);
    let cell = w
        .host
        .map()
        .cells()
        .map(|(c, _)| c)
        .find(|c| (-2..=1).all(|dx| is_water(&w, c.x + dx, c.y)))
        .unwrap();
    let offset = |dx| CellCoord {
        x: cell.x + dx,
        ..cell
    };
    let attacker = spawn_at(&mut w, "SQD", OPPONENT, offset(1));
    let vessel = spawn_at(&mut w, "LCRF", PLAYER, cell);
    let hp = w.host.sim().health(vessel).unwrap().0;
    let now = w.host.sim().frame();
    let config = w.visuals.config().unwrap();
    let clip = config
        .animations
        .clips
        .iter()
        .position(|c| c.name == "Anim_VesselHold")
        .unwrap();
    let binding = config
        .animations
        .bindings
        .iter()
        .find(|b| b.clips == [clip])
        .unwrap();
    let status = binding.status.unwrap();
    let matrix = binding.rows.as_ref().unwrap().clone();
    let mut start = None;
    let mut changed = 0;
    let mut previous = None;
    let mut seen = [false; 2];
    let mut released = false;
    let mut frames = 0;
    let capture_all = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for tick in 0..88 {
        snap(&mut w);
        let active = w.host.sim().active_statuses(vessel).any(|id| id == status);
        let frame = w.frame.frame;
        let visible = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(vessel.to_wire()))
            .unwrap();
        let facing = visible.facing;
        cam(&mut w, Some(vessel), 2., 0.);
        // Always advance and inspect the actual sprite list. Render all frames
        // for a requested capture, otherwise read back only phase boundaries.
        let pixels = if capture_all || matches!(tick, 0 | 3 | 17 | 31 | 32 | 33 | 47 | 68 | 76 | 77)
        {
            frames += 1;
            Some(w.draw("squid", &format!("grip-{tick:03}")))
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
            None
        };
        let sprites = &w.visuals.sprites.instances;
        if active {
            let first = *start.get_or_insert(frame);
            let age = frame - first;
            let stage = matrix.stage(age, facing, vessel.to_wire() ^ first.rotate_left(7));
            seen[usize::from(stage >= 80)] = true;
            assert_eq!(
                stage >= 80,
                age >= 30,
                "grab should switch to squeezing after ten frames"
            );
            let (defs, assets) = w.visuals.assets.as_mut().unwrap();
            let picture = assets.animation_frame(defs, clip, stage).unwrap().frame;
            let stamped = sprites
                .iter()
                .filter(|e| {
                    e.entity == Handle(vessel.to_wire())
                        && Arc::ptr_eq(&e.frame, &picture)
                        && !e.pickable
                        && e.pick_through
                })
                .count();
            assert_eq!(stamped, 1, "frame={frame} age={age} stage={stage}");
            if let Some(pixels) = pixels {
                if previous.is_some_and(|p| p != pixels) {
                    changed += 1;
                }
                previous = Some(pixels);
            }
        } else if let Some(first) = start {
            let (defs, assets) = w.visuals.assets.as_mut().unwrap();
            let last = matrix.stage(
                frame - first - 1,
                facing,
                vessel.to_wire() ^ first.rotate_left(7),
            );
            let picture = assets.animation_frame(defs, clip, last).unwrap().frame;
            assert!(!sprites.iter().any(|e| Arc::ptr_eq(&picture, &e.frame)));
            released = true;
            break;
        }
        if tick == 76 {
            assert!(w.host.sim().health(vessel).unwrap().0 < hp);
            let rescuer = spawn_at(&mut w, "DLPH", PLAYER, offset(-2));
            let ability = w.host.symbols().ability("Ability_FreeShip").unwrap();
            w.host
                .step(&[Command::RequestAbility {
                    house: PLAYER,
                    caster: rescuer.into(),
                    ability,
                }])
                .unwrap();
            let cast = w.host.sim().cast_sessions(rescuer)[0].id;
            w.host
                .step(&[Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: rescuer.into(),
                    cast,
                    target: AbilityTarget::Entity(vessel),
                }])
                .unwrap();
        } else {
            w.host.step(&[]).unwrap();
        }
    }
    assert!(w.host.sim().is_alive(attacker) && released && seen == [true, true] && changed >= 3);
    println!(
        "naval attachment: initial frame={now} active={start:?}, captures={frames}, changed={changed}"
    );
}
