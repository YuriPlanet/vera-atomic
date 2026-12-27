// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn damage_once(sim: &mut Sim, s: &Symbols, target: EntityId) {
    sim.step(&[spawn(s, PLAYER, "HTNK", 7, 10)]).unwrap();
    let gun = unit(sim, s, "HTNK");
    sim.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![gun],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    for _ in 0..90 {
        let (hp, max) = sim.health(target).unwrap();
        if hp < max {
            sim.step(&[Command::Despawn { entity: gun }]).unwrap();
            return;
        }
        tick(sim, 1);
    }
    panic!("target did not take damage: {:?}", sim.weapon_diagnostics());
}

#[test]
fn engineers_recheck_the_alliance_and_repair_vacant_civilian_buildings() {
    for (civilian, allied, split) in [
        (false, false, false),
        (false, true, false),
        (false, true, true),
        (true, false, false),
    ] {
        let (mut sim, s) = match_roster(PLAIN.clone(), 0, 10000, &[], 3);
        let other = HouseId(1);
        let site = if civilian { "CAARMY01" } else { "GACNST" };
        if civilian {
            sim.step(&[spawn(&s, other, "Terrain_NeutralMarker", 2, 2)])
                .unwrap();
        }
        sim.step(&[
            spawn(&s, other, site, 11, 10),
            spawn(&s, PLAYER, "ENGINEER", 15, 11),
            spawn(&s, PLAYER, "AMCV", 32, 23),
        ])
        .unwrap();
        if allied {
            sim.step(&[Command::SetAlliance {
                house: other,
                alliance: 0,
            }])
            .unwrap();
        }
        tick(&mut sim, 4);
        let building = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(site))
            .unwrap();
        let tech = unit(&sim, &s, "ENGINEER");
        let repair = s.ability("Engineer_Repair");
        assert_ne!(sim.context_cast(PLAYER, tech, building), repair);
        damage_once(&mut sim, &s, building);
        if !civilian && !allied {
            assert_eq!(
                sim.context_cast(PLAYER, tech, building),
                s.ability("Engineer_Capture")
            );
            continue;
        }
        assert_eq!(
            sim.context_cast(PLAYER, tech, building),
            repair,
            "{site} allied={allied}"
        );
        sim.set_presentation_enabled(true);
        request(&mut sim, &s, tech, "Engineer_Repair");
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: tech.into(),
            cast: sim.cast_sessions(tech)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(building),
        }])
        .unwrap();
        if split {
            sim.step(&[Command::SetAlliance {
                house: other,
                alliance: 1,
            }])
            .unwrap();
        }
        let mut heard = 0;
        for _ in 0..180 {
            tick(&mut sim, 1);
            heard += sim
                .notices(PLAYER)
                .filter(|n| {
                    n.anchor == building && Some(n.tag) == s.tag("Economy_BuildingRenovated")
                })
                .count();
        }
        let (hp, max) = sim.health(building).unwrap();
        assert_eq!(
            hp == max,
            !split,
            "{site}: {hp}/{max} {:?}",
            sim.diagnostics()
        );
        assert_eq!(sim.is_alive(tech), split);
        assert_eq!(sim.owner(building), Some(other));
        assert_eq!(heard, usize::from(!split));
    }
}

fn facility(input: Compilation, name: &str) -> (Sim, Symbols, EntityId) {
    let (mut sim, s) = match_with(input, 9, 5000, &[]);
    sim.step(&[spawn(&s, PLAYER, "PCV", 11, 11)]).unwrap();
    let yard = unit(&sim, &s, "PCV");
    request(&mut sim, &s, yard, "PCV_Deploy");
    sim.step(&[spawn(&s, PLAYER, name, 2, 2)]).unwrap();
    let host = unit(&sim, &s, name);
    place(&mut sim, &s, host, 15, 11);
    (sim, s, host)
}

fn fresh(sim: &mut Sim, s: &Symbols, name: &str, y: i32) -> EntityId {
    sim.step(&[spawn(s, PLAYER, name, 16, y)]).unwrap();
    find(sim, s, name)
        .into_iter()
        .find(|&e| sim.position(e).is_some())
        .unwrap()
}

