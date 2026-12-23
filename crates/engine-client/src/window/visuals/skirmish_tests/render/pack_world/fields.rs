// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_field_relights_only_the_authorized_view() {
    let mut w = World::match_view(
        "[Settings]\nSide=6\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "DeploySoviet",
        "NACNST",
    );
    w.host.enable_presentation();
    let soldier = beams::spawn(&mut w, "DESO", PLAYER, [5, 5]);
    for _ in 0..60 {
        w.host.step(&[]).unwrap();
    }
    w.frame = w.host.snapshot_for(PLAYER, None);
    let actor = Handle(soldier.to_wire());
    let body = w.frame.entities.iter().find(|e| e.handle == actor).unwrap();
    let position = |a: i64| a as f32 / crate::Q32 as f32;
    w.camera.center = project(position(body.x), position(body.y), position(body.z));
    w.camera.center[1] -= 10.;
    w.camera.zoom = 1.65;
    let ability = w.host.symbols().ability("DesoDeploy").unwrap();
    let record = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let mut fired = false;
    for i in 0..46 {
        match i {
            3 => beams::spawn_now(&mut w, "BRUTE", OPPONENT, [7, 4]),
            21 => w
                .host
                .step(&[Command::RequestAbility {
                    house: PLAYER,
                    caster: soldier.into(),
                    ability,
                }])
                .map(|_| ())
                .unwrap(),
            _ => {
                w.host.step(&[]).unwrap();
            }
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        fired |= w
            .frame
            .transient_fx
            .cues
            .iter()
            .any(|cue| matches!(cue.kind,CueKind::WeaponFired{source,..} if source==actor));
        assert_eq!(w.frame.fields.is_empty(), i < 21);
        if record || matches!(i, 0 | 6 | 25 | 45) {
            let visible = w.draw("radiation", &format!("{i:02}"));
            if i == 45 {
                assert!(w.frame.fields.iter().any(|entry| entry.level == 500));
                // Substitute only the authorized field projection, keeping all
                // positions, art and animation clocks exactly the same.
                let fields = std::mem::take(&mut w.frame.fields);
                let hidden = w.render_scene();
                let green = visible
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(hidden.as_chunks::<4>().0.iter())
                    .filter(|(on, off)| on[1] > off[1] && on[0] < off[0])
                    .count();
                assert!(green > 500, "green pixels: {green}");
                w.frame.fields = fields;
                assert!(w.render_scene() == visible);
            }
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
        }
    }
    assert!(fired);
}
