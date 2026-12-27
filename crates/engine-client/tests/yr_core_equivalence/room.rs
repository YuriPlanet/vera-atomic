// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn setting(s: &Symbols, name: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Global,
        counter: s.counter(name).unwrap(),
        delta,
    }
}

#[test]
fn room_technology_and_repacking_apply_on_all_inputs() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 10000, &[], 2);
        sim.step(&[
            setting(&s, "Technology_RoomTechLevel", -9),
            setting(&s, "Technology_RepackEnabled", -1),
            spawn(&s, PLAYER, "GACNST", 10, 10),
            spawn(&s, PLAYER, "GAWEAP", 2, 2),
        ])
        .unwrap();
        let yard = unit(&sim, &s, "GACNST");
        let factory = unit(&sim, &s, "GAWEAP");
        place(&mut sim, &s, factory, 15, 10);
        let initial = funds(&sim, &s);
        request(&mut sim, &s, yard, "GACNST_Repack");
        assert!(sim.is_alive(yard));
        request(&mut sim, &s, factory, "MTNK_Train");
        assert!(sim.production_queue(factory).is_empty());
        assert_eq!(initial, funds(&sim, &s));
        sim.step(&[
            setting(&s, "Technology_RoomTechLevel", 1),
            setting(&s, "Technology_RepackEnabled", 1),
        ])
        .unwrap();
        request(&mut sim, &s, factory, "MTNK_Train");
        assert_eq!(sim.production_queue(factory).len(), 1);
        request(&mut sim, &s, yard, "GACNST_Repack");
        assert!(!sim.is_alive(yard));
        assert_eq!(find(&sim, &s, "AMCV").len(), 1);
    }
}

#[test]
fn room_multi_engineer_uses_pre_hit_health_and_a_nonlethal_floor() {
    let src = RuleSources::read(&pack().join("rules.ini")).unwrap();
    for (max, hp, left, claim) in [
        (1000, 1000, 670, false),
        (1000, 331, 1, false),
        (1000, 330, 330, true),
        (1000, 329, 329, true),
        (1000, 250, 250, true),
        (1000, 249, 249, true),
        (101, 34, 1, false),
        (101, 33, 33, true),
        (2, 2, 1, false),
        (2, 1, 1, true),
    ] {
        let text = format!(
            "[Entity:TestSite]\nTags=Economy_Capturable\nVitality.MaxHP={max}\nEvents=SetInitial\n[Event:SetInitial]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,{},Warhead=Impact_Breach)\n",
            max - hp
        );
        let mut layers = src.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "room.ini",
            text: &text,
        });
        let (mut sim, s) = match_roster(compile_layers(&layers).unwrap(), 0, 10000, &[], 2);
        sim.step(&[
            setting(&s, "Economy_RequireBreach", 1),
            spawn(&s, HouseId(1), "TestSite", 10, 10),
            spawn(&s, PLAYER, "ENGINEER", 9, 10),
        ])
        .unwrap();
        let target = sim
            .entities()
            .find(|&e| {
                sim.template(e) == s.template("TestSite") && sim.owner(e) == Some(HouseId(1))
            })
            .unwrap();
        let engineer = unit(&sim, &s, "ENGINEER");
        assert_eq!(sim.health(target), Some((hp, max)));
        request(&mut sim, &s, engineer, "Engineer_Capture");
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: engineer.into(),
            cast: sim.cast_sessions(engineer)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
        wait_for_entry(&mut sim, engineer);
        assert_eq!(
            sim.health(target),
            Some((left, max)),
            "{hp} {:?}",
            sim.diagnostics()
        );
        assert_eq!(
            sim.owner(target),
            Some(if claim { PLAYER } else { HouseId(1) })
        );
    }
}

pub(super) fn enter(
    sim: &mut Sim,
    s: &Symbols,
    house: HouseId,
    target: EntityId,
    cell: (i32, i32),
) {
    sim.step(&[spawn(s, house, "ENGINEER", cell.0, cell.1)])
        .unwrap();
    let engineer = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(house) && sim.template(id) == s.template("ENGINEER"))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: engineer.into(),
        ability: s.ability("Engineer_Capture").unwrap(),
    }])
    .unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster: engineer.into(),
        cast: sim.cast_sessions(engineer)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    wait_for_entry(sim, engineer);
}

