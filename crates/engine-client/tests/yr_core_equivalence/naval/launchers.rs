// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn launcher_slots_recycle_independently_in_all_rule_inputs() {
    for (name, shot, x, hold, reload, count) in [
        ("V3", "V3Launcher_Projectile", 3, 60, 400, 1),
        ("DRED", "DredLauncher_Projectile", 22, 80, 80, 2),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|pack| coast_input(5, pack).0),
            frame: 0,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, name, x, 12)]);
        let host = unit(&m.sims[0], &s, name);
        let order = Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 12, y: 12 }),
        };
        m.step(&[order]);
        let mut seen = Vec::new();
        let mut fired = Vec::new();
        let mut peak = 0;
        for _ in 0..(hold + reload) * 3 {
            for id in m.sims[0]
                .entities()
                .filter(|&id| m.sims[0].template(id) == s.template(shot))
            {
                let pose = m.sims[0].spatial_pose(id).unwrap();
                if !seen.contains(&id) {
                    seen.push(id);
                    fired.push((m.frame, pose.position.y.to_bits()));
                }
                peak = peak.max(pose.z.to_bits());
            }
            if fired.len() == count * 3 {
                break;
            }
            m.step(&[]);
        }
        eprintln!("{name}: {fired:?}, peak {peak}");
        assert_eq!(fired.len(), count * 3, "{name} {fired:?}");
        assert!(peak >= 3 << 32);
        for cycle in fired.chunks_exact(count) {
            if count == 2 {
                assert_eq!(cycle[1].0 - cycle[0].0, 9);
                assert_eq!(cycle[1].1 - cycle[0].1, 86_i64 << 24);
                assert_eq!(cycle[0].1 + cycle[1].1, 25_i64 << 32);
            }
        }
        for i in count..fired.len() {
            assert_eq!(
                fired[i].0 - fired[i - count].0,
                hold + reload,
                "{name} {fired:?}"
            );
        }
    }
}

#[test]
fn real_air_defenses_intercept_only_released_rounds() {
    for (launcher, round, defense, x, hold, delay) in [
        ("DRED", "DredLauncher_Projectile", "AEGIS", 22, 80, 9),
        ("V3", "V3Launcher_Projectile", "HTK", 3, 60, 0),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|pack| coast_input(5, pack).0),
            frame: 0,
        };
        m.sims[2].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, launcher, x, 12)]);
        let host = unit(&m.sims[0], &s, launcher);
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 13, y: 12 }),
        }]);
        let projectile = unit(&m.sims[0], &s, round);
        let victim = if x == 22 { "SAPC" } else { "AMCV" };
        let enemy = HouseId(1);
        m.step(&[
            spawn(&s, enemy, defense, x + 7, 10),
            spawn(&s, enemy, defense, x + 7, 14),
            spawn(&s, enemy, victim, x + 13, 12),
        ]);
        let target = m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == s.template(victim))
            .unwrap();
        let hp = m.sims[0].health(target);
        m.until(hold);
        assert_eq!(m.sims[0].health(projectile), Some((50, 50)));
        let ids = m.sims[0]
            .entities()
            .filter(|&id| m.sims[0].template(id) == s.template(round))
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), if delay == 0 { 1 } else { 2 });
        let mut destroyed = Vec::new();
        while m.frame < 300 {
            if m.frame == hold + delay + 3 {
                m.step(&[Command::Despawn { entity: host }]);
            } else {
                m.step(&[]);
            }
            for event in m.sims[2].presentation_events() {
                match event {
                    engine_sim::PresentationEvent::EntityDestroyed {
                        entity,
                        warhead: Some(_),
                        ..
                    } if ids.contains(entity) => destroyed.push(*entity),
                    engine_sim::PresentationEvent::ProjectileArrived { projectile, .. }
                        if ids.contains(projectile) =>
                    {
                        panic!("intercepted round also arrived")
                    }
                    _ => {}
                }
            }
            if m.frame == hold + delay + 70 {
                assert!(ids.iter().all(|id| m.sims[0].health(*id).is_none()));
            }
        }
        assert_eq!(destroyed.len(), ids.len(), "{defense}");
        for id in ids {
            assert!(
                destroyed.contains(&id),
                "{defense} {:?} {:?}",
                m.sims[0].health(id),
                m.sims[0].spatial_pose(id)
            );
        }
        assert_eq!(m.sims[0].health(target), hp, "{defense}");
    }
}

#[test]
fn ground_only_weapons_cannot_force_an_airborne_round() {
    let (mut sim, s) = coast(5);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&s, PLAYER, "V3", 3, 12)]).unwrap();
    let host = unit(&sim, &s, "V3");
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![host],
        target: AbilityTarget::Cell(CellCoord { x: 16, y: 12 }),
    }])
    .unwrap();
    let round = unit(&sim, &s, "V3Launcher_Projectile");
    for _ in 0..61 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[
        Command::Despawn { entity: host },
        spawn(&s, HouseId(1), "HTNK", 5, 11),
    ])
    .unwrap();
    let tank = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    sim.step(&[Command::ForceAttack {
        house: HouseId(1),
        entities: vec![tank],
        target: AbilityTarget::Entity(round),
    }])
    .unwrap();
    for _ in 0..16 {
        assert!(!sim.presentation_events().iter().any(
            |ev| matches!(ev,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==tank)
        ));
        assert_eq!(sim.health(round), Some((50, 50)));
        sim.step(&[]).unwrap();
    }
}

#[test]
fn elite_launch_holds_visible_pitch_then_releases_exactly_once_per_slot() {
    for (name, shot, x, delay, pause, slots) in [
        ("V3", "V3_PrimaryElite_Projectile", 3, 60, 0, 1),
        ("DRED", "DRED_PrimaryElite_Projectile", 22, 80, 20, 2),
    ] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let mut m = Match {
            sims: packs.map(|p| coast_input(5, p).0),
            frame: 0,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, name, x, 12)]);
        let host = unit(&m.sims[0], &s, name);
        m.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(host),
            counter: s.counter("Rank_Experience").unwrap(),
            delta: 20000,
        }]);
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(host), s.tag("Rank_Elite").unwrap()));
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: x + 12, y: 12 }),
        }]);
        let first = unit(&m.sims[0], &s, shot);
        let mut launched = Vec::new();
        let mut pitch = 0;
        for tick in 0..delay + 12 {
            if let Some([_, _, z]) = m.sims[0].held_direction(first) {
                assert!(z >= pitch);
                if tick < pause {
                    assert_eq!(z, 0);
                }
                pitch = z;
            }
            for ev in m.sims[1].presentation_events() {
                if let engine_sim::PresentationEvent::ProjectileLaunched {
                    projectile,
                    template,
                    ..
                } = ev
                {
                    assert_eq!(Some(*template), s.template(shot));
                    assert!(!launched.contains(projectile));
                    assert_eq!(tick, delay + 9 * launched.len());
                    launched.push(*projectile);
                }
            }
            m.step(&[]);
        }
        assert!(pitch > 3_000_000_000);
        assert!(m.sims[0].held_direction(first).is_none());
        assert_eq!(launched.len(), slots);
    }
}
