// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn single_controller_returns_a_live_vehicle_and_rejects_immune_units() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 10000, &[]);
        sim.step(&[
            spawn(&s, PLAYER, "YURI", 16, 16),
            spawn(&s, HouseId(1), "AMCV", 18, 16),
            spawn(&s, HouseId(1), "BRUTE", 22, 16),
        ])
        .unwrap();
        let source = unit(&sim, &s, "YURI");
        tick(&mut sim, 12);
        assert_eq!(sim.owner_link_count(source), 1, "{:?}", sim.diagnostics());
        assert!(find(&sim, &s, "BRUTE").is_empty());
        let vehicle = unit(&sim, &s, "AMCV");
        request(&mut sim, &s, vehicle, "AMCV_Deploy");
        let yard = unit(&sim, &s, "GACNST");
        assert!(sim.owner_bound(yard));
        assert_eq!(sim.owner_link_count(source), 1);
        // A controlled vehicle may deploy, but may not repack its yard.
        request(&mut sim, &s, yard, "GACNST_Repack");
        assert!(sim.is_alive(yard));
        sim.step(&[Command::Despawn { entity: source }]).unwrap();
        assert_eq!(sim.owner(yard), Some(HouseId(1)));
        assert!(!sim.owner_bound(yard));
    }
}

#[test]
fn tower_caps_at_three_and_power_loss_releases_all() {
    let (mut sim, s) = economy(9, 10000, &[]);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let mcv = unit(&sim, &s, "PCV");
    request(&mut sim, &s, mcv, "PCV_Deploy");
    sim.step(&[
        spawn(&s, PLAYER, "YAPSYT", 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 100,
        },
    ])
    .unwrap();
    let tower = unit(&sim, &s, "YAPSYT");
    place(&mut sim, &s, tower, 15, 10);
    for y in 9..13 {
        sim.step(&[spawn(&s, HouseId(1), "AMCV", 18, y)]).unwrap();
    }
    tick(&mut sim, 330);
    assert_eq!(sim.owner_link_count(tower), 3, "{:?}", sim.diagnostics());
    request(&mut sim, &s, tower, "Structure_TogglePower");
    tick(&mut sim, 2);
    assert_eq!(sim.owner_link_count(tower), 0);
    assert!(find(&sim, &s, "AMCV").is_empty());
    request(&mut sim, &s, tower, "Structure_TogglePower");
    tick(&mut sim, 105);
    assert!(sim.owner_link_count(tower) > 0);
}

#[test]
fn overload_follows_actual_links_instead_of_weapon_damage() {
    let (mut sim, s) = economy(9, 10000, &[]);
    sim.step(&[spawn(&s, PLAYER, "MIND", 12, 12)]).unwrap();
    let host = unit(&sim, &s, "MIND");
    for y in 10..14 {
        sim.step(&[spawn(&s, HouseId(1), "AMCV", 15, y)]).unwrap();
    }
    tick(&mut sim, 70);
    assert_eq!(sim.owner_link_count(host), 4, "{:?}", sim.diagnostics());
    // Native recovery ticks every 14 frames, independently of the 60-frame hits.
    assert_eq!(sim.health(host), Some((450 + 1, 500)));
    tick(&mut sim, 60);
    assert_eq!(sim.health(host), Some((400 + 5, 500)));
    tick(&mut sim, 500);
    assert_eq!(sim.health(host), Some((41, 500)));
    tick(&mut sim, 30);
    assert_eq!(sim.health(host), None);
    assert!(find(&sim, &s, "AMCV").is_empty());
}

