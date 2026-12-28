// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::InitialEntitySpawn;

#[path = "repairs/tech.rs"]
mod tech;

const PARTNER: HouseId = HouseId(1);

type Spawn<'a> = (&'a str, HouseId, i32, i32, Option<i64>);

pub(super) fn coast(roster: &[Spawn<'_>]) -> (Match, Symbols) {
    coast_with(roster, &[0, 0])
}

fn coast_with(roster: &[Spawn<'_>], alliances: &[u32]) -> (Match, Symbols) {
    coast_for(inputs(), roster, alliances)
}

pub(super) fn coast_for(
    paths: [Compilation; 3],
    roster: &[Spawn<'_>],
    alliances: &[u32],
) -> (Match, Symbols) {
    let s = paths[0].symbols.clone();
    let cells = (0..36)
        .flat_map(|y| {
            (0..40).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: if x >= 20 { 3 } else { 0 },
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let scene = InitialScene {
        spawns: roster
            .iter()
            .map(|&(name, house, x, y, hp)| InitialEntitySpawn {
                template: s.template(name).unwrap(),
                house,
                cell: CellCoord { x, y },
                facing: 0,
                surface_id: 0,
                health_override: hp,
            })
            .collect(),
        ..Default::default()
    };
    let sims = paths.map(|input| {
        Sim::try_start_on_map(
            input.rules,
            alliances
                .iter()
                .enumerate()
                .map(|(i, &alliance)| HouseSetup {
                    side: if i == 1 { 5 } else { 0 },
                    alliance,
                })
                .collect(),
            map.clone(),
            &scene,
            &[Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Economy_Credits").unwrap(),
                delta: 20000,
            }],
        )
        .unwrap()
    });
    let mut state = Match { sims, frame: 1 };
    state.check();
    state.until(6);
    (state, s)
}

fn enter(state: &mut Match, s: &Symbols, guest: EntityId, port: EntityId) {
    let ability = s.ability("Ability_SeekService").unwrap();
    assert_eq!(
        state.sims[0].context_cast(PLAYER, guest, port),
        Some(ability),
        "{guest:?} -> {port:?}"
    );
    state.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: guest.into(),
        ability,
    }]);
    let cast = state.sims[0].cast_sessions(guest)[0].id;
    state.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: guest.into(),
        cast,
        target: AbilityTarget::Entity(port),
    }]);
}

#[test]
fn three_yards_and_allied_pads_bill_the_guest_only_after_arrival() {
    let (mut game, s) = coast(&[
        ("GAPOWR", PARTNER, 2, 4, None),
        ("GADEPT", PARTNER, 8, 5, None),
        ("HTNK", PLAYER, 14, 6, Some(391)),
        ("NADEPT", PARTNER, 8, 14, None),
        ("LCRF", PLAYER, 14, 15, Some(291)),
        ("GAPOWR", PLAYER, 12, 27, None),
        ("GAYARD", PLAYER, 20, 4, None),
        ("DEST", PLAYER, 27, 5, Some(591)),
        ("NAYARD", PLAYER, 20, 13, None),
        ("HYD", PLAYER, 27, 14, Some(391)),
        ("YAYARD", PLAYER, 20, 22, None),
        ("SUB", PLAYER, 27, 23, Some(591)),
    ]);
    let actors = [
        ("HTNK", "GADEPT", 9, 6, 391),
        ("LCRF", "NADEPT", 10, 15, 291),
        ("DEST", "GAYARD", 23, 5, 591),
        ("HYD", "NAYARD", 23, 14, 391),
        ("SUB", "YAYARD", 23, 23, 591),
    ]
    .map(|(guest, site, x, y, hp)| {
        let port = game.sims[0]
            .entities()
            .find(|&e| game.sims[0].template(e) == s.template(site))
            .unwrap();
        (unit(&game.sims[0], &s, guest), port, CellCoord { x, y }, hp)
    });
    let sim = &game.sims[0];
    let service = s.ability("Ability_SeekService");
    let cash = funds(sim, &s);
    let ally_cash = |sim: &Sim| {
        sim.counter(
            ScopeTarget::House(PARTNER),
            s.counter("Economy_Credits").unwrap(),
        )
    };
    let other = ally_cash(sim);
    for (client, dock) in [(0, 2), (2, 0)] {
        assert_ne!(
            sim.context_cast(PLAYER, actors[client].0, actors[dock].1),
            service
        );
    }
    for (guest, port, ..) in actors {
        enter(&mut game, &s, guest, port);
    }
    let mut pulses = [None; 5];
    while game.frame < 580 {
        game.step(&[]);
        let sim = &game.sims[0];
        for (index, &(guest, _, seat, hp)) in actors.iter().enumerate() {
            let life = sim.health(guest).unwrap().0;
            if life == hp + 8 {
                assert!(game.frame < *pulses[index].get_or_insert(game.frame) + 15);
                assert_eq!(sim.position(guest).unwrap().cell_floor(), seat);
            } else if let Some(first) = pulses[index] {
                assert_eq!(life, hp + 9);
                assert!(game.frame >= first + 15);
            } else {
                assert_eq!(life, hp);
            }
        }
    }
    let sim = &game.sims[0];
    for (guest, port, seat, hp) in actors {
        assert_eq!(
            sim.health(guest).unwrap().0,
            hp + 9,
            "{guest:?} {:?} {:?} {:?}",
            sim.position(guest),
            sim.cast_sessions(guest),
            sim.ability_diagnostics()
        );
        assert_ne!(sim.position(guest).unwrap().cell_floor(), seat);
        assert!(sim.movement_status(guest).unwrap().ready);
        assert_ne!(sim.context_cast(PLAYER, guest, port), service);
    }
    // Eight points followed by a single point still require two paid steps.
    assert_eq!(cash - funds(sim, &s), 2 * (2 + 3 + 1 + 1 + 1));
    assert_eq!(ally_cash(sim), other);
}

