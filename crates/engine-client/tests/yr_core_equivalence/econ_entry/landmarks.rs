// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeSet;

const NEUTRAL: HouseId = HouseId(2);

fn request(s: &Symbols, actor: EntityId, action: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster: actor.into(),
        ability: s.ability(action).unwrap(),
    }
}

fn lookup(game: &Match, s: &Symbols, name: &str) -> EntityId {
    let sim = &game.sims[0];
    sim.entities()
        .find(|&id| sim.template(id) == s.template(name))
        .unwrap()
}

fn open() -> (Match, Symbols, EntityId) {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut game = Match {
        sims: inputs.map(wide_match),
        frame: 0,
    };
    game.step(&[
        spawn(&s, PLAYER, "GACNST", 12, 12),
        spawn(&s, NEUTRAL, "Terrain_NeutralMarker", 3, 3),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
            delta: 20_000,
        },
        Command::AddCounter {
            target: ScopeTarget::Global,
            counter: s.counter("Technology_RoomTechLevel").unwrap(),
            delta: -9,
        },
    ]);
    place_blueprint(&mut game, &s, "GAPOWR");
    let barracks = place_blueprint(&mut game, &s, "GAPILE");
    game.until(game.frame + 3);
    for sim in &game.sims {
        assert_eq!(
            sim.counter(
                ScopeTarget::Global,
                s.counter("Technology_RoomTechLevel").unwrap()
            ),
            Some(1)
        );
    }
    (game, s, barracks)
}

fn check(game: &Match, s: &Symbols, building: EntityId, ability: &str, expected: bool) {
    for sim in &game.sims {
        assert_eq!(
            sim.observe_production_admission(
                PLAYER,
                building,
                s.ability(ability).unwrap(),
                &mut 16_384
            ),
            Ok(expected),
            "{ability} at {}",
            game.frame
        );
    }
}

fn occupy(game: &mut Match, s: &Symbols, landmark: &str, x: i32) -> EntityId {
    game.step(&[spawn(s, NEUTRAL, landmark, x, 44)]);
    game.until(game.frame + 3);
    let original: BTreeSet<_> = game.sims[0].entities().collect();
    game.step(&[spawn(s, PLAYER, "E1", x - 1, 45)]);
    let host = lookup(game, s, landmark);
    let soldier = game.sims[0]
        .entities()
        .find(|&id| game.sims[0].template(id) == s.template("E1") && !original.contains(&id))
        .unwrap();
    game.until(game.frame + 3);
    game.step(&[request(s, soldier, "Ability_EmbarkCarrier")]);
    game.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: soldier.into(),
        cast: game.sims[0].cast_sessions(soldier)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(host),
    }]);
    for _ in 0..90 {
        if game.sims[0].owner(host) == Some(PLAYER) {
            break;
        }
        game.step(&[]);
    }
    for sim in &game.sims {
        assert_eq!(
            sim.owner(host),
            Some(PLAYER),
            "{landmark} {:?} {:?} {:?}",
            sim.position(soldier),
            sim.cast_sessions(soldier),
            sim.diagnostics()
        );
        assert_eq!(sim.container_templates(host).count(), 1);
    }
    host
}

#[test]
fn occupied_landmarks_grant_access_until_the_last_provider_leaves() {
    let (mut game, s, allied) = open();
    let action = "GHOST_Train";
    let balance = cash(&game.sims[0], &s);
    check(&game, &s, allied, action, false);
    game.step(&[request(&s, allied, action)]);
    let c = occupy(&mut game, &s, "CAWA2C", 35);
    assert_eq!(cash(&game.sims[0], &s), balance);
    check(&game, &s, allied, action, true);
    let d = occupy(&mut game, &s, "CAWA2D", 50);
    game.step(&[request(&s, allied, action)]);
    game.until(game.frame + 35);
    let paid = balance - cash(&game.sims[0], &s);
    assert!((1..1000).contains(&paid));
    game.step(&[request(&s, c, "Ability_ExitCarrier")]);
    game.until(game.frame + 10);
    assert_eq!(game.sims[0].owner(c), Some(NEUTRAL));
    check(&game, &s, allied, action, true);
    assert!(balance - cash(&game.sims[0], &s) >= paid);
    game.step(&[request(&s, d, "Ability_ExitCarrier")]);
    game.until(game.frame + 10);
    check(&game, &s, allied, action, false);
    for sim in &game.sims {
        assert_eq!(sim.owner(d), Some(NEUTRAL));
        assert_eq!(cash(sim, &s), balance);
    }
    game.step(&[request(&s, allied, action)]);
    game.until(game.frame + 30);
    assert_eq!(cash(&game.sims[0], &s), balance);
}