#[test]
fn only_the_first_engineer_to_reach_a_damaged_ally_is_consumed() {
    for pack in inputs() {
        let (mut sim, s) = match_roster(pack, 0, 10000, &[], 3);
        sim.step(&[
            Command::SetAlliance {
                house: HouseId(1),
                alliance: 0,
            },
            spawn(&s, HouseId(1), "GACNST", 11, 10),
            spawn(&s, PLAYER, "ENGINEER", 16, 11),
            spawn(&s, PLAYER, "SENGINEER", 11, 14),
            spawn(&s, PLAYER, "AMCV", 32, 23),
        ])
        .unwrap();
        let building = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("GACNST"))
            .unwrap();
        let team = ["ENGINEER", "SENGINEER"].map(|name| unit(&sim, &s, name));
        damage_once(&mut sim, &s, building);
        sim.set_presentation_enabled(true);
        let ability = s.ability("Engineer_Repair").unwrap();
        for engineer in team {
            assert_eq!(sim.context_cast(PLAYER, engineer, building), Some(ability));
        }
        sim.step(&team.map(|id| Command::RequestAbility {
            house: PLAYER,
            caster: id.into(),
            ability,
        }))
        .unwrap();
        let targets = team.map(|id| Command::SelectAbilityTarget {
            house: PLAYER,
            caster: id.into(),
            cast: sim.cast_sessions(id)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(building),
        });
        sim.step(&targets).unwrap();
        let mut repairs = 0;
        for _ in 0..180 {
            repairs += sim
                .notices(PLAYER)
                .filter(|n| {
                    n.anchor == building && Some(n.tag) == s.tag("Economy_BuildingRenovated")
                })
                .count();
            tick(&mut sim, 1);
        }
        let (hp, max) = sim.health(building).unwrap();
        assert_eq!(hp, max);
        assert_eq!(repairs, 1);
        let survivors: Vec<_> = team.into_iter().filter(|&id| sim.is_alive(id)).collect();
        assert_eq!(survivors.len(), 1);
        assert!(sim.cast_sessions(survivors[0]).is_empty());
        assert_ne!(
            sim.context_cast(PLAYER, survivors[0], building),
            Some(ability)
        );
    }
}

fn shots(sim: &mut Sim, host: EntityId, frames: u64) -> Vec<engine_schema::AbilityId> {
    let mut result = Vec::new();
    for _ in 0..frames {
        for cue in sim.presentation_events() {
            if let engine_sim::PresentationEvent::WeaponFired {
                source,
                port: Some(_),
                ability,
                ..
            } = cue
                && *source == host
            {
                result.push(*ability);
            }
        }
        tick(sim, 1);
    }
    result
}

#[test]
fn reactor_counts_heads_and_rejects_a_vehicle_or_sixth_guest() {
    for input in inputs() {
        let (mut sim, s, plant) = facility(input, "YAPOWR");
        let supply = |sim: &Sim| {
            sim.counter(
                ScopeTarget::House(PLAYER),
                s.counter("Power_Supply").unwrap(),
            )
            .unwrap()
        };
        assert_eq!(supply(&sim), 150);
        for name in ["HTNK", "JUMPJET"] {
            let visitor = fresh(&mut sim, &s, name, 13);
            assert_ne!(
                sim.context_cast(PLAYER, visitor, plant),
                s.ability("Ability_EmbarkCarrier"),
                "{name}"
            );
            sim.step(&[Command::Despawn { entity: visitor }]).unwrap();
        }
        for (i, name) in ["BRUTE", "E1", "INIT", "E2", "GGI"].into_iter().enumerate() {
            let visitor = fresh(&mut sim, &s, name, 13);
            assert_eq!(
                sim.context_cast(PLAYER, visitor, plant),
                s.ability("Ability_EmbarkCarrier"),
                "{name}"
            );
            embark(&mut sim, &s, visitor, plant);
            assert_eq!(sim.container_slots(plant).count(), i + 1);
            assert_eq!(supply(&sim), 150 + 100 * (i as i64 + 1));
        }
        let extra = fresh(&mut sim, &s, "E1", 13);
        assert_eq!(sim.context_cast(PLAYER, extra, plant), None);
        assert_eq!(supply(&sim), 650);
        request(&mut sim, &s, plant, "Ability_ExitCarrier");
        tick(&mut sim, 12);
        assert_eq!(sim.container_slots(plant).count(), 0);
        assert_eq!(supply(&sim), 150);
    }
}