#[test]
fn pad_rechecks_the_alliance_and_cancels_without_a_completion_notice() {
    for interrupt in [true, false] {
        let (mut game, s) = coast_with(
            &[
                ("GAPOWR", PARTNER, 2, 4, None),
                ("GADEPT", PARTNER, 8, 5, None),
                ("HTNK", PLAYER, 14, 6, Some(391)),
            ],
            &[0, 0, 2],
        );
        let guest = unit(&game.sims[0], &s, "HTNK");
        let pad = game.sims[0]
            .entities()
            .find(|&id| game.sims[0].template(id) == s.template("GADEPT"))
            .unwrap();
        game.sims[2].set_presentation_enabled(true);
        enter(&mut game, &s, guest, pad);
        let initial = funds(&game.sims[0], &s);
        let mut started = 0;
        let mut finished = 0;
        let mut revoked = false;
        while game.frame < 330 {
            let observed = &game.sims[2];
            for n in observed.notices(PARTNER).filter(|n| n.anchor == pad) {
                if Some(n.tag) == s.tag("Structure_ServiceStarted") {
                    started += 1;
                }
                if Some(n.tag) == s.tag("Structure_ServicePaidInFull") {
                    finished += 1;
                }
            }
            for h in [PLAYER, HouseId(2)] {
                assert!(!observed.notices(h).any(|n| {
                    n.anchor == pad
                        && [
                            s.tag("Structure_ServiceStarted"),
                            s.tag("Structure_ServicePaidInFull"),
                        ]
                        .contains(&Some(n.tag))
                }));
            }
            if interrupt && !revoked && observed.health(guest).unwrap().0 == 399 {
                revoked = true;
                game.step(&[Command::SetAlliance {
                    house: PARTNER,
                    alliance: 1,
                }]);
            } else {
                game.step(&[]);
            }
        }
        assert_eq!(revoked, interrupt);
        assert_eq!((started, finished), (1, usize::from(!interrupt)));
        let sim = &game.sims[0];
        assert_eq!(
            sim.health(guest).unwrap().0,
            if interrupt { 399 } else { 400 }
        );
        assert_eq!(initial - funds(sim, &s), if interrupt { 2 } else { 4 });
    }
}

#[test]
fn a_working_berth_does_not_take_the_shipyard_launch_lease() {
    let (mut game, s) = coast(&[
        ("GACNST", PLAYER, 11, 10, None),
        ("DEST", PLAYER, 28, 11, Some(10)),
    ]);
    // Use the actual activation events for the powered production queue.
    for (name, x) in [("GAPOWR", 15), ("GAYARD", 20)] {
        game.step(&[spawn(&s, PLAYER, name, x, 10)]);
        let id = unit(&game.sims[0], &s, name);
        game.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: id.into(),
            ability: s.ability("Ability_PlaceBuilding").unwrap(),
        }]);
        game.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: id.into(),
            cast: game.sims[0].cast_sessions(id)[0].id,
            target: AbilityTarget::Cell(CellCoord { x, y: 10 }),
        }]);
        assert_eq!(game.sims[0].is_blueprint_pending(id), Some(false));
    }
    let yard = unit(&game.sims[0], &s, "GAYARD");
    let client = unit(&game.sims[0], &s, "DEST");
    enter(&mut game, &s, client, yard);
    while game.frame < 210 && game.sims[0].health(client).unwrap().0 == 10 {
        game.step(&[]);
    }
    assert_eq!(game.sims[0].health(client).unwrap().0, 18);
    let at = CellCoord { x: 23, y: 11 };
    assert_eq!(game.sims[0].position(client).unwrap().cell_floor(), at);
    // A third vessel blocks the regular production exit outside the bay.
    game.step(&[
        spawn(&s, PLAYER, "HYD", 24, 11),
        Command::RequestAbility {
            house: PLAYER,
            caster: yard.into(),
            ability: s.ability("LCRF_Train").unwrap(),
        },
    ]);
    assert!(
        !game.sims[0].production_queue_is_empty(yard),
        "{:?} {:?}",
        game.sims[0].ability_diagnostics(),
        game.sims[0].production_diagnostics()
    );
    let start = game.frame;
    while game.frame < start + 630 && find(&game.sims[0], &s, "LCRF").is_empty() {
        game.step(&[]);
    }
    let sim = &game.sims[0];
    let launched = unit(sim, &s, "LCRF");
    let cell = sim.position(launched).unwrap().cell_floor();
    assert_ne!(cell, at);
    assert_ne!(cell, CellCoord { x: 24, y: 11 });
    assert_eq!(sim.position(client).unwrap().cell_floor(), at);
    assert!(sim.health(client).unwrap().0 > 18);
    assert_eq!(
        funds(sim, &s),
        20000 - 900 - (sim.health(client).unwrap().0 - 10) / 8
    );
}
