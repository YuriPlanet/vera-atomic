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
            setting(&s, "RoomTechLevel", -9),
            setting(&s, "RepackEnabled", -1),
            spawn(&s, PLAYER, "GACNST", 10, 10),
            spawn(&s, PLAYER, "GAWEAP", 2, 2),
        ])
        .unwrap();
        let yard = unit(&sim, &s, "GACNST");
        let factory = unit(&sim, &s, "GAWEAP");
        place(&mut sim, &s, factory, 15, 10);
        let initial = funds(&sim, &s);
        request(&mut sim, &s, yard, "RepackAllied");
        assert!(sim.is_alive(yard));
        request(&mut sim, &s, factory, "TrainGTNK");
        assert!(sim.production_queue(factory).is_empty());
        assert_eq!(initial, funds(&sim, &s));
        sim.step(&[
            setting(&s, "RoomTechLevel", 1),
            setting(&s, "RepackEnabled", 1),
        ])
        .unwrap();
        request(&mut sim, &s, factory, "TrainGTNK");
        assert_eq!(sim.production_queue(factory).len(), 1);
        request(&mut sim, &s, yard, "RepackAllied");
        assert!(!sim.is_alive(yard));
        assert_eq!(find(&sim, &s, "AMCV").len(), 1);
    }
}

#[test]
fn room_multi_engineer_uses_pre_hit_health_and_a_nonlethal_floor() {
    let src = RuleSources::read(&pack().join("rules.ini")).unwrap();
    for (hp, left, claim) in [
        (1000, 563, false),
        (260, 125, false),
        (250, 250, true),
        (249, 249, true),
    ] {
        let text = format!(
            "[Entity:TestSite]\nTags=Capturable\nVitality.MaxHP=1000\nEvents=SetInitial\n[Event:SetInitial]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,{},Warhead=Breach)\n",
            1000 - hp
        );
        let mut layers = src.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "room.ini",
            text: &text,
        });
        let (mut sim, s) = match_roster(compile_layers(&layers).unwrap(), 0, 10000, &[], 2);
        sim.step(&[
            setting(&s, "RequireBreach", 1),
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
        assert_eq!(sim.health(target), Some((hp, 1000)));
        request(&mut sim, &s, engineer, "CaptureBuilding");
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: engineer.into(),
            cast: sim.cast_sessions(engineer)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
        assert!(!sim.is_alive(engineer));
        assert_eq!(
            sim.health(target),
            Some((left, 1000)),
            "{hp} {:?}",
            sim.diagnostics()
        );
        assert_eq!(
            sim.owner(target),
            Some(if claim { PLAYER } else { HouseId(1) })
        );
    }
}