#[test]
fn prime_takes_a_paid_exit_once_and_freeing_the_site_leaves_product_alone() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 0, 10000, &[]);
        let rival = HouseId(1);
        // The rival must survive losing its borrowed factory in a short game.
        sim.step(&[
            spawn(&s, PLAYER, "AMCV", 11, 11),
            spawn(&s, rival, "PCV", 45, 35),
        ])
        .unwrap();
        let mcv = unit(&sim, &s, "AMCV");
        request(&mut sim, &s, mcv, "AMCV_Deploy");
        for (name, x, y) in [("GAPOWR", 15, 10), ("GAWEAP", 10, 5)] {
            sim.step(&[spawn(&s, PLAYER, name, 2, 2)]).unwrap();
            let id = unit(&sim, &s, name);
            place(&mut sim, &s, id, x, y);
        }
        let factory = unit(&sim, &s, "GAWEAP");
        let before = funds(&sim, &s);
        request(&mut sim, &s, factory, "MTNK_Train");
        let finish = sim.production_queue(factory)[0].due_frame.unwrap();
        while sim.frame() < finish {
            tick(&mut sim, 1);
        }
        assert_eq!(sim.releasing_product(factory), None);
        tick(&mut sim, 1);
        let product = sim.exit_product(factory).unwrap();
        assert_eq!(sim.owner(product), Some(PLAYER));
        sim.step(&[spawn(&s, rival, "YURIPR", 10, 2)]).unwrap();
        let source = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("YURIPR"))
            .unwrap();
        sim.step(&[Command::Attack {
            house: rival,
            entities: vec![source],
            target: factory,
        }])
        .unwrap();
        tick(&mut sim, 11);
        assert_eq!(sim.owner(factory), Some(rival), "{:?}", sim.diagnostics());
        assert_eq!(sim.owner_link_count(source), 1);
        assert_eq!(sim.owner(product), Some(rival));
        while sim.frame() < finish + 82 {
            tick(&mut sim, 1);
        }
        let tanks: Vec<_> = sim
            .entities()
            .filter(|&id| sim.template(id) == s.template("MTNK"))
            .collect();
        assert_eq!(tanks, [product]);
        assert!(!sim.exit_tethered(product));
        assert_eq!(sim.owner(tanks[0]), Some(rival));
        sim.step(&[Command::Despawn { entity: source }]).unwrap();
        assert_eq!(sim.owner(factory), Some(PLAYER));
        assert_eq!(sim.owner(tanks[0]), Some(rival));
        assert_eq!(funds(&sim, &s), before - 700);
        assert!(sim.production_queue(factory).is_empty());
    }
}

#[test]
fn both_pulses_exclude_friendlies_and_only_the_strong_one_damages_armor() {
    for (name, ability, loss) in [("YURI", "PsiWave", 0), ("YURIPR", "SuperPsiWave", 116)] {
        let (mut sim, s) = economy(9, 10000, &[]);
        sim.step(&[
            spawn(&s, PLAYER, name, 10, 10),
            spawn(&s, PLAYER, "E1", 11, 11),
            spawn(&s, HouseId(1), "AMCV", 11, 10),
            spawn(&s, HouseId(1), "SMCV", 12, 10),
        ])
        .unwrap();
        let source = unit(&sim, &s, name);
        let infantry = unit(&sim, &s, "E1");
        request(&mut sim, &s, infantry, "E1_Deploy");
        tick(&mut sim, 10);
        let ally = unit(&sim, &s, "E1_FormDeployed");
        let other = sim
            .entities()
            .find(|&id| sim.owner(id) == Some(HouseId(1)))
            .unwrap();
        // The infantry subcell offset participates in the 85% edge falloff.
        let health = sim.health(other).unwrap().0;
        assert_eq!(sim.owner(ally), Some(PLAYER));
        let old = sim.health(ally).unwrap();
        request(&mut sim, &s, source, ability);
        assert_eq!(sim.health(ally), Some(old));
        assert_eq!(
            sim.health(other).unwrap().0,
            health - loss,
            "{name} {:?}",
            sim.diagnostics()
        );
        request(&mut sim, &s, source, ability);
        assert_eq!(sim.health(other).unwrap().0, health - loss);
    }
}

