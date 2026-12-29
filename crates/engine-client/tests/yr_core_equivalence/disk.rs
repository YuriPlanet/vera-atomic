// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::ModifierKind::BuildSpeed;

const RIVAL: HouseId = HouseId(1);

fn attackers(sim: &Sim, s: &Symbols) -> Vec<EntityId> {
    sim.entities()
        .filter(|&e| sim.template(e) == s.template("DISK") && sim.owner(e) == Some(RIVAL))
        .collect()
}

fn site(input: Compilation, name: &str) -> (Sim, Symbols, EntityId) {
    let (mut sim, s) = match_roster(input, 5, 20000, &[], 3);
    sim.step(&[
        spawn(&s, HouseId(2), "AMCV", 45, 35),
        spawn(&s, PLAYER, "SMCV", 26, 26),
    ])
    .unwrap();
    let yard = unit(&sim, &s, "SMCV");
    request(&mut sim, &s, yard, "SMCV_Deploy");
    sim.step(&[spawn(&s, PLAYER, name, 2, 2)]).unwrap();
    let host = unit(&sim, &s, name);
    place(&mut sim, &s, host, 30, 30);
    (sim, s, host)
}

fn contact(sim: &Sim, s: &Symbols, host: EntityId) -> i64 {
    sim.counter(
        ScopeTarget::Entity(host),
        s.counter("Weapon_DrainContact").unwrap(),
    )
    .unwrap()
}

fn attack(disk: EntityId, host: EntityId) -> Command {
    Command::Attack {
        house: RIVAL,
        entities: vec![disk],
        target: host,
    }
}

#[test]
fn far_and_near_orders_approach_the_footprint_without_laser_damage() {
    for input in inputs() {
        let (mut sim, s, host) = site(input, "NAPOWR");
        let hp = sim.health(host);
        sim.step(&[spawn(&s, RIVAL, "SMCV", 29, 29)]).unwrap();
        for x in [20, 28, 34, 40] {
            sim.step(&[spawn(&s, RIVAL, "DISK", x, 30)]).unwrap();
            let disk = attackers(&sim, &s)[0];
            let before = sim.position(disk);
            let count = contact(&sim, &s, host);
            let order = if x < 30 {
                attack(disk, host)
            } else {
                Command::ForceAttack {
                    house: RIVAL,
                    entities: vec![disk],
                    target: AbilityTarget::Entity(host),
                }
            };
            sim.step(&[order]).unwrap();
            tick(&mut sim, 220);
            assert_ne!(sim.position(disk), before, "{x}");
            assert_eq!(sim.health(host), hp, "{x}");
            assert!(
                contact(&sim, &s, host) > count,
                "{x} {:?} {:?}",
                sim.position(disk),
                sim.diagnostics()
            );
            assert_eq!(
                sim.sustained_target(Some(RIVAL), disk),
                Some((s.ability("Ability_LeechSite").unwrap(), host))
            );
            sim.step(&[Command::Despawn { entity: disk }]).unwrap();
            tick(&mut sim, 3);
        }
    }
}

#[test]
fn competing_disks_share_one_port_and_release_it_on_stop_or_alliance() {
    for input in inputs() {
        let (mut sim, s, host) = site(input, "NAREFN");
        sim.step(&[
            spawn(&s, RIVAL, "DISK", 30, 30),
            spawn(&s, RIVAL, "DISK", 31, 30),
        ])
        .unwrap();
        let disks = attackers(&sim, &s);
        sim.step(&[Command::Attack {
            house: RIVAL,
            entities: disks.clone(),
            target: host,
        }])
        .unwrap();
        tick(&mut sim, 9);
        let active = |sim: &Sim| {
            disks
                .iter()
                .copied()
                .filter(|id| sim.sustained_target(None, *id).is_some())
                .collect::<Vec<_>>()
        };
        let first = active(&sim);
        assert_eq!(first.len(), 1);
        assert_eq!(contact(&sim, &s, host), 10);
        let start = contact(&sim, &s, host);
        let money = |sim: &Sim| {
            sim.counter(
                ScopeTarget::House(RIVAL),
                s.counter("Economy_Credits").unwrap(),
            )
            .unwrap()
        };
        let wallet = funds(&sim, &s);
        let gained = money(&sim);
        tick(&mut sim, 60);
        assert_eq!(contact(&sim, &s, host) - start, 60);
        assert_eq!((wallet - funds(&sim, &s), money(&sim) - gained), (60, 60));
        sim.step(&[Command::Stop {
            house: RIVAL,
            entities: first.clone(),
        }])
        .unwrap();
        tick(&mut sim, 4);
        assert_eq!(active(&sim).len(), 1);
        assert_ne!(active(&sim), first);
        let start = contact(&sim, &s, host);
        sim.step(&[Command::SetAlliance {
            house: RIVAL,
            alliance: 0,
        }])
        .unwrap();
        assert_eq!(sim.houses_are_allied(RIVAL, PLAYER), Some(true));
        tick(&mut sim, 60);
        assert!(active(&sim).is_empty());
        assert_eq!(contact(&sim, &s, host), start);
    }
}

