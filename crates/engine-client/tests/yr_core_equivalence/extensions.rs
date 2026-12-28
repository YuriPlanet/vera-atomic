// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

static DRIVERS: LazyLock<[Compilation; 3]> = LazyLock::new(|| profile_inputs(&["drivers"]));
static FENCE: LazyLock<[Compilation; 3]> = LazyLock::new(|| profile_inputs(&["fence"]));

fn cast(sim: &mut Sim, s: &Symbols, who: EntityId, skill: &str, target: EntityId) {
    request(sim, s, who, skill);
    if let Some(cast) = sim.cast_sessions(who).first().map(|c| c.id) {
        let _ = sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: who.into(),
            cast,
            target: AbilityTarget::Entity(target),
        }]);
    }
}
#[test]
fn driver_changes_revoke_the_old_controller_and_allow_recovery() {
    for input in DRIVERS.iter() {
        let (mut sim, s) = match_with_houses(input.clone(), 0, 0, &[], true);
        sim.step(&[
            spawn(&s, HouseId(2), "Terrain_NeutralMarker", 1, 1),
            spawn(&s, PLAYER, "AMCV", 40, 30),
            spawn(&s, HouseId(1), "SMCV", 40, 35),
            spawn(&s, HouseId(1), "HTNK", 10, 10),
            spawn(&s, PLAYER, "ENGINEER", 11, 10),
        ])
        .unwrap();
        let hull = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("HTNK"))
            .unwrap();
        let driver = unit(&sim, &s, "ENGINEER");
        cast(&mut sim, &s, driver, "Ability_RemoveDriver", hull);
        tick(&mut sim, 3);
        let empty = s.tag("Drivers_Uncrewed").unwrap();
        assert!(sim.has_tag(ScopeTarget::Entity(hull), empty));
        assert_eq!(sim.owner(hull), Some(HouseId(2)));
        let hp = sim.health(driver);
        tick(&mut sim, 100);
        assert_eq!(sim.health(driver), hp);
        cast(&mut sim, &s, driver, "Ability_TakeControls", hull);
        tick(&mut sim, 3);
        assert_eq!(sim.owner(hull), Some(PLAYER));
        assert!(!sim.is_alive(driver));
        assert!(!sim.has_tag(ScopeTarget::Entity(hull), empty));
        let _ = sim.step(&[Command::Move {
            house: HouseId(1),
            entities: vec![hull],
            target: CellCoord { x: 17, y: 10 },
            append: false,
        }]);
        tick(&mut sim, 20);
        assert_eq!(sim.position(hull).unwrap().cell_floor().x, 10);
    }
}

#[test]
fn tagged_transfer_requires_one_receiver_and_two_thieves_cannot_claim_one_hull() {
    for (n, tank) in [(0, "MTNK"), (2, "LTNK")] {
        let (mut sim, s) = match_with_houses(DRIVERS[0].clone(), 0, 0, &[], true);
        for i in 0..n {
            sim.step(&[spawn(&s, HouseId(i + 1), "Terrain_NeutralMarker", 1, 1)])
                .unwrap();
        }
        sim.step(&[
            spawn(&s, HouseId(1), tank, 10, 10),
            spawn(&s, PLAYER, "ENGINEER", 11, 10),
            spawn(&s, PLAYER, "YENGINEER", 10, 11),
        ])
        .unwrap();
        let hull = sim
            .entities()
            .find(|&e| sim.template(e) == s.template(tank))
            .unwrap();
        let a = unit(&sim, &s, "ENGINEER");
        let b = unit(&sim, &s, "YENGINEER");
        cast(&mut sim, &s, a, "Ability_RemoveDriver", hull);
        tick(&mut sim, 2);
        assert_eq!(sim.owner(hull), Some(HouseId(1)));
        assert!(!sim.has_tag(
            ScopeTarget::Entity(hull),
            s.tag("Drivers_Uncrewed").unwrap()
        ));
        for id in [a, b] {
            request(&mut sim, &s, id, "Ability_TakeControls");
        }
        let orders = [a, b].map(|caster| Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: caster.into(),
            cast: sim.cast_sessions(caster)[0].id,
            target: AbilityTarget::Entity(hull),
        });
        let _ = sim.step(&orders);
        tick(&mut sim, 3);
        assert_eq!(sim.owner(hull), Some(PLAYER));
        assert_ne!(sim.is_alive(a), sim.is_alive(b));
    }
}