#[test]
fn control_roster_requires_real_tech_and_one_prime_per_house() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 25000, &[]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let base = unit(&sim, &s, "PCV");
        request(&mut sim, &s, base, "PCV_Deploy");
        let yard = unit(&sim, &s, "YACNST");
        build(&mut sim, &s, yard, "YAPOWR", 15, 10);
        build(&mut sim, &s, yard, "YAREFN", 17, 13);
        let infantry = build(&mut sim, &s, yard, "YABRCK", 10, 15);
        let factory = build(&mut sim, &s, yard, "YAWEAP", 14, 6);
        for (producer, ability) in [
            (yard, "YAPSYT_Build"),
            (infantry, "YURI_Train"),
            (infantry, "YURIPR_Train"),
            (factory, "MIND_Train"),
        ] {
            let cash = funds(&sim, &s);
            request(&mut sim, &s, producer, ability);
            assert!(sim.production_queue(producer).is_empty(), "{ability}");
            assert_eq!(funds(&sim, &s), cash);
        }
        build(&mut sim, &s, yard, "NAPSIS", 13, 15);
        build(&mut sim, &s, yard, "YAPOWR", 7, 11);
        let before = funds(&sim, &s);
        order(&mut sim, &s, infantry, "YURI_Train", "YURI");
        build(&mut sim, &s, yard, "YAPSYT", 14, 13);
        build(&mut sim, &s, yard, "YATECH", 10, 6);
        order(&mut sim, &s, infantry, "YURIPR_Train", "YURIPR");
        request(&mut sim, &s, infantry, "YURIPR_Train");
        assert!(sim.production_queue(infantry).is_empty());
        order(&mut sim, &s, factory, "MIND_Train", "MIND");
        assert_eq!(funds(&sim, &s), before - 800 - 1500 - 2000 - 1500 - 1750);
    }
}

#[test]
fn vat_copies_only_released_infantry_at_the_installed_house_site() {
    let mut streams = Vec::new();
    for input in inputs() {
        let (mut sim, s) = match_with(input, 9, 25000, &[]);
        sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
        let base = unit(&sim, &s, "PCV");
        request(&mut sim, &s, base, "PCV_Deploy");
        let yard = unit(&sim, &s, "YACNST");
        request(&mut sim, &s, yard, "NACLON_Build");
        assert!(sim.production_queue(yard).is_empty());
        build(&mut sim, &s, yard, "YAPOWR", 15, 10);
        build(&mut sim, &s, yard, "YAREFN", 17, 13);
        let infantry = build(&mut sim, &s, yard, "YABRCK", 10, 15);
        build(&mut sim, &s, yard, "YAWEAP", 14, 6);
        build(&mut sim, &s, yard, "NAPSIS", 13, 15);
        build(&mut sim, &s, yard, "YAPOWR", 7, 11);
        build(&mut sim, &s, yard, "YATECH", 10, 6);
        let vat = order(&mut sim, &s, yard, "NACLON_Build", "NACLON");
        order(&mut sim, &s, infantry, "INIT_Train", "INIT");
        assert_eq!(find(&sim, &s, "INIT").len(), 1, "pending blueprint");
        place(&mut sim, &s, vat, 7, 6);
        request(&mut sim, &s, yard, "NACLON_Build");
        assert!(sim.production_queue(yard).is_empty());
        let before = funds(&sim, &s);
        request(&mut sim, &s, infantry, "INIT_Train");
        let mut stream = Vec::new();
        for _ in 0..300 {
            sim.step(&[]).unwrap();
            stream.push(sim.state_hash());
        }
        let units = find(&sim, &s, "INIT");
        assert_eq!(units.len(), 3, "{:?}", sim.diagnostics());
        assert_eq!(funds(&sim, &s), before - 200);
        assert_eq!(
            units
                .iter()
                .filter(|&&e| {
                    let pos = sim.position(e).unwrap().cell_floor();
                    pos.x.abs_diff(7) <= 2 && pos.y.abs_diff(6) <= 2
                })
                .count(),
            1
        );
        streams.push(stream);

        // Cover both candidate rings. The paid order must still complete at the
        // barracks, and freeing the vat later must not replay a missed copy.
        let copy = units
            .into_iter()
            .find(|&e| {
                let pos = sim.position(e).unwrap().cell_floor();
                pos.x.abs_diff(7) <= 2 && pos.y.abs_diff(6) <= 2
            })
            .unwrap();
        sim.step(&[Command::Despawn { entity: copy }]).unwrap();
        let mut block = Vec::new();
        for x in 5..=9 {
            for y in 4..=8 {
                if !(7..=8).contains(&x) || !(6..=7).contains(&y) {
                    block.push(spawn(&s, PLAYER, "MTNK", x, y));
                }
            }
        }
        sim.step(&block).unwrap();
        let tanks = find(&sim, &s, "MTNK");
        assert_eq!(tanks.len(), 21);
        let before = funds(&sim, &s);
        order(&mut sim, &s, infantry, "INIT_Train", "INIT");
        assert_eq!(funds(&sim, &s), before - 200);
        assert_eq!(find(&sim, &s, "INIT").len(), 3);
        let clear = tanks
            .into_iter()
            .map(|entity| Command::Despawn { entity })
            .collect::<Vec<_>>();
        sim.step(&clear).unwrap();
        tick(&mut sim, 60);
        assert_eq!(find(&sim, &s, "INIT").len(), 3);
        request(&mut sim, &s, vat, "Structure_Sell");
        order(&mut sim, &s, infantry, "INIT_Train", "INIT");
        assert_eq!(find(&sim, &s, "INIT").len(), 4);
    }
    assert!(streams.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn overload_samples_live_links_at_the_due_frame() {
    for (count, expected) in [
        (3, Some(500)),
        (6, Some(400 + 4)),
        (7, Some(350 + 4)),
        (10, Some(350 + 4)),
        (11, None),
    ] {
        let (mut sim, s) = economy(9, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "MIND", 12, 12)]).unwrap();
        let host = unit(&sim, &s, "MIND");
        let commands: Vec<_> = (0..count)
            .map(|i| spawn(&s, HouseId(1), "AMCV", 15 + i / 6, 9 + i % 6))
            .collect();
        sim.step(&commands).unwrap();
        tick(&mut sim, 118);
        assert_eq!(sim.owner_link_count(host), count as usize);
        let prior = if count < 4 { 500 } else { 450 + 4 };
        assert_eq!(sim.health(host), Some((prior, 500)), "{count}");
        tick(&mut sim, 1);
        assert_eq!(sim.health(host).map(|h| h.0), expected, "{count}");
        if expected.is_none() {
            assert!(find(&sim, &s, "AMCV").is_empty());
        }
    }
}