#[test]
fn tapping_power_halves_training_and_releasing_restores_the_grid() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 20000, &[], 3);
        let yard = field::test_yard(&mut sim, &s);
        sim.step(&[spawn(&s, HouseId(2), "AMCV", 45, 35)]).unwrap();
        let plant = build(&mut sim, &s, yard, "GAPOWR", 15, 10);
        let camp = build(&mut sim, &s, yard, "GAPILE", 11, 15);
        let sum = |sim: &Sim, key: &str| {
            sim.counter(ScopeTarget::House(PLAYER), s.counter(key).unwrap())
                .unwrap()
        };
        let initial = sum(&sim, "Power_Supply");
        let train = |sim: &mut Sim| {
            let start = sim.frame();
            order(sim, &s, camp, "E1_Train", "E1");
            sim.frame() - start
        };
        let normal = train(&mut sim);
        sim.step(&[spawn(&s, RIVAL, "DISK", 15, 10)]).unwrap();
        let disk = attackers(&sim, &s)[0];
        sim.step(&[attack(disk, plant)]).unwrap();
        tick(&mut sim, 10);
        assert_eq!(sum(&sim, "Match_GridOutage"), 1);
        assert_eq!(sum(&sim, "Power_Supply"), initial);
        assert_eq!(sim.modifier_factor(camp, BuildSpeed), Some(1 << 31));
        assert_eq!(train(&mut sim), normal * 2 - 1);
        sim.step(&[Command::Move {
            house: RIVAL,
            entities: vec![disk],
            target: CellCoord { x: 4, y: 4 },
            append: false,
        }])
        .unwrap();
        tick(&mut sim, 3);
        assert_eq!(sum(&sim, "Match_GridOutage"), 0);
        tick(&mut sim, 15);
        assert_eq!(sim.modifier_factor(camp, BuildSpeed), Some(1 << 32));
    }
}

#[test]
fn laser_hits_the_occupied_seat_but_damages_an_empty_shell() {
    for input in inputs() {
        for (occupied, ground) in [(true, false), (false, false), (true, true)] {
            let (mut sim, s) = match_with(input.clone(), 9, 5000, &[]);
            sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
            let pcv = unit(&sim, &s, "PCV");
            request(&mut sim, &s, pcv, "PCV_Deploy");
            let yard = unit(&sim, &s, "YACNST");
            let host = build(&mut sim, &s, yard, "NATBNK", 15, 11);
            sim.step(&[spawn(&s, PLAYER, "FV", 16, 13)]).unwrap();
            let car = unit(&sim, &s, "FV");
            if occupied {
                naval::embark(&mut sim, &s, car, host);
                assert_eq!(sim.seat_handle(host, 0), Some(car));
            }
            sim.step(&[spawn(&s, RIVAL, "DISK", 20, 11)]).unwrap();
            let disk = attackers(&sim, &s)[0];

            let before = sim.health(host);
            let hp = sim.health(car).unwrap().0;
            let target = if ground {
                AbilityTarget::Cell(CellCoord { x: 15, y: 11 })
            } else {
                AbilityTarget::Entity(host)
            };
            sim.step(&[Command::ForceAttack {
                house: RIVAL,
                entities: vec![disk],
                target,
            }])
            .unwrap();
            tick(&mut sim, 32);
            if occupied {
                assert_eq!(sim.health(host), before);
                assert_eq!(hp - sim.health(car).unwrap().0, 45);
            } else {
                assert_eq!(before.unwrap().0 - sim.health(host).unwrap().0, 90);
                assert_eq!(hp, sim.health(car).unwrap().0);
            }
        }
    }
}

#[test]
fn distant_laser_keeps_infantry_behind_their_bunker() {
    for input in inputs() {
        let (mut sim, s, host) = site(input, "NABNKR");
        sim.step(&[spawn(&s, PLAYER, "E2", 31, 32)]).unwrap();
        let guard = unit(&sim, &s, "E2");
        naval::embark(&mut sim, &s, guard, host);
        assert_eq!(sim.seat_handle(host, 0), Some(guard));
        let guard_hp = sim.health(guard);
        let host_hp = sim.health(host).unwrap().0;
        sim.step(&[
            spawn(&s, RIVAL, "SMCV", 29, 29),
            spawn(&s, RIVAL, "DISK", 40, 30),
        ])
        .unwrap();
        let disk = attackers(&sim, &s)[0];
        let before = sim.position(disk);
        sim.step(&[attack(disk, host)]).unwrap();
        tick(&mut sim, 80);
        assert_ne!(sim.position(disk), before);
        assert_eq!(host_hp - sim.health(host).unwrap().0, 90);
        assert_eq!(sim.health(guard), guard_hp);
    }
}

