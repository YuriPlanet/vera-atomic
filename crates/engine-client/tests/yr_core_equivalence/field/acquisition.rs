// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const FOE: HouseId = HouseId(1);

fn field() -> (Match, Symbols) {
    let paths = inputs();
    let symbols = paths[0].symbols.clone();
    let mut game = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    for (sim, workers) in game.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(workers));
        sim.set_presentation_enabled(workers == 4);
    }
    (game, symbols)
}

fn foe(m: &Match, s: &Symbols, name: &str) -> EntityId {
    m.sims[0]
        .entities()
        .find(|&e| m.sims[0].owner(e) == Some(FOE) && m.sims[0].template(e) == s.template(name))
        .unwrap()
}

#[test]
fn fixed_mount_follows_only_its_committed_target_and_keeps_the_body_authoritative() {
    let (mut m, s) = field();
    m.step(&[
        spawn(&s, PLAYER, "TNKD", 10, 10),
        spawn(&s, FOE, "SMCV", 10, 14),
        spawn(&s, FOE, "AMCV", 25, 25),
    ]);
    let tank = unit(&m.sims[0], &s, "TNKD");
    let target = foe(&m, &s, "SMCV");
    let gun = s.ability("TNKDPrimary").unwrap();
    let original = m.sims[0].position(tank);
    m.until(2);
    let heading = m.sims[0].facing(tank).unwrap();
    let due = m.sims[0].ability_cooldown_until(tank, gun).unwrap();
    m.until(m.frame + 3);
    let turn = m.sims[0].facing(tank).unwrap();
    assert_ne!(heading, turn);
    assert_eq!(m.sims[0].position(tank), original);
    assert_eq!(m.sims[0].aim_facing(tank), None);
    assert_eq!(m.sims[0].ability_cooldown_until(tank, gun), Some(due));
    m.step(&[
        Command::Despawn { entity: target },
        spawn(&s, FOE, "AMCV", 10, 7),
    ]);
    m.until(m.frame + 5);
    assert_eq!(m.sims[0].facing(tank), Some(turn));
}

#[test]
fn first_scan_spreads_automatic_work_but_explicit_targets_are_immediate() {
    let (mut m, s) = field();
    let mut wave: Vec<_> = (0..6)
        .map(|i| spawn(&s, PLAYER, "TNKD", 5 + i, 10))
        .collect();
    wave.push(spawn(&s, FOE, "AMCV", 8, 12));
    m.step(&wave);
    let tanks = find(&m.sims[0], &s, "TNKD");
    let gun = s.ability("TNKDPrimary").unwrap();
    let ready = |m: &Match, i: usize| m.sims[0].ability_cooldown_until(tanks[i], gun);
    assert!(ready(&m, 0).is_some());
    assert_eq!(ready(&m, 5), None);
    m.step(&[Command::Attack {
        house: PLAYER,
        entities: vec![tanks[5]],
        target: foe(&m, &s, "AMCV"),
    }]);
    assert!(ready(&m, 5).is_some());
    for i in 1..5 {
        m.until(i + 1);
        assert!(ready(&m, i).is_some());
        if i < 4 {
            assert!(ready(&m, i + 1).is_none());
        }
    }
}

#[test]
fn mixed_attack_move_holds_waypoints_pursues_a_live_contact_then_resumes() {
    let (mut m, s) = field();
    m.step(&[
        spawn(&s, PLAYER, "ZEP", 8, 10),
        spawn(&s, PLAYER, "ENGINEER", 5, 18),
        spawn(&s, FOE, "SMCV", 9, 10),
        spawn(&s, FOE, "AMCV", 25, 25),
    ]);
    let air = unit(&m.sims[0], &s, "ZEP");
    let ground = unit(&m.sims[0], &s, "ENGINEER");
    let enemy = foe(&m, &s, "SMCV");
    let goal = CellCoord { x: 15, y: 10 };
    let pos = |m: &Match, e| m.sims[0].position(e).unwrap().cell_floor();
    m.step(&[Command::AttackMove {
        house: PLAYER,
        entities: vec![air, ground],
        target: goal,
        append: false,
    }]);
    m.step(&[Command::Move {
        house: FOE,
        entities: vec![enemy],
        target: CellCoord { x: 9, y: 15 },
        append: false,
    }]);
    m.until(205);
    assert!(
        pos(&m, air).y >= 12,
        "{:?} {:?}",
        pos(&m, air),
        pos(&m, enemy)
    );
    assert!(pos(&m, ground).x > 5);
    m.step(&[Command::Despawn { entity: enemy }]);
    m.until(900);
    assert_eq!(pos(&m, air), goal);
    assert_eq!(pos(&m, ground), goal);
}