#[test]
fn dropping_links_before_the_overload_deadline_uses_the_remaining_band() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(|input| match_with(input, 9, 10000, &[]).0),
        frame: 0,
    };
    for (sim, workers) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(workers));
        sim.set_presentation_enabled(workers == 4);
    }
    m.check();
    m.step(&[spawn(&s, PLAYER, "MIND", 12, 12)]);
    let host = unit(&m.sims[0], &s, "MIND");
    let commands: Vec<_> = (0..7)
        .map(|i| spawn(&s, HouseId(1), "AMCV", 15 + i / 6, 9 + i % 6))
        .collect();
    m.step(&commands);
    m.until(119);
    let victims = find(&m.sims[0], &s, "AMCV");
    assert_eq!(victims.len(), 7);
    assert_eq!(m.sims[0].health(host), Some((450 + 4, 500)));
    m.step(&[Command::Despawn { entity: victims[0] }]);
    assert_eq!(m.sims[0].owner_link_count(host), 6);
    m.until(121);
    assert_eq!(m.sims[0].health(host), Some((400 + 4, 500)));
    m.until(179);
    let lost: Vec<_> = victims[1..4]
        .iter()
        .map(|&entity| Command::Despawn { entity })
        .collect();
    m.step(&lost);
    m.until(181);
    assert_eq!(m.sims[0].owner_link_count(host), 3);
    assert_eq!(m.sims[0].health(host), Some((400 + 8, 500)));
    m.step(&[Command::Despawn { entity: host }]);
    for &id in &victims[4..] {
        assert_eq!(m.sims[0].owner(id), Some(HouseId(1)));
        assert!(!m.sims[0].owner_bound(id));
    }
}

