// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn cases() -> &'static [Compilation; 3] {
    static PATHS: OnceLock<[Compilation; 3]> = OnceLock::new();
    PATHS.get_or_init(|| {
        overlays::compile_scenario(IniLayer {
            name: "testing/boarding-contact.ini",
            text: include_str!("../../../scenarios/skirmish-pack/testing/boarding-contact.ini"),
        })
    })
}

fn boarded(input: &Compilation, sea: bool) -> (Sim, Symbols, EntityId, EntityId) {
    let (mut sim, s) = coast_input(0, input.clone());
    let (weapon, hull, x) = if sea {
        ("SQD", "LCRF", 28)
    } else {
        ("DRON", "CMIN", 8)
    };
    sim.step(&[spawn(&s, HouseId(1), weapon, x + 1, 12)])
        .unwrap();
    let enemy = sim
        .entities()
        .find(|&e| sim.template(e) == s.template(weapon))
        .unwrap();
    sim.step(&[spawn(&s, PLAYER, hull, x, 12)]).unwrap();
    let host = unit(&sim, &s, hull);
    for _ in 0..5 {
        if sim.spatial_pose(enemy) == sim.spatial_pose(host) {
            break;
        }
        tick(&mut sim, 1);
    }
    assert!(sim.is_alive(host) && sim.is_alive(enemy));
    assert_eq!(sim.spatial_pose(enemy), sim.spatial_pose(host));
    (sim, s, host, enemy)
}

fn apply(sim: &mut Sim, s: &Symbols, host: EntityId, counter: &str, delta: i64) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(host),
        counter: s.counter(counter).unwrap(),
        delta,
    }])
    .unwrap();
}

#[test]
fn only_external_above_threshold_impacts_prevent_escape_from_a_dying_host() {
    let suppression = cases()[0].symbols.counter("Weapon_Suppression").unwrap();
    for input in cases() {
        for (sea, threshold) in [(false, 5), (true, 250)] {
            for extra in [0, 1] {
                let (mut sim, s, host, enemy) = boarded(input, sea);
                let target = ScopeTarget::Entity(host);
                assert_eq!(sim.counter(target, suppression), Some(0));
                let hp = sim.health(host).unwrap().0;
                assert_eq!(hp, if sea { 300 } else { 950 });
                let amount = threshold + extra;
                apply(&mut sim, &s, host, "Test_ContactRound", amount);
                assert_eq!(sim.health(host).unwrap().0, hp - amount);
                assert_eq!(sim.spatial_pose(enemy), sim.spatial_pose(host));
                let left = sim.counter(target, suppression).unwrap();
                if extra > 0 {
                    assert_eq!(left, 2 * amount - threshold);
                } else {
                    assert_eq!(left, 0);
                }
                if sea {
                    // First crush at frame 70 finishes off a damaged transport.
                    tick(&mut sim, 70);
                    assert!(!sim.is_alive(host));
                    assert_eq!(sim.is_alive(enemy), extra == 0);
                } else {
                    tick(&mut sim, 12);
                    assert_eq!(sim.counter(target, suppression), Some(0));
                    tick(&mut sim, 46);
                    // The miner itself regenerates one hit point every 14 frames.
                    let before = sim.health(host).unwrap().0;
                    assert_eq!(before, hp - amount + 4);
                    tick(&mut sim, 1);
                    assert_eq!(sim.health(host).unwrap().0, before - 50);
                    assert_eq!(sim.counter(target, suppression), Some(0));
                    apply(&mut sim, &s, host, "Test_ContactRound", 1000);
                    assert!(!sim.is_alive(host) && !sim.is_alive(enemy));
                }
            }
        }
    }
}

#[test]
fn iron_kills_the_biter_but_returns_the_grappler_only_if_a_sea_exit_exists() {
    for input in cases() {
        for (sea, blocked) in [(false, false), (true, false), (true, true)] {
            let (mut sim, s, host, enemy) = boarded(input, sea);
            if blocked {
                let mut walls = Vec::new();
                for x in 27..=29 {
                    for y in 11..=13 {
                        if (x, y) != (28, 12) {
                            walls.push(spawn(&s, PLAYER, "LCRF", x, y));
                        }
                    }
                }
                sim.step(&walls).unwrap();
            }
            let hp = sim.health(host).unwrap().0;
            apply(&mut sim, &s, host, "Test_Coat", 1);
            tick(&mut sim, 3);
            assert_eq!(
                sim.is_alive(enemy),
                sea && !blocked,
                "sea={sea} blocked={blocked} {:?}",
                sim.diagnostics()
            );
            assert_ne!(sim.spatial_pose(host), sim.spatial_pose(enemy));
            tick(&mut sim, 120);
            assert_eq!(sim.health(host).unwrap().0, hp + if sea { 0 } else { 8 });
            assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
        }
    }
}

#[test]
fn real_paid_pad_removes_a_drone_only_after_the_first_paid_increment() {
    for input in inputs() {
        let (mut sim, s, host, enemy) = boarded(&input, false);
        sim.step(&[spawn(&s, PLAYER, "CAOUTP", 4, 11)]).unwrap();
        let port = unit(&sim, &s, "CAOUTP");
        let cash = funds(&sim, &s);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: -cash,
        }])
        .unwrap();
        request(&mut sim, &s, host, "Ability_SeekService");
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: host.into(),
            cast: sim.cast_sessions(host)[0].id,
            target: AbilityTarget::Entity(port),
        }])
        .unwrap();
        for _ in 0..180 {
            if sim.cast_sessions(host).is_empty() {
                break;
            }
            tick(&mut sim, 1);
        }
        assert_eq!(
            sim.position(host).unwrap().cell_floor(),
            CellCoord { x: 7, y: 12 }
        );
        tick(&mut sim, 5);
        assert_eq!(funds(&sim, &s), 0);
        assert!(
            sim.is_alive(enemy),
            "unpaid, hp {:?}, funds {} {:?}",
            sim.health(host),
            funds(&sim, &s),
            sim.diagnostics()
        );
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 100,
        }])
        .unwrap();
        // The unpaid pulse was at arrival + 4. Restoring credit on + 6
        // cannot heal or evict the attached drone before the pulse on + 19.
        tick(&mut sim, 12);
        assert_eq!(funds(&sim, &s), 100);
        assert!(sim.is_alive(enemy));
        assert_eq!(sim.spatial_pose(enemy), sim.spatial_pose(host));
        let hp = sim.health(host).unwrap().0;
        tick(&mut sim, 1);
        assert!(
            !sim.is_alive(enemy),
            "{:?} {:?} {:?}",
            sim.diagnostics(),
            sim.spatial_pose(host),
            sim.health(host)
        );
        assert_eq!(funds(&sim, &s), 99);
        assert_eq!(sim.health(host).unwrap().0, hp + 8);
    }
}
