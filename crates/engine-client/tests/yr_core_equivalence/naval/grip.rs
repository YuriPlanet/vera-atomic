// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn attachment_weapons_follow_only_the_bound_hull_and_sonar_releases_it() {
    for input in inputs() {
        for (attacker, host, x, interval) in [
            ("DRON", "CMIN", 8, 60),
            ("SQD", "LCRF", 28, 0),
            ("SQD", "LCRF", 28, 70),
        ] {
            let (mut sim, s) = coast_input(0, input.clone());
            sim.step(&[spawn(&s, HouseId(1), attacker, x + 1, 12)])
                .unwrap();
            let member = sim
                .entities()
                .find(|&e| sim.template(e) == s.template(attacker))
                .unwrap_or_else(|| panic!("spawn {attacker} {:?}", sim.diagnostics()));
            sim.step(&[spawn(&s, PLAYER, host, x, 12)]).unwrap();
            let hull = unit(&sim, &s, host);
            let hp = sim.health(hull).unwrap().0;

            assert!(
                sim.is_alive(member),
                "lost {attacker} {:?}",
                sim.diagnostics()
            );
            tick(&mut sim, 5);
            assert_eq!(
                sim.spatial_pose(member),
                sim.spatial_pose(hull),
                "{attacker} {:?}",
                sim.diagnostics()
            );
            tick(&mut sim, interval);
            assert_eq!(
                sim.health(hull).unwrap().0 < hp,
                interval > 0,
                "{attacker} {:?}",
                sim.diagnostics()
            );
            if attacker == "SQD" {
                sim.step(&[spawn(&s, PLAYER, "DLPH", x - 2, 12)]).unwrap();
                let rescuer = unit(&sim, &s, "DLPH");
                request(&mut sim, &s, rescuer, "Ability_FreeShip");
                sim.step(&[Command::SelectAbilityTarget {
                    house: PLAYER,
                    caster: rescuer.into(),
                    cast: sim.cast_sessions(rescuer)[0].id,
                    stage: 0,
                    attempt: 0,
                    target: AbilityTarget::Entity(hull),
                }])
                .unwrap();
                let saved = sim.health(hull).unwrap().0;
                tick(&mut sim, 120);
                assert_eq!(sim.health(hull).unwrap().0, saved);
                assert_ne!(
                    sim.spatial_pose(member),
                    sim.spatial_pose(hull),
                    "{:?}",
                    sim.diagnostics()
                );
            }
        }
    }
}

#[test]
fn grip_has_a_catch_phase_then_crushes_and_culls_at_the_rank_threshold() {
    let paths = inputs();
    let xp = paths[0].symbols.counter("Rank_Experience").unwrap();
    for input in paths {
        // The elite weapon starts at 40 and keeps a single 1.1 firepower bonus.
        for (elite, damage, threshold) in [(false, 15, 75), (true, 44, 150)] {
            let (mut sim, s) = coast_input(0, input.clone());
            sim.step(&[spawn(&s, HouseId(1), "SQD", 29, 12)]).unwrap();
            let member = sim
                .entities()
                .find(|&e| sim.template(e) == s.template("SQD"))
                .unwrap();
            if elite {
                sim.step(&[Command::AddCounter {
                    target: ScopeTarget::Entity(member),
                    counter: xp,
                    delta: 6000,
                }])
                .unwrap();
                assert!(sim.has_tag(ScopeTarget::Entity(member), s.tag("Rank_Elite").unwrap()));
            }
            sim.step(&[spawn(&s, PLAYER, "LCRF", 28, 12)]).unwrap();
            let hull = unit(&sim, &s, "LCRF");
            for _ in 0..5 {
                if sim.spatial_pose(member) == sim.spatial_pose(hull) {
                    break;
                }
                tick(&mut sim, 1);
            }
            assert_eq!(sim.spatial_pose(member), sim.spatial_pose(hull));
            let mut hp = 300;
            let mut wait = 70;
            while hp > threshold {
                tick(&mut sim, wait - 1);
                assert_eq!(sim.health(hull).unwrap().0, hp, "early hit elite={elite}");
                tick(&mut sim, 1);
                hp -= damage;
                assert_eq!(sim.health(hull).unwrap().0, hp, "missed hit elite={elite}");
                wait = 40;
            }
            tick(&mut sim, 39);
            assert!(sim.is_alive(hull));
            tick(&mut sim, 1);
            assert!(!sim.is_alive(hull));
            assert!(sim.is_alive(member));
            let pose = sim.spatial_pose(member).unwrap();
            sim.step(&[spawn(&s, PLAYER, "LCRF", 37, 18)]).unwrap();
            let replacement = unit(&sim, &s, "LCRF");
            assert_ne!(replacement, hull);
            tick(&mut sim, 120);
            assert_eq!(sim.health(replacement).unwrap().0, 300);
            assert_eq!(sim.spatial_pose(member), Some(pose));
        }
    }
}

#[test]
fn newly_opened_boarders_and_rescuer_use_their_own_factory_and_charge_once() {
    for input in inputs() {
        for (side, product, factory, lab, cost) in [
            (0, "DLPH", "GAYARD", Some("GATECH"), 500),
            (5, "SQD", "NAYARD", Some("NATECH"), 1000),
            (5, "DRON", "NAWEAP", None, 500),
        ] {
            let (mut sim, s) = coast_input(side, input.clone());
            let (mcv, deploy, base, power) = if side == 0 {
                ("AMCV", "AMCV_Deploy", "GACNST", "GAPOWR")
            } else {
                ("SMCV", "SMCV_Deploy", "NACNST", "NAPOWR")
            };
            sim.step(&[spawn(&s, PLAYER, mcv, 11, 11)]).unwrap();
            let mobile = unit(&sim, &s, mcv);
            request(&mut sim, &s, mobile, deploy);
            let yard = unit(&sim, &s, base);
            build(&mut sim, &s, yard, power, 15, 10);
            let action = format!("{product}_Train");
            let host = if let Some(tech) = lab {
                sim.step(&[spawn(&s, PLAYER, "SMIN", 4, 6)]).unwrap();
                let dock = build(&mut sim, &s, yard, factory, 20, 10);
                let cash = funds(&sim, &s);
                request(&mut sim, &s, dock, &action);
                assert!(sim.production_queue(dock).is_empty());
                assert_eq!(funds(&sim, &s), cash);
                sim.step(&[spawn(&s, PLAYER, tech, 6, 10)]).unwrap();
                let plan = unit(&sim, &s, tech);
                place(&mut sim, &s, plan, 6, 10);
                dock
            } else {
                sim.step(&[spawn(&s, PLAYER, factory, 11, 15)]).unwrap();
                let bay = unit(&sim, &s, factory);
                place(&mut sim, &s, bay, 11, 15);
                bay
            };
            let cash = funds(&sim, &s);
            let unit = order(&mut sim, &s, host, &action, product);
            assert_eq!(funds(&sim, &s), cash - cost, "{product}");
            assert_eq!(find(&sim, &s, product), [unit]);
            assert_eq!(
                sim.position(unit).unwrap().cell_floor().x >= 20,
                lab.is_some()
            );
        }
    }
}