#[test]
fn all_yards_keep_the_lease_on_deploy_and_require_release_before_repack() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    for (mcv, deploy, yard, repack) in [
        ("AMCV", "AMCV_Deploy", "GACNST", "GACNST_Repack"),
        ("SMCV", "SMCV_Deploy", "NACNST", "NACNST_Repack"),
        ("PCV", "PCV_Deploy", "YACNST", "YACNST_Repack"),
    ] {
        let mut m = Match {
            sims: paths.clone().map(new_match),
            frame: 0,
        };
        let original = HouseId(1);
        m.step(&[
            spawn(&s, PLAYER, "YURI", 12, 12),
            spawn(&s, original, mcv, 15, 12),
            spawn(&s, original, "E2", 29, 27),
            spawn(&s, PLAYER, "E1", 2, 2),
        ]);
        let source = unit(&m.sims[0], &s, "YURI");
        m.until(12);
        let change = |house: HouseId, caster: EntityId, action: &str| Command::RequestAbility {
            caster: caster.into(),
            house,
            ability: s.ability(action).unwrap(),
        };
        let held = unit(&m.sims[0], &s, mcv);
        assert!(m.sims[0].owner_bound(held), "{mcv}");
        m.step(&[change(PLAYER, held, deploy)]);
        let building = unit(&m.sims[0], &s, yard);
        assert!(!m.sims[0].is_alive(held));
        m.step(&[change(PLAYER, building, repack)]);
        assert_eq!(m.sims[0].owner(building), Some(PLAYER));
        assert!(m.sims[0].owner_bound(building));
        assert_eq!(m.sims[0].owner_link_count(source), 1);
        m.step(&[Command::Despawn { entity: source }]);
        assert_eq!(m.sims[0].owner(building), Some(original));
        assert!(!m.sims[0].owner_bound(building));
        m.step(&[change(original, building, repack)]);
        assert!(!m.sims[0].is_alive(building), "{yard}");
        assert!(
            m.sims[0]
                .entities()
                .any(|id| m.sims[0].template(id) == s.template(mcv)
                    && m.sims[0].owner(id) == Some(original)
                    && !m.sims[0].owner_bound(id))
        );
    }
}

#[test]
fn lease_grace_is_for_former_allies_and_does_not_restart_at_deployment() {
    // The standard unarmed yard is exempt even after the grace period.
    // Isolate the lease clock for the same transformation with only neutral
    // owners exempt, without changing its weapons or its control effects.
    for (paths, exempt) in [
        (inputs(), true),
        (
            overlays::compile_scenario(IniLayer {
                name: "testing/lease-exemption.ini",
                text: "[Diplomacy]\nAutoTargetExemptTag=Economy_NeutralHouse\n",
            }),
            false,
        ),
    ] {
        let s = paths[0].symbols.clone();
        let original = HouseId(1);
        let bystander = HouseId(2);
        let access = |m: &Match, observer, id| {
            let v = m.sims[0]
                .visibility_access(observer, id, &mut 4096)
                .unwrap();
            assert!(
                v.visible && v.identified && v.manual_attack,
                "frame {} {observer:?} {v:?}",
                m.frame
            );
            v.auto_attack
        };
        let mut m = Match {
            sims: paths.map(new_match),
            frame: 0,
        };
        m.step(&[
            spawn(&s, PLAYER, "YURI", 12, 12),
            spawn(&s, original, "AMCV", 15, 12),
            spawn(&s, original, "SMCV", 18, 11),
            spawn(&s, bystander, "PCV", 14, 15),
        ]);
        while m.frame < 10 && !m.sims[0].entities().any(|id| m.sims[0].owner_bound(id)) {
            m.step(&[]);
        }
        let held = unit(&m.sims[0], &s, "AMCV");
        let since = m.frame;
        assert!(!access(&m, original, held));
        assert!(access(&m, bystander, held));
        m.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: held.into(),
            ability: s.ability("AMCV_Deploy").unwrap(),
        }]);
        let yard = unit(&m.sims[0], &s, "GACNST");
        assert!(!access(&m, original, yard));
        assert_eq!(access(&m, bystander, yard), !exempt);
        m.step(&[Command::SetAlliance {
            house: bystander,
            alliance: 5,
        }]);
        assert!(!access(&m, bystander, yard));
        m.until(since + 14);
        assert!(!access(&m, original, yard));
        m.step(&[]);
        assert_eq!(access(&m, original, yard), !exempt);
        assert_eq!(access(&m, bystander, yard), !exempt);
    }
}