#[test]
fn passive_search_respects_travel_but_attack_move_and_independent_weapon_orders_remain_live() {
    for (kind, weapon, moving) in [
        ("HTNK", "HTNKPrimary", true),
        ("TNKD", "TNKDPrimary", false),
    ] {
        let (mut m, s) = field();
        m.step(&[
            spawn(&s, PLAYER, kind, 7, 8),
            spawn(&s, FOE, "SMCV", 25, 25),
        ]);
        let unit = unit(&m.sims[0], &s, kind);
        let target = CellCoord { x: 17, y: 8 };
        let gun = s.ability(weapon).unwrap();
        let fired = |m: &Match| m.sims[0].ability_cooldown_until(unit, gun).is_some();
        m.step(&[
            Command::Move {
                house: PLAYER,
                entities: vec![unit],
                target,
                append: false,
            },
            spawn(&s, FOE, "AMCV", 10, 10),
        ]);
        m.until(21);
        assert!(m.sims[0].position(unit).unwrap().cell_floor().x < target.x);
        assert_eq!(fired(&m), moving, "{kind}");
        if !moving {
            m.step(&[Command::AttackMove {
                house: PLAYER,
                entities: vec![unit],
                target,
                append: false,
            }]);
            m.until(m.frame + 6);
            assert!(fired(&m), "{kind}");
        }
    }
}

#[test]
fn attack_move_ignores_an_unarmed_yard_and_explicit_attack_still_hurts_it() {
    let (mut m, s) = field();
    m.step(&[
        spawn(&s, PLAYER, "HTNK", 5, 10),
        spawn(&s, FOE, "NACNST", 8, 12),
    ]);
    let unit = unit(&m.sims[0], &s, "HTNK");
    let yard = foe(&m, &s, "NACNST");
    let full = m.sims[0].health(yard).unwrap().0;
    let gun = s.ability("HTNKPrimary").unwrap();
    let goal = CellCoord { x: 11, y: 10 };
    m.step(&[Command::AttackMove {
        house: PLAYER,
        entities: vec![unit],
        target: goal,
        append: false,
    }]);
    m.until(180);
    assert_eq!(m.sims[0].position(unit).unwrap().cell_floor(), goal);
    assert_eq!(m.sims[0].ability_cooldown_until(unit, gun), None);
    assert_eq!(m.sims[0].health(yard).unwrap().0, full);
    m.step(&[Command::Attack {
        house: PLAYER,
        entities: vec![unit],
        target: yard,
    }]);
    m.until(m.frame + 45);
    assert!(m.sims[0].health(yard).unwrap().0 < full);
}

#[test]
fn cursor_previews_are_private_bounded_and_do_not_issue_or_retarget_orders() {
    let (mut m, s) = field();
    m.step(&[
        spawn(&s, PLAYER, "BRUTE", 10, 10),
        spawn(&s, FOE, "E2", 11, 10),
        spawn(&s, FOE, "HTNK", 13, 11),
    ]);
    let brute = unit(&m.sims[0], &s, "BRUTE");
    let foot = foe(&m, &s, "E2");
    let hull = foe(&m, &s, "HTNK");
    let sim = &m.sims[0];
    let preview = |viewer, id| {
        sim.preview_order_weapon(viewer, brute, engine_sim::AbilityTarget::Entity(id), false)
    };
    for _ in 0..32 {
        assert_eq!(
            preview(PLAYER, foot),
            Some((s.ability("BRUTEPrimary").unwrap(), true))
        );
        assert_eq!(
            preview(PLAYER, hull),
            Some((s.ability("BRUTESecondary").unwrap(), false))
        );
        assert_eq!(preview(FOE, foot), None);
        assert_eq!(preview(PLAYER, brute), None);
    }
    assert_eq!(sim.ordered_weapon(PLAYER, brute), None);
    m.step(&[
        Command::Despawn { entity: hull },
        spawn(&s, FOE, "E2", 13, 11),
    ]);
    assert_eq!(
        m.sims[0].preview_order_weapon(
            PLAYER,
            brute,
            engine_sim::AbilityTarget::Entity(hull),
            true
        ),
        None
    );
}

#[test]
fn emplacements_mount_facing_screen_north_without_rotating_their_foundation() {
    let (mut m, s) = field();
    let sites = ["NALASR", "NASAM", "GTGCAN", "NAFLAK", "YAREFN", "YAGGUN"];
    for (i, name) in sites.into_iter().enumerate() {
        m.step(&[spawn(&s, PLAYER, name, 6 + 5 * i as i32, 10)]);
        for sim in &m.sims {
            let mount = unit(sim, &s, name);
            assert_eq!(sim.aim_facing(mount), Some(40960), "{name}");
            assert_eq!(sim.facing(mount), Some(0));
        }
    }
}
