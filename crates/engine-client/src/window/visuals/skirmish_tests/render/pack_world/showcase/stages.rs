// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn range_world() -> World {
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w
}

fn along(p: CellCoord, d: i32) -> CellCoord {
    CellCoord {
        x: p.x + d,
        y: p.y - d,
    }
}
fn level_line(w: &World, p: CellCoord, distance: i32) -> bool {
    let map = w.host.map();
    let height = map.cell(p).unwrap().height;
    (0..=distance).all(|d| {
        let q = along(p, d);
        map.is_playable(q) == Some(true)
            && map
                .cell(q)
                .is_some_and(|t| t.height == height && t.ramp == 0)
    })
}
fn land_firing_line(w: &World) -> CellCoord {
    // Stay near the original starting area, clear of the map-edge shroud.
    w.host
        .map()
        .cells()
        .map(|(p, _)| p)
        .filter(|&p| {
            (0..=9).all(|d| {
                let q = along(p, d);
                is_land(w, q.x, q.y)
            }) && level_line(w, p, 9)
        })
        .min_by_key(|&p| {
            let mid = along(p, 5);
            mid.x.abs_diff(w.anchor.x) + mid.y.abs_diff(w.anchor.y)
        })
        .expect("level land firing line")
}

fn record(w: &mut World, group: &str, tick: usize) {
    let hash = w.host.sim().state_hash();
    snap(w);
    let check_warheads = group == "m10-pair" && matches!(tick, 17 | 68);
    if check_warheads
        || std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some()
        || (group == "m102-seat" && matches!(tick, 6 | 15 | 18 | 21 | 34 | 70..=76 | 82 | 85 | 92))
        || tick.is_multiple_of(90)
        || (group == "m10-fv" && tick % 32 == 18)
    {
        let pixels = w.draw(group, &format!("{tick:04}"));
        assert!(!pixels.is_empty());
        if check_warheads {
            // Fixed 620x280 view, tips above the bow, before either exhaust starts.
            // Unmapped DMISL uses the source palette's red ramp on this yellow ship.
            let mut yellow = 0;
            let mut red = 0;
            let mut white = 0;
            let (rows, _) = pixels.as_chunks::<{ 620 * 4 }>();
            for row in &rows[174..205] {
                for rgb in &row.as_chunks::<4>().0[60..107] {
                    white += usize::from(rgb[..3].iter().all(|&channel| channel > 190));
                    yellow += usize::from(rgb[0] > 150 && rgb[1] > 150 && rgb[2] < 100);
                    red += usize::from(rgb[0] > 100 && rgb[1] < rgb[0] / 2 && rgb[2] < rgb[0] / 2);
                }
            }
            // Both rounds must remain in front of the deck. With ground sorting
            // the far one was cut off (135 and 152 bright pixels respectively).
            let minimum = if tick == 17 { 200 } else { 170 };
            assert!(white >= minimum, "deck clipped at {tick}: {white} whites");
            assert!(
                yellow >= 10 && red == 0,
                "warheads: {yellow} yellow, {red} red"
            );
        }
    }
    assert_eq!(hash, w.host.sim().state_hash());
}

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_staged_crew_changes() {
    let mut w = range_world();
    clear_sim(&mut w);
    let fv = beams::spawn(&mut w, "FV", PLAYER, [4, 6]);
    let mut previous = None;
    let mut tick = 0;
    for name in ["E1", "ENGINEER", "GGI"] {
        let passenger = beams::spawn(&mut w, name, PLAYER, [3, 6]);
        snap(&mut w);
        cam(&mut w, Some(fv), 3., -10.);
        w.camera.size = [300., 232.];
        let request = |caster: engine_sim::EntityId, action: &str| Command::RequestAbility {
            house: PLAYER,
            caster: caster.into(),
            ability: w.host.symbols().ability(action).unwrap(),
        };
        let enter = request(passenger, "Ability_EmbarkCarrier");
        let exit = request(fv, "Ability_ExitCarrier");
        for i in 0..32 {
            let command = match i {
                6 => Some(enter.clone()),
                7 => Some(Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: passenger.into(),
                    cast: w.host.sim().cast_sessions(passenger)[0].id,
                    target: AbilityTarget::Entity(fv),
                }),
                26 => Some(exit.clone()),
                _ => None,
            };
            w.host.step(command.as_slice()).unwrap();
            record(&mut w, "m10-fv", tick);
            if i == 18 {
                assert_eq!(w.host.sim().container_templates(fv).count(), 1);
                let frame = w.render_scene();
                assert_ne!(previous.as_ref(), Some(&frame));
                previous = Some(frame);
            }
            tick += 1;
        }
        assert_eq!(w.host.sim().container_templates(fv).count(), 0);
        w.host
            .step(&[Command::Despawn { entity: passenger }])
            .unwrap();
    }
}

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_staged_salvo_and_replenishment() {
    verify_salvo(range_world(), "DRED", "m10-pair", 4, 480);
}

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_staged_land_replenishment() {
    verify_salvo(range_world(), "V3", "m10-single", 2, 780);
}

