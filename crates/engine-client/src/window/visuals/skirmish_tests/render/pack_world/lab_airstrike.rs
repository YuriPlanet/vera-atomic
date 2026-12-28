// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! J39 real-retail-map offscreen frame sequences for secret lab authorization and
//! BORIS airstrike. Saved only when VERA_TEST_ARTIFACT_DIR points to a local folder.

mod markers;

use super::beams::{place, spawn};
use super::*;

fn battlefield() -> World {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    w
}

fn focus(w: &mut World, id: EntityId) {
    let cell = w.host.sim().position(id).unwrap().cell_floor();
    w.camera.center = project_cell(cell.x + 1, cell.y + 1, w.index.height(cell.x, cell.y));
    w.camera.center[1] -= 20.;
    w.camera.size = [560., 340.];
}

fn lab_frame(w: &mut World, seq: u32, keyframe: bool) -> Option<Vec<u8>> {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    w.draw_sample("secret_lab", &format!("f{seq:03}"), keyframe)
}

fn cash_of(w: &World) -> i64 {
    w.host
        .sim()
        .counter(
            engine_sim::ScopeTarget::House(PLAYER),
            w.host.symbols().counter("Economy_Credits").unwrap(),
        )
        .unwrap()
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_secret_lab_capture_grant_and_loss_capture_frames() {
    let mut w = battlefield();
    let snipe_tag = w.host.symbols().tag("Support_LabSNIPE").unwrap();
    let snipe_ab = w.host.symbols().ability("SNIPE_Train").unwrap();
    let capture_ab = w.host.symbols().ability("Engineer_Capture").unwrap();

    let barracks = place(&mut w, "NAHAND", [4, 3]);
    // Reuse one clear pad on The Alamo. Discard only successful draws.
    let snipe_lab = (0..96)
        .find_map(|_| {
            let lab = spawn(&mut w, "CASLAB", OPPONENT, [7, 5]);
            if w.host
                .sim()
                .has_tag(engine_sim::ScopeTarget::Entity(lab), snipe_tag)
            {
                Some(lab)
            } else {
                w.host.step(&[Command::Despawn { entity: lab }]).unwrap();
                None
            }
        })
        .expect("SNIPE from the actual lab pool");
    let lab_pos = w.host.sim().position(snipe_lab).unwrap().cell_floor();
    focus(&mut w, snipe_lab);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    w.camera.center[0] -= 80.;
    w.camera.zoom = 1.25;
    let eng = spawn(&mut w, "ENGINEER", PLAYER, [3, 8]);
    assert_eq!(
        w.host
            .sim()
            .observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(false),
        "SNIPE denied on PLAYER barracks before capture"
    );

    let px_pre = lab_frame(&mut w, 0, true).unwrap();
    for i in 1..10 {
        w.host.step(&[]).unwrap();
        lab_frame(&mut w, i, false);
    }

    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: eng.into(),
            ability: capture_ab,
        }])
        .unwrap();
    lab_frame(&mut w, 10, false);
    let cast = w
        .host
        .sim()
        .cast_sessions(eng)
        .first()
        .expect("capture cast started")
        .id;
    w.host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: eng.into(),
            cast,
            target: AbilityTarget::Entity(snipe_lab),
        }])
        .unwrap();

    lab_frame(&mut w, 11, false);
    let mut capture_seq = None;
    for seq in 12..262_u32 {
        w.host.step(&[]).unwrap();
        let captured = w.host.sim().owner(snipe_lab) == Some(PLAYER);
        lab_frame(&mut w, seq, captured);
        if captured {
            capture_seq = Some(seq);
            break;
        }
    }
    let capture_seq = capture_seq.unwrap_or_else(|| {
        panic!(
            "capture timed out: eng_pos={:?} lab_pos=({}, {}) sessions={}",
            w.host.sim().position(eng).map(|p| p.cell_floor()),
            lab_pos.x,
            lab_pos.y,
            w.host.sim().cast_sessions(eng).len()
        )
    });
    assert_eq!(
        w.host
            .sim()
            .observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(true),
        "SNIPE admitted after lab capture"
    );
    let grant_seq = capture_seq + 11;
    for seq in (capture_seq + 1)..grant_seq {
        w.host.step(&[]).unwrap();
        lab_frame(&mut w, seq, false);
    }
    w.host.step(&[]).unwrap();
    let px_grant = lab_frame(&mut w, grant_seq, true).unwrap();
    assert!(
        px_pre != px_grant,
        "captured lab differs from pre-capture pixels"
    );

    let cash_before = cash_of(&w);
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: barracks.into(),
            ability: snipe_ab,
        }])
        .unwrap();
    let base_seq = grant_seq + 1;
    lab_frame(&mut w, base_seq, true);
    for seq in base_seq + 1..(base_seq + 20) {
        w.host.step(&[]).unwrap();
        lab_frame(&mut w, seq, false);
    }
    assert!(
        cash_of(&w) < cash_before,
        "SNIPE charge debited Economy_Credits"
    );
    let loss_seq = base_seq + 20;
    w.host
        .step(&[Command::Despawn { entity: snipe_lab }])
        .unwrap();
    for seq in loss_seq..(loss_seq + 12) {
        lab_frame(&mut w, seq, seq == loss_seq);
        w.host.step(&[]).unwrap();
    }
    assert_eq!(
        w.host
            .sim()
            .observe_production_admission(PLAYER, barracks, snipe_ab, &mut 16_384),
        Ok(false),
        "SNIPE admission revoked after lab loss"
    );
    assert_eq!(
        cash_of(&w),
        cash_before,
        "lab order charge refunded once after loss"
    );
    println!(
        "j39_secret_lab_frames group=secret_lab capture_keyframe={capture_seq} loss_keyframe={loss_seq} frame_count={} fps=15",
        loss_seq + 12
    );
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_boris_airstrike_sortie_frames() {
    let mut w = battlefield();
    let target = place(&mut w, "NAPOWR", [4, 3]);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let boris = spawn(&mut w, "BORIS", OPPONENT, [10, 5]);
    let aim = AbilityTarget::Entity(target);
    let (preview, _) = w
        .host
        .sim()
        .preview_order_weapon(OPPONENT, boris, aim, true)
        .unwrap();
    assert_eq!(Some(preview), w.host.symbols().ability("Ability_MarkSite"));
    let cfg = w.visuals.config().unwrap();
    assert_eq!(
        cfg.cursors.clips[&cfg.ability_cursor(preview).unwrap()].start,
        480
    );
    focus(&mut w, target);
    // Include the approach above the target as well as the ground impact.
    w.camera.size = [720., 480.];
    w.camera.center[1] -= 105.;
    w.camera.zoom = 1.1;
    w.host
        .step(&[Command::ForceAttack {
            house: OPPONENT,
            entities: vec![boris],
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();

    let plane_t = w.host.symbols().template("BPLN").unwrap();
    let round_t = w.host.symbols().template("Mig_Projectile").unwrap();
    let mut first_plane = None;
    let mut first_round = None;
    let mut last_plane = 0_u32;
    let mut max_planes = 0;
    let mut saved = 0_u32;
    const APPROACH: u32 = 470;
    let mut departed = false;
    let mut visible_aircraft = BTreeSet::new();
    for seq in 0..1500_u32 {
        w.host.step(&[]).unwrap();
        let planes = w
            .host
            .sim()
            .entities()
            .filter(|&e| w.host.sim().template(e) == Some(plane_t))
            .count();
        let rounds = w
            .host
            .sim()
            .entities()
            .filter(|&e| w.host.sim().template(e) == Some(round_t))
            .count();
        max_planes = max_planes.max(planes);
        if planes >= 2 && first_plane.is_none() {
            first_plane = Some(seq);
        }
        if rounds > 0 && first_round.is_none() {
            first_round = Some(seq);
        }
        if planes > 0 {
            last_plane = seq;
        }
        // Simulate ingress from the map edge, capture the uninterrupted target pass.
        if seq >= APPROACH {
            w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
            let mut pixels = w.draw_sample(
                "boris_airstrike",
                &format!("f{seq:03}"),
                seq == APPROACH || first_round == Some(seq) || planes == 0,
            );
            for plane in w
                .frame
                .entities
                .iter()
                .filter(|e| e.template_id == plane_t.0)
                .map(|e| e.handle)
                .collect::<Vec<_>>()
            {
                if visible_aircraft.contains(&plane)
                    || !w.visuals.sprites.instances.iter().any(|s| {
                        let [x, y, z] = s.position;
                        let [u, v] = w.camera.screen(project(x, y, z));
                        s.entity == plane
                            && s.primary
                            && (40.0..680.).contains(&u)
                            && (40.0..440.).contains(&v)
                    })
                {
                    continue;
                }
                // Share the unmodified image between all body probes on this frame.
                let full = pixels.get_or_insert_with(|| w.render_scene());
                let sprites = w.visuals.sprites.instances.clone();
                w.visuals
                    .sprites
                    .instances
                    .retain(|s| s.entity != plane || !s.primary);
                let without_body = w.render_scene();
                w.visuals.sprites.instances = sprites;
                if *full != without_body {
                    visible_aircraft.insert(plane);
                }
            }
        }
        saved = seq + 1;
        if first_round.is_some() && planes == 0 {
            departed = true;
            break;
        }
    }
    assert!(departed, "aircraft failed to exit after attack");
    assert_eq!(
        visible_aircraft.len(),
        2,
        "both aircraft bodies must contribute visible pixels"
    );
    assert!(first_round.is_some_and(|f| f > APPROACH));
    assert_eq!(max_planes, 2, "normal BORIS launches exactly 2 BPLNs");
    let drawn = saved - APPROACH;
    println!(
        "j39_boris_frames group=boris_airstrike first_plane={first_plane:?} first_round={first_round:?} last_plane={last_plane} simulated={saved} first_draw={APPROACH} frame_count={drawn}"
    );
}