#[test]
fn guest_pair_is_not_in_the_tech_tree_and_drives_two_distinct_guns() {
    for input in profile_inputs(&["ifv"]) {
        for (crew, skill) in [
            ("PRES", "CowShot"),
            ("Ifv_GuestOfficer", "CRSuperMindBlast"),
        ] {
            let (mut sim, s) = match_with_houses(input.clone(), 0, 0, &[], true);
            sim.step(&[spawn(&s, PLAYER, "FV", 10, 10)]).unwrap();
            tick(&mut sim, 12);
            let hull = unit(&sim, &s, "FV");
            let passenger = unit(&sim, &s, crew);
            cast(&mut sim, &s, passenger, "Ability_EmbarkCarrier", hull);
            tick(&mut sim, 8);
            assert_eq!(sim.container_templates(hull).count(), 1);
            let friend = unit(
                &sim,
                &s,
                if crew == "PRES" {
                    "Ifv_GuestOfficer"
                } else {
                    "PRES"
                },
            );
            let before = sim.health(friend);
            sim.set_presentation_enabled(true);
            sim.step(&[spawn(&s, HouseId(1), "HTNK", 11, 10)]).unwrap();
            let foe = sim
                .entities()
                .find(|&id| sim.owner(id) == Some(HouseId(1)))
                .unwrap();
            let gun = s.ability(skill).unwrap();
            tick(&mut sim, 30);
            assert!(
                sim.health(foe).unwrap().0 < 400,
                "{crew}: {:?}",
                sim.health(foe)
            );
            assert_eq!(sim.health(friend), before);
            let due = sim.ability_cooldown_until(hull, gun).unwrap();
            assert!(due > sim.frame());
            request(&mut sim, &s, hull, "Ability_ExitCarrier");
            tick(&mut sim, 3);
            assert_eq!(sim.container_templates(hull).count(), 0);
            assert_eq!(
                sim.ability_cooldown_until(hull, s.ability("HoverMissile").unwrap()),
                Some(due)
            );
        }
    }
}

#[test]
fn powered_links_close_over_occupants_then_retract_and_rebuild() {
    for input in FENCE.iter() {
        let (mut sim, s) = match_with_houses(input.clone(), 5, 10000, &[], true);
        sim.step(&[spawn(&s, PLAYER, "NACNST", 9, 9)]).unwrap();
        let yard = unit(&sim, &s, "NACNST");
        build(&mut sim, &s, yard, "NAPOWR", 6, 9);
        let post = build(&mut sim, &s, yard, "Fence_RelayPost", 9, 15);
        build(&mut sim, &s, yard, "Fence_RelayPost", 14, 15);
        tick(&mut sim, 12);
        assert_eq!(
            find(&sim, &s, "Fence_BarrierX").len(),
            4,
            "{:?}",
            sim.diagnostics()
        );
        request(&mut sim, &s, post, "Structure_TogglePower");
        tick(&mut sim, 12);
        assert!(find(&sim, &s, "Fence_BarrierX").is_empty());
        sim.step(&[spawn(&s, PLAYER, "HTNK", 11, 15)]).unwrap();
        let tank = unit(&sim, &s, "HTNK");
        tick(&mut sim, 8);
        assert!(sim.is_alive(tank));
        request(&mut sim, &s, post, "Structure_TogglePower");
        tick(&mut sim, 12);
        assert!(!sim.is_alive(tank));
        assert_eq!(find(&sim, &s, "Fence_BarrierX").len(), 4);
        let start = std::time::Instant::now();
        for cycle in 0..16 {
            request(&mut sim, &s, post, "Structure_TogglePower");
            tick(&mut sim, 8);
            assert_eq!(
                find(&sim, &s, "Fence_BarrierX").len(),
                if cycle % 2 == 0 { 0 } else { 4 }
            );
            assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
        }
        eprintln!("8 relay reconnects elapsed={:?}", start.elapsed());
        request(&mut sim, &s, post, "Structure_Sell");
        tick(&mut sim, 12);
        assert!(find(&sim, &s, "Fence_BarrierX").is_empty());
    }
}

#[test]
fn a_retracted_span_cannot_intercept_a_shell() {
    for closed in [false, true] {
        let (mut sim, s) = match_with_houses(FENCE[0].clone(), 5, 10000, &[], true);
        sim.step(&[spawn(&s, PLAYER, "NACNST", 9, 9)]).unwrap();
        let yard = unit(&sim, &s, "NACNST");
        build(&mut sim, &s, yard, "NAPOWR", 6, 9);
        let post = build(&mut sim, &s, yard, "Fence_RelayPost", 9, 15);
        build(&mut sim, &s, yard, "Fence_RelayPost", 14, 15);
        if !closed {
            request(&mut sim, &s, post, "Structure_TogglePower");
        }
        tick(&mut sim, 12);
        sim.set_presentation_enabled(true);
        sim.step(&[
            spawn(&s, PLAYER, "HTNK", 11, 13),
            spawn(&s, HouseId(1), "AMCV", 11, 18),
        ])
        .unwrap();
        let mut hits = Vec::new();
        for _ in 0..60 {
            for e in sim.presentation_events() {
                if let engine_sim::PresentationEvent::ProjectileArrived { pose, .. } = e {
                    hits.push(pose.position.cell_floor().y);
                }
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0], if closed { 15 } else { 18 });
    }
}

#[test]
fn extended_assembly_matches_on_every_frame_with_optional_capture() {
    exercise(profile_inputs(&["storage", "drivers", "fence", "ifv"]));
}
