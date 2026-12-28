// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compare each silo body with the exact same frame drawn without it.
use super::*;
use std::sync::Arc;

fn check_silo_body(w: &mut World, id: EntityId, stage: &str, age: u64, label: &str) -> Vec<u8> {
    observe(w, PLAYER, false);
    let e = actor(w, id);
    let tick = w.frame.frame;
    let frame = if stage == "Layer_Standby" {
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        assets
            .resolve_frame(
                cfg,
                &e,
                crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
            )
            .unwrap()
            .frame
    } else {
        layer(w, e, stage, age)
            .unwrap_or_else(|| panic!("{stage} at age {age}, tick {tick}"))
            .frame
            .clone()
    };
    let full = w.render_scene();
    capture::png(
        "superweapon-cycle",
        label,
        w.camera.size.map(|x| x as u32),
        &full,
    );
    let instances = &mut w.visuals.sprites.instances;
    let i = instances
        .iter()
        .position(|s| s.entity == e.handle && s.primary && Arc::ptr_eq(&s.frame, &frame))
        .unwrap();
    let item = instances.remove(i);
    let without = w.render_scene();
    w.visuals.sprites.instances.insert(i, item);
    let changed = full
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    eprintln!("{label}: {stage} changed {changed} pixels");
    assert!(changed > 100, "{label} is hidden by the host");
    full
}

#[test]
#[ignore = "installed skirmish art and GPU"]
fn retail_silo_hatch_follows_public_countdown_and_real_missile_launch() {
    let mut w = World::match_view(
        "[Settings]\nSide=8\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\nSuperWeapons=Yes\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    power(&mut w);
    let silo = beams::place(&mut w, "NAMISL", [-3, 0]);
    let cell = w.host.sim().position(silo).unwrap().cell_floor();
    w.camera.center = project_cell(cell.x + 1, cell.y + 1, w.index.height(cell.x, cell.y));
    w.camera.center[1] -= 55.;
    let clock = engine_schema::UiBindingId(
        w.host
            .symbols()
            .iter()
            .find(|s| s.kind == engine_schema::RuleKind::UiBinding && s.name == "Nuke_Clock")
            .unwrap()
            .id,
    );
    let advance = |w: &mut World, n| {
        for _ in 0..n {
            w.host.step(&[]).unwrap();
        }
    };
    advance(&mut w, 90);
    let left = w.host.sim().public_timers(clock)[0].unwrap().0;
    advance(&mut w, left - 901);
    let initial = check_silo_body(&mut w, silo, "Layer_Standby", 0, "01-closed");
    advance(&mut w, 1);
    observe(&mut w, PLAYER, false);
    advance(&mut w, 32);
    check_silo_body(&mut w, silo, "Layer_Open", 32, "02-opening");
    advance(&mut w, 32);
    check_silo_body(&mut w, silo, "Layer_Ready", 0, "03-open");
    let left = w.host.sim().public_timers(clock)[0].unwrap().0;
    advance(&mut w, left);
    launch(&mut w, silo.into(), "NukeSpecial", [10, 10]);
    assert!(w.host.sim().public_timers(clock)[0].unwrap().0 > 900);
    observe(&mut w, PLAYER, false);
    advance(&mut w, 32);
    check_silo_body(&mut w, silo, "Layer_Close", 32, "04-closing");
    advance(&mut w, 32);
    let closed = check_silo_body(&mut w, silo, "Layer_Standby", 0, "05-closed");
    assert!(initial == closed, "residual frame after launch");
}