fn verify_salvo(mut w: World, name: &str, group: &str, shots: usize, frames: usize) {
    clear_sim(&mut w);
    let (start, end) = if name == "DRED" {
        let sea = w
            .host
            .map()
            .cells()
            .map(|(p, _)| p)
            .find(|&p| {
                let end = along(p, 8);
                is_water(&w, p.x, p.y) && is_water(&w, end.x, end.y) && level_line(&w, p, 8)
            })
            .expect("level water firing line");
        (sea, along(sea, 8))
    } else {
        let line = land_firing_line(&w);
        (along(line, 1), along(line, 9))
    };
    let actor = spawn_at(&mut w, name, PLAYER, start);
    let observer = spawn_at(
        &mut w,
        if name == "DRED" { "SAPC" } else { "SMCV" },
        PLAYER,
        end,
    );
    snap(&mut w);
    cam_pair(&mut w, actor, observer, 1., -65.);
    w.camera.size = [620., 280.];
    let rocket = w
        .host
        .symbols()
        .template(if name == "DRED" {
            "DredLauncher_Projectile"
        } else {
            "V3Launcher_Projectile"
        })
        .unwrap();
    let mut launched = Vec::new();
    let mut impacts = 0;
    for n in 0..8 {
        w.host.step(&[]).unwrap();
        record(&mut w, group, n);
    }
    for i in 0..frames {
        let order = (i == 0).then(|| Command::ForceAttack {
            house: PLAYER,
            entities: vec![actor],
            target: AbilityTarget::Cell(end),
        });
        w.host.step(order.as_slice()).unwrap();
        for event in w.host.sim().presentation_events() {
            match event {
                engine_sim::PresentationEvent::ProjectileLaunched {
                    source, projectile, ..
                } if *source == actor => {
                    launched.push(*projectile);
                }
                engine_sim::PresentationEvent::ProjectileArrived { projectile, .. }
                    if launched.contains(projectile) =>
                {
                    impacts += 1
                }
                _ => {}
            }
        }
        let sim = w.host.sim();
        if i == 0 {
            assert_eq!(sim.facing(actor), Some(0));
        }
        for id in sim
            .entities()
            .filter(|&id| sim.template(id) == Some(rocket))
        {
            if let Some([x, y, _]) = sim.held_direction(id) {
                assert!(x > 0);
                assert_eq!(
                    y, 0,
                    "stored yaw moved toward diagonal target while still on deck"
                );
            }
        }
        record(&mut w, group, i + 8);
        if impacts >= shots {
            break;
        }
    }
    assert!(
        launched.len() >= shots && impacts >= shots,
        "{name} {launched:?}/{impacts}"
    );
}

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_staged_land_interception_after_launcher_loss() {
    use engine_sim::PresentationEvent;
    let mut w = range_world();
    clear_sim(&mut w);
    let line = land_firing_line(&w);
    let host = spawn_at(&mut w, "V3", PLAYER, along(line, 1));
    let _observer = spawn_at(&mut w, "SMCV", PLAYER, line);
    let end = along(line, 9);
    let target = spawn_at(&mut w, "SMCV", PLAYER, end);
    snap(&mut w);
    cam_pair(&mut w, host, target, 1., -55.);
    w.camera.size = [650., 300.];
    let template = w.host.symbols().template("V3Launcher_Projectile").unwrap();
    w.host
        .step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(end),
        }])
        .unwrap();
    let shot = w
        .host
        .sim()
        .entities()
        .find(|&id| w.host.sim().template(id) == Some(template))
        .expect("held rocket");
    for distance in [5, 6] {
        spawn_at(&mut w, "HTK", OPPONENT, along(line, distance));
    }
    let mut released = None;
    let mut intercepted = None;
    for i in 0..240 {
        let lose = released.is_some_and(|tick| i == tick + 2);
        if lose {
            assert!(w.host.sim().health(shot).is_some());
        }
        let command = lose.then_some(Command::Despawn { entity: host });
        w.host.step(command.as_slice()).unwrap();
        for event in w.host.sim().presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched { projectile, .. } if *projectile == shot => {
                    assert_eq!(released.replace(i), None)
                }
                PresentationEvent::EntityDestroyed {
                    entity,
                    warhead: Some(_),
                    ..
                } if *entity == shot => assert_eq!(intercepted.replace(i), None),
                PresentationEvent::ProjectileArrived { projectile, .. } if *projectile == shot => {
                    panic!("intercepted rocket hit target")
                }
                _ => {}
            }
        }
        record(&mut w, "m10-intercept", i);
        if intercepted.is_some_and(|tick| i >= tick + 18) {
            break;
        }
    }
    assert!(w.host.sim().health(host).is_none());
    assert!(intercepted.expect("air defense hit") > released.expect("released") + 2);
    eprintln!("release={released:?} intercepted={intercepted:?}");
}

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_staged_emplacement_and_passenger_fire() {
    fn changed_pixels(a: &[u8], b: &[u8]) -> usize {
        assert_eq!(a.len(), b.len());
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count()
    }
    for (name, rider, group) in [
        ("NATBNK", "HTNK", "m102-seat"),
        ("NABNKR", "E1", "m102-ports"),
        ("BFRT", "E2", "m102-carrier"),
    ] {
        let mut w = World::alamo();
        w.host.enable_presentation();
        let host = if name == "BFRT" {
            beams::spawn(&mut w, name, PLAYER, [5, 4])
        } else {
            beams::place(&mut w, name, [5, 4])
        };
        for _ in 0..65 {
            w.host.step(&[]).unwrap();
        }
        let passenger = beams::spawn(&mut w, rider, PLAYER, [5, 3]);
        snap(&mut w);
        cam(&mut w, Some(host), 2., -5.);
        w.camera.size = [440., 288.];
        let request = |caster: engine_sim::EntityId, action: &str| Command::RequestAbility {
            house: PLAYER,
            caster: caster.into(),
            ability: w.host.symbols().ability(action).unwrap(),
        };
        let enter = request(passenger, "Ability_EmbarkCarrier");
        let exit = request(host, "Ability_ExitCarrier");
        let end = CellCoord {
            x: w.anchor.x + 8,
            y: w.anchor.y + 2,
        };
        let mut fired = false;
        let mut path = Vec::new();
        for tick in 0..100 {
            let command = match tick {
                5 => Some(enter.clone()),
                6 => Some(Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: passenger.into(),
                    cast: w.host.sim().cast_sessions(passenger)[0].id,
                    target: AbilityTarget::Entity(host),
                }),
                52 => Some(Command::ForceAttack {
                    house: PLAYER,
                    entities: vec![host],
                    target: AbilityTarget::Cell(end),
                }),
                72 => Some(exit.clone()),
                _ => None,
            };
            w.host.step(command.as_slice()).unwrap();
            if tick == 24 {
                assert_eq!(w.host.sim().container_templates(host).count(), 1, "{name}");
            }
            fired|=w.host.sim().presentation_events().iter().any(|e| matches!(e,engine_sim::PresentationEvent::WeaponFired{source,port:Some(_),..} if *source==host));
            record(&mut w, group, tick);
            if name == "NATBNK" && matches!(tick, 6 | 15 | 18 | 21 | 34) {
                let handle = Handle(host.to_wire());
                let all = &w.visuals.sprites.instances;
                let depth = all
                    .iter()
                    .find(|i| i.entity == handle && i.primary)
                    .unwrap()
                    .depth_offset
                    + 64.;
                path.push(
                    all.iter()
                        .find(|i| i.entity == handle && i.depth_offset == depth)
                        .unwrap()
                        .position,
                );
            }
            if name == "NATBNK" && tick == 85 {
                // The hull must remain in front of the floor during release.
                let guest = Handle(passenger.to_wire());
                let full = w.visuals.sprites.instances.clone();
                let pixels = w.render_scene();
                w.visuals.sprites.instances.retain(|i| i.entity != guest);
                let floor = w.render_scene();
                w.visuals.sprites.instances = full;
                let visible = changed_pixels(&pixels, &floor);
                assert!(visible > 1800, "hull clipped on exit: {visible}");
            }
            if name == "NATBNK" && tick == 34 {
                for axis in 0..2 {
                    let travel = path.last().unwrap()[axis] - path[0][axis];
                    assert!(
                        travel.abs() > 0.1
                            && path
                                .windows(2)
                                .all(|p| (p[1][axis] - p[0][axis]) * travel > 0.),
                        "missing approach: {path:?}"
                    );
                }
                // An occupied slot alone cannot prove the VXL cleared the floor's Z shape.
                let occupied = w.draw(group, "0034");
                let full = w.visuals.sprites.instances.clone();
                let handle = Handle(host.to_wire());
                let body = full
                    .iter()
                    .find(|i| i.entity == handle && i.primary)
                    .unwrap();
                let seat = body.depth_offset + 64.;
                w.visuals
                    .sprites
                    .instances
                    .retain(|i| i.entity != handle || i.depth_offset != seat);
                assert!(
                    full.len() - w.visuals.sprites.instances.len() >= 3,
                    "expected hull, turret and barrel"
                );
                let floor = w.render_scene();
                w.visuals.sprites.instances = full;
                let visible = changed_pixels(&occupied, &floor);
                eprintln!("occupied vehicle visible pixels: {visible}");
                assert!(visible > 1200, "seat hidden by the building: {visible}");
            }
        }
        assert!(fired, "missing shot from {name}");
        assert_eq!(w.host.sim().container_templates(host).count(), 0);
    }
}