#[test]
fn alternative_sites_bypass_research_but_still_need_a_real_factory() {
    let (mut game, s, allied) = open();
    let soviet = place_blueprint(&mut game, &s, "NAHAND");
    for action in ["GHOST_Train", "YURI_Train", "CLEG_Train"] {
        check(&game, &s, allied, action, false);
    }
    occupy(&mut game, &s, "CAWA2A", 36);
    check(&game, &s, allied, "GHOST_Train", true);
    check(&game, &s, soviet, "GHOST_Train", false);
    produce(&mut game, &s, allied, "GHOST_Train", "GHOST", 1000);
    let a = lookup(&game, &s, "CAWA2A");
    game.step(&[request(&s, a, "Ability_ExitCarrier")]);
    game.until(game.frame + 10);
    check(&game, &s, allied, "GHOST_Train", false);
    occupy(&mut game, &s, "CAWA2B", 48);
    check(&game, &s, allied, "GHOST_Train", true);
    occupy(&mut game, &s, "CARUS03", 60);
    check(&game, &s, soviet, "YURI_Train", true);
    produce(&mut game, &s, soviet, "YURI_Train", "YURI", 800);
    // The museum is an ownership condition. The stock definition does not allow entry.
    game.step(&[spawn(&s, NEUTRAL, "CAWASH16", 10, 55)]);
    check(&game, &s, allied, "CLEG_Train", false);
    game.step(&[spawn(&s, PLAYER, "CAWASH16", 18, 55)]);
    check(&game, &s, allied, "CLEG_Train", true);
    check(&game, &s, soviet, "CLEG_Train", false);
    produce(&mut game, &s, allied, "CLEG_Train", "CLEG", 1500);
}

#[test]
fn all_official_shelters_can_be_entered_and_vacated_with_their_other_events() {
    let roster = include_str!("../../../../../docs/reference/garrison-buildings.csv");
    let names: Vec<_> = roster
        .lines()
        .skip(1)
        .map(|line| line.split_once(',').unwrap().0)
        .chain(["CAWA2A", "CAWA2B", "CARUS03"])
        .collect();
    assert_eq!(names.len(), 148);
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut game = Match {
        sims: paths.map(wide_match),
        frame: 0,
    };
    game.step(&[spawn(&s, NEUTRAL, "Terrain_NeutralMarker", 1, 94)]);
    let mut sites = Vec::new();
    let mut soldiers = Vec::new();
    // Keep every group on the same open map, with independent approach/egress cells.
    for (i, &name) in names.iter().enumerate() {
        let x = 2 + 7 * (i % 13) as i32;
        let y = 2 + 7 * (i / 13) as i32;
        sites.push(spawn(&s, NEUTRAL, name, x, y));
        soldiers.push(spawn(&s, PLAYER, "E1", x - 1, y));
    }
    game.step(&sites);
    game.until(game.frame + 3);
    let hosts: Vec<_> = names.iter().map(|name| lookup(&game, &s, name)).collect();
    let vacant = s.tag("Garrison_VacantShelter").unwrap();
    for (name, &host) in names.iter().zip(&hosts) {
        assert!(
            game.sims[0].has_tag(ScopeTarget::Entity(host), vacant),
            "{name} not open"
        );
    }
    game.step(&soldiers);
    let bodies: Vec<_> = game.sims[0]
        .entities()
        .filter(|&e| game.sims[0].template(e) == s.template("E1"))
        .collect();
    assert_eq!(bodies.len(), hosts.len());
    game.until(game.frame + 4);
    let requests: Vec<_> = bodies
        .iter()
        .map(|&id| request(&s, id, "Ability_EmbarkCarrier"))
        .collect();
    game.step(&requests);
    let targets: Vec<_> = bodies
        .iter()
        .zip(&hosts)
        .map(|(&caster, &host)| Command::SelectAbilityTarget {
            caster: caster.into(),
            house: PLAYER,
            cast: game.sims[0].cast_sessions(caster)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(host),
        })
        .collect();
    game.step(&targets);
    game.until(game.frame + 15);
    for sim in &game.sims {
        for (name, &host) in names.iter().zip(&hosts) {
            assert_eq!(sim.owner(host), Some(PLAYER), "{name}");
            assert_eq!(sim.container_templates(host).count(), 1, "{name}");
        }
    }
    let exits: Vec<_> = hosts
        .iter()
        .map(|&id| request(&s, id, "Ability_ExitCarrier"))
        .collect();
    game.step(&exits);
    game.until(game.frame + 12);
    for sim in &game.sims {
        for (name, &host) in names.iter().zip(&hosts) {
            assert_eq!(sim.owner(host), Some(NEUTRAL), "{name}");
            assert_eq!(sim.container_templates(host).count(), 0, "{name}");
            assert!(
                sim.has_tag(ScopeTarget::Entity(host), vacant),
                "{name} not reopened"
            );
        }
        assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
    }
}