#[test]
fn bunker_checks_real_turret_and_uses_the_platform_weapon_only() {
    for (vehicle, passenger, weapon) in [
        ("CAOS", None, None),
        ("MIND", None, None),
        ("FV", None, Some("HoverMissile")),
        ("FV", Some("E1"), Some("CRM60")),
        ("HTK", Some("E1"), Some("HTK_Primary")),
    ] {
        let (mut sim, s, host) = facility(PLAIN.clone(), "NATBNK");
        let car = fresh(&mut sim, &s, vehicle, 13);
        if let Some(name) = passenger {
            let rider = fresh(&mut sim, &s, name, 14);
            embark(&mut sim, &s, rider, car);
            assert!(sim.position(rider).is_none());
        }
        let Some(weapon) = weapon else {
            assert_eq!(sim.context_cast(PLAYER, car, host), None, "{vehicle}");
            continue;
        };
        embark(&mut sim, &s, car, host);
        assert_eq!(sim.seat_handle(host, 0), Some(car));
        sim.set_presentation_enabled(true);
        sim.step(&[
            spawn(&s, PLAYER, "SMCV", 20, 14),
            spawn(&s, HouseId(1), "AMCV", 20, 11),
        ])
        .unwrap();
        let fired = shots(&mut sim, host, 120);
        assert!(
            !fired.is_empty() && fired.iter().all(|&id| Some(id) == s.ability(weapon)),
            "{vehicle} {passenger:?}: {fired:?} expected {weapon} {:?} {:?}",
            s.ability(weapon),
            sim.weapon_diagnostics()
        );
    }
}

#[test]
fn mobile_ports_replace_foot_weapons_and_forbid_melee() {
    for (name, distance, elite, victim, weapon) in [
        ("E1", 7, false, "AMCV", Some("Para")),
        ("E1", 8, false, "AMCV", None),
        ("E1", 8, true, "AMCV", Some("ParaE")),
        ("E1", 9, true, "AMCV", None),
        ("GGI", 10, false, "AMCV", Some("MissileLauncher")),
        ("GGI", 10, true, "AMCV", Some("MissileLauncherE")),
        ("GGI", 10, false, "JUMPJET", Some("MissileLauncher")),
        ("GGI", 11, false, "AMCV", None),
        ("BRUTE", 2, false, "AMCV", None),
        ("BRUTE", 2, true, "AMCV", None),
        ("BRUTE", 2, false, "E1", None),
        ("BRUTE", 2, true, "E1", None),
        ("YURIPR", 2, false, "AMCV", Some("Ability_OpenMindPulse")),
    ] {
        let (mut sim, s) = economy(0, 5000, &[]);
        let host = fresh(&mut sim, &s, "BFRT", 11);
        let rider = fresh(&mut sim, &s, name, 12);
        if elite {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(rider),
                counter: s.counter("Rank_Experience").unwrap(),
                delta: 10_000,
            }])
            .unwrap();
            assert!(sim.has_tag(ScopeTarget::Entity(rider), s.tag("Rank_Elite").unwrap()));
        }
        embark(&mut sim, &s, rider, host);
        assert!(sim.position(rider).is_none(), "{name}");
        sim.set_presentation_enabled(true);
        // Keep long-range shots observable independently of the host's sight.
        sim.step(&[
            spawn(&s, PLAYER, "SMCV", 16 + distance, 14),
            spawn(&s, HouseId(1), victim, 16 + distance, 11),
        ])
        .unwrap();
        let fired = shots(&mut sim, host, 85);
        assert_eq!(
            fired.first().copied(),
            weapon.map(|w| s.ability(w).unwrap()),
            "{name} {distance} elite={elite} vs {victim}: {fired:?} {:?}",
            sim.weapon_diagnostics()
        );
        assert_eq!(sim.owner_link_count(rider), 0);
        if name == "YURIPR" {
            let target = sim
                .entities()
                .find(|&id| {
                    sim.owner(id) == Some(HouseId(1)) && sim.template(id) == s.template(victim)
                })
                .unwrap();
            let (hp, max) = sim.health(target).unwrap();
            assert!(
                max - hp >= 100,
                "pulse did not apply at the host center: {hp}/{max}"
            );
        }
        request(&mut sim, &s, host, "Ability_ExitCarrier");
        tick(&mut sim, 5);
        assert!(sim.position(rider).is_some());
        assert!(!sim.has_tag(
            ScopeTarget::Entity(rider),
            s.tag("Garrison_OnDeck").unwrap()
        ));
        if matches!(name, "E1" | "GGI") && victim == "AMCV" && weapon.is_some() {
            let expected = match (name, elite) {
                ("E1", false) => "E1_Primary",
                ("E1", true) => "E1_PrimaryElite",
                ("GGI", false) => "GGI_Primary",
                ("GGI", true) => "GGI_PrimaryElite",
                _ => unreachable!(),
            };
            sim.step(&[spawn(&s, HouseId(1), "SMCV", 15, 10)]).unwrap();
            let mut actual = None;
            for _ in 0..110 {
                actual = sim.presentation_events().iter().find_map(|cue| match *cue {
                    engine_sim::PresentationEvent::WeaponFired {
                        source,
                        port: None,
                        ability,
                        ..
                    } if source == rider => Some(ability),
                    _ => None,
                });
                if actual.is_some() {
                    break;
                }
                tick(&mut sim, 1);
            }
            assert_eq!(actual, s.ability(expected), "dismounted {expected}");
        }
    }
}
