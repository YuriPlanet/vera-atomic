// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const OPPONENT: HouseId = HouseId(2);
const NEUTRAL: HouseId = HouseId(3);

fn patient(sim: &Sim, s: &Symbols, house: HouseId, name: &str) -> EntityId {
    sim.entities()
        .find(|&e| sim.template(e) == s.template(name) && sim.owner(e) == Some(house))
        .unwrap()
}

#[test]
fn medical_pulses_read_live_alliances_and_each_staffed_provider_once() {
    // The non-playing owner deliberately shares a team to exercise both sides
    // of its exclusion independently of the normal launcher assignment.
    let (mut game, s) = coast_with(
        &[
            ("Terrain_NeutralMarker", NEUTRAL, 1, 34, None),
            ("CAHOSP", NEUTRAL, 4, 26, None),
            ("CAMACH", NEUTRAL, 11, 26, None),
            ("ENGINEER", NEUTRAL, 4, 31, Some(20)),
            ("HTNK", NEUTRAL, 12, 31, Some(300)),
            ("CAHOSP", PARTNER, 1, 1, None),
            ("CATHOSP", PARTNER, 8, 1, None),
            ("CAMACH", PARTNER, 1, 7, None),
            ("CAMACH", PLAYER, 8, 7, None),
            ("ENGINEER", PLAYER, 8, 12, Some(20)),
            ("E1_FormDeployed", PLAYER, 10, 12, Some(20)),
            ("HTNK", PLAYER, 14, 12, Some(300)),
            ("DLPH", PLAYER, 24, 12, Some(50)),
            ("DEST", PLAYER, 28, 12, Some(300)),
            ("ENGINEER", OPPONENT, 18, 34, Some(20)),
        ],
        &[0, 0, 2, 0],
    );
    let hp = |game: &Match, house, name| {
        let sim = &game.sims[0];
        sim.health(patient(sim, &s, house, name)).unwrap().0
    };
    game.until(50);
    assert_eq!(hp(&game, PLAYER, "ENGINEER"), 20);
    game.until(51);
    assert_eq!(hp(&game, PLAYER, "ENGINEER"), 60);
    assert_eq!(hp(&game, PLAYER, "E1_FormDeployed"), 60);
    assert_eq!(hp(&game, PLAYER, "DLPH"), 90);
    game.until(75);
    assert_eq!(hp(&game, PLAYER, "HTNK"), 300);
    game.until(76);
    assert_eq!(hp(&game, PLAYER, "HTNK"), 310);
    assert_eq!(hp(&game, PLAYER, "DEST"), 310);

    game.step(&[Command::SetAlliance {
        house: PARTNER,
        alliance: 1,
    }]);
    game.until(151);
    assert_eq!(hp(&game, PLAYER, "ENGINEER"), 60);
    assert_eq!(hp(&game, PLAYER, "HTNK"), 315);
    let remove = |name| Command::Despawn {
        entity: patient(&game.sims[0], &s, PARTNER, name),
    };
    game.step(&[
        remove("CATHOSP"),
        remove("CAMACH"),
        Command::SetAlliance {
            house: PARTNER,
            alliance: 0,
        },
    ]);
    game.until(226);
    assert_eq!(hp(&game, PLAYER, "DLPH"), 110);
    assert_eq!(hp(&game, PLAYER, "HTNK"), 320);
    assert_eq!(hp(&game, NEUTRAL, "ENGINEER"), 20);
    assert_eq!(hp(&game, NEUTRAL, "HTNK"), 300);
    assert_eq!(hp(&game, OPPONENT, "ENGINEER"), 20);
}

#[test]
fn free_shop_healing_never_pays_for_a_boarder_purge() {
    let (mut game, s) = coast_with(
        &[
            ("CAMACH", PARTNER, 1, 1, None),
            ("HTNK", PLAYER, 12, 12, Some(350)),
            ("DRON", OPPONENT, 13, 12, None),
            ("LCRF", PLAYER, 26, 12, Some(260)),
            ("SQD", OPPONENT, 27, 12, None),
        ],
        &[0, 0, 2],
    );
    let wallet = |game: &Match| {
        game.sims[0]
            .counter(
                ScopeTarget::House(PLAYER),
                s.counter("Economy_Credits").unwrap(),
            )
            .unwrap()
    };
    let cash = wallet(&game);
    game.until(75);
    let hp = |game: &Match, name| {
        game.sims[0]
            .health(unit(&game.sims[0], &s, name))
            .unwrap()
            .0
    };
    let before = [hp(&game, "HTNK"), hp(&game, "LCRF")];
    game.step(&[]);
    for ((host, passenger), life) in [("HTNK", "DRON"), ("LCRF", "SQD")].into_iter().zip(before) {
        let sim = &game.sims[0];
        let victim = unit(sim, &s, host);
        let rider = patient(sim, &s, OPPONENT, passenger);
        assert_eq!(hp(&game, host), life + 5, "{host}");
        assert_eq!(
            sim.spatial_pose(rider),
            sim.spatial_pose(victim),
            "{passenger}"
        );
    }
    assert_eq!(wallet(&game), cash);
    game.until(130);
    assert!(hp(&game, "HTNK") < before[0] && hp(&game, "LCRF") < before[1]);
}