#[test]
fn invulnerability_preserves_drain_access_and_timed_outages_expire_independently() {
    for input in inputs() {
        for (name, ability, status) in [
            ("NAIRON", "IronCurtainSpecial", "State_IronCurtain"),
            ("NATECH", "ForceShieldSpecial", "State_ForceShield"),
        ] {
            let (mut sim, s, plant) = site(input.clone(), "NAPOWR");
            sim.step(&[
                spawn(&s, PLAYER, name, 2, 2),
                Command::AddCounter {
                    target: ScopeTarget::House(PLAYER),
                    counter: s.counter("Power_Supply").unwrap(),
                    delta: 500,
                },
            ])
            .unwrap();
            let source = unit(&sim, &s, name);
            place(&mut sim, &s, source, 22, 26);
            tick(&mut sim, 4501);
            support::dispatch_at(&mut sim, &s, source, ability, CellCoord { x: 30, y: 30 });
            let shield = s
                .iter()
                .find(|x| x.kind == RuleKind::Status && x.name == status)
                .unwrap()
                .id;
            assert!(sim.active_statuses(plant).any(|id| id.0 == shield));
            let hp = sim.health(plant);
            sim.step(&[spawn(&s, RIVAL, "DISK", 30, 30)]).unwrap();
            let disk = attackers(&sim, &s)[0];
            sim.step(&[attack(disk, plant)]).unwrap();
            tick(&mut sim, 20);
            let outage = |sim: &Sim| {
                sim.counter(
                    ScopeTarget::House(PLAYER),
                    s.counter("Match_GridOutage").unwrap(),
                )
                .unwrap()
            };
            assert_eq!(sim.health(plant), hp);
            assert!(contact(&sim, &s, plant) > 0);
            assert_eq!(outage(&sim), if name == "NAIRON" { 1 } else { 2 });
            tick(&mut sim, 1000);
            assert_eq!(outage(&sim), 1);
            sim.step(&[Command::Stop {
                house: RIVAL,
                entities: vec![disk],
            }])
            .unwrap();
            tick(&mut sim, 3);
            assert_eq!(outage(&sim), 0);
        }
    }
}

#[test]
fn unseen_targets_are_rejected_and_forced_ground_fire_stays_on_the_cell() {
    for input in inputs() {
        let (mut sim, s, plant) = site(input, "NAPOWR");
        sim.step(&[spawn(&s, RIVAL, "DISK", 20, 30)]).unwrap();
        let disk = attackers(&sim, &s)[0];
        let start = sim.position(disk);
        sim.step(&[attack(disk, plant)]).unwrap();
        assert!(!sim.weapon_diagnostics().is_empty());
        tick(&mut sim, 10);
        assert_eq!(start, sim.position(disk));
        let hp = sim.health(plant).unwrap().0;
        sim.step(&[Command::ForceAttack {
            house: RIVAL,
            entities: vec![disk],
            target: AbilityTarget::Cell(CellCoord { x: 30, y: 30 }),
        }])
        .unwrap();
        tick(&mut sim, 120);
        assert_ne!(start, sim.position(disk));
        assert!(sim.health(plant).unwrap().0 < hp);
        assert_eq!(contact(&sim, &s, plant), 0);
    }
}

#[test]
fn each_plant_owns_its_outage_until_the_last_disconnect() {
    for input in inputs() {
        let (mut sim, s, first) = site(input, "NAPOWR");
        sim.step(&[spawn(&s, PLAYER, "GAPOWR", 2, 2)]).unwrap();
        let second = unit(&sim, &s, "GAPOWR");
        place(&mut sim, &s, second, 22, 26);
        sim.step(&[
            spawn(&s, RIVAL, "DISK", 30, 30),
            spawn(&s, RIVAL, "DISK", 22, 26),
        ])
        .unwrap();
        let disks = attackers(&sim, &s);
        let first_disk = *disks
            .iter()
            .find(|&&id| sim.position(id).unwrap().cell_floor().x == 30)
            .unwrap();
        let second_disk = *disks.iter().find(|&&id| id != first_disk).unwrap();
        let outage = |sim: &Sim| {
            sim.counter(
                ScopeTarget::House(PLAYER),
                s.counter("Match_GridOutage").unwrap(),
            )
            .unwrap()
        };
        sim.step(&[attack(first_disk, first), attack(second_disk, second)])
            .unwrap();
        tick(&mut sim, 6);
        assert_eq!(outage(&sim), 2);
        sim.step(&[Command::Despawn { entity: first }]).unwrap();
        tick(&mut sim, 3);
        assert_eq!(outage(&sim), 1);
        sim.step(&[Command::Despawn {
            entity: second_disk,
        }])
        .unwrap();
        tick(&mut sim, 3);
        assert_eq!(outage(&sim), 0);
    }
}