#[test]
fn breach_uses_original_ownership_and_the_actual_room_switch() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 10000, &[], 3);
        let enemy = HouseId(1);
        let passive = HouseId(2);
        sim.step(&[
            setting(&s, "Economy_RequireBreach", 1),
            spawn(&s, passive, "Terrain_NeutralMarker", 2, 2),
            spawn(&s, enemy, "CAOILD", 12, 12),
            spawn(&s, passive, "CAOILD", 24, 12),
        ])
        .unwrap();
        let site = |h| {
            sim.entities()
                .find(|&id| sim.owner(id) == Some(h) && sim.template(id) == s.template("CAOILD"))
                .unwrap()
        };
        let normal = site(enemy);
        let tech = site(passive);
        for (hp, owner) in [(670, enemy), (340, enemy), (10, enemy), (10, PLAYER)] {
            enter(&mut sim, &s, PLAYER, normal, (11, 12));
            assert_eq!(
                sim.health(normal),
                Some((hp, 1000)),
                "{:?}",
                sim.diagnostics()
            );
            assert_eq!(sim.owner(normal), Some(owner));
        }
        for h in [PLAYER, enemy, PLAYER] {
            enter(&mut sim, &s, h, tech, (23, 12));
            assert_eq!(sim.health(tech), Some((1000, 1000)));
            assert_eq!(sim.owner(tech), Some(h));
        }
        sim.step(&[
            setting(&s, "Economy_RequireBreach", -1),
            spawn(&s, enemy, "CAOILD", 32, 12),
        ])
        .unwrap();
        let new_site = sim
            .entities()
            .find(|&id| sim.owner(id) == Some(enemy) && sim.template(id) == s.template("CAOILD"))
            .unwrap();
        enter(&mut sim, &s, PLAYER, new_site, (31, 12));
        assert_eq!(sim.health(new_site), Some((1000, 1000)));
        assert_eq!(sim.owner(new_site), Some(PLAYER));
    }
}

#[test]
fn two_engineers_in_one_frame_use_successive_pre_hit_health() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 10000, &[], 2);
        sim.step(&[
            setting(&s, "Economy_RequireBreach", 1),
            spawn(&s, HouseId(1), "CAOILD", 12, 12),
        ])
        .unwrap();
        let site = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("CAOILD"))
            .unwrap();
        for (health, owner) in [(340, HouseId(1)), (10, PLAYER)] {
            sim.step(&[
                spawn(&s, PLAYER, "ENGINEER", 11, 12),
                spawn(&s, PLAYER, "ENGINEER", 11, 13),
            ])
            .unwrap();
            let crew = find(&sim, &s, "ENGINEER");
            assert_eq!(crew.len(), 2);
            let requests = crew
                .iter()
                .map(|&caster| Command::RequestAbility {
                    house: PLAYER,
                    caster: caster.into(),
                    ability: s.ability("Engineer_Capture").unwrap(),
                })
                .collect::<Vec<_>>();
            sim.step(&requests).unwrap();
            let selections = crew
                .iter()
                .map(|&caster| Command::SelectAbilityTarget {
                    house: PLAYER,
                    caster: caster.into(),
                    cast: sim.cast_sessions(caster)[0].id,
                    stage: 0,
                    attempt: 0,
                    target: AbilityTarget::Entity(site),
                })
                .collect::<Vec<_>>();
            sim.step(&selections).unwrap();
            assert!(crew.iter().all(|&id| sim.is_alive(id)));
            wait_for_entry(&mut sim, crew[0]);
            assert_eq!(
                sim.health(site),
                Some((health, 1000)),
                "{:?}",
                sim.diagnostics()
            );
            assert_eq!(sim.owner(site), Some(owner));
            assert!(crew.iter().all(|&e| !sim.is_alive(e)));
        }
    }
}

#[path = "room/outcomes.rs"]
mod outcomes;
