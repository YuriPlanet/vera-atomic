// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
const FOE: HouseId = HouseId(1);
const VIRUS_WINDUP: usize = 5;

fn commit_first_shot(m: &mut Match, symbols: &Symbols, target: &str) {
    let victim = unit(&m.sims[0], symbols, target);
    // Trigger from first contact. A different firing stage must not shorten
    // the time from death to the first cloud, drift or dissipation.
    assert_eq!(m.frame, 1);
    m.until(VIRUS_WINDUP);
    assert!(m.sims[0].is_alive(victim));
    for kind in ["Gas_SporeSeed", "Gas_Spore"] {
        assert!(find(&m.sims[0], symbols, kind).is_empty());
    }
    m.step(&[]);
    assert!(!m.sims[0].is_alive(victim));
}

fn game() -> (Match, Symbols) {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    for (sim, n) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(n));
        sim.set_presentation_enabled(n != 1);
    }
    (m, s)
}

#[test]
fn gas_death_tracks_separate_physical_carriers_and_contact_with_or_without_fx() {
    let (mut m, s) = game();
    m.step(&[
        spawn(&s, FOE, "VIRUS", 10, 8),
        spawn(&s, PLAYER, "ENGINEER", 10, 12),
    ]);
    commit_first_shot(&mut m, &s, "ENGINEER");
    assert!(find(&m.sims[0], &s, "ENGINEER").is_empty());
    let seed = unit(&m.sims[0], &s, "Gas_SporeSeed");
    let shooter = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("VIRUS"))
        .unwrap();
    m.step(&[
        Command::Despawn { entity: shooter },
        spawn(&s, PLAYER, "VIRUS", 10, 12),
        spawn(&s, PLAYER, "ENGINEER", 10, 12),
        spawn(&s, PLAYER, "ENGINEER", 11, 12),
    ]);
    let vulnerable = unit(&m.sims[0], &s, "ENGINEER");
    let adjacent = find(&m.sims[0], &s, "ENGINEER")[1];
    let immune = unit(&m.sims[0], &s, "VIRUS");
    let hp =
        |game: &Match| [vulnerable, adjacent, immune].map(|e| game.sims[0].health(e).unwrap().0);
    let full = hp(&m);
    m.until(VIRUS_WINDUP + 17);
    assert!(find(&m.sims[0], &s, "Gas_Spore").is_empty());
    assert_eq!(find(&m.sims[0], &s, "Gas_SporeSeed"), [seed]);
    m.step(&[]);
    let clouds = find(&m.sims[0], &s, "Gas_Spore");
    assert_eq!(clouds.len(), 3);
    assert!(find(&m.sims[0], &s, "Gas_SporeSeed").is_empty());
    m.until(VIRUS_WINDUP + 47);
    assert_eq!(hp(&m), full);
    m.step(&[]);
    assert_eq!(
        hp(&m),
        [full[0] - 15, full[1], full[2]],
        "{:?}",
        m.sims[0].diagnostics()
    );
    m.until(VIRUS_WINDUP + 74);
    assert!(
        clouds
            .iter()
            .any(|&e| m.sims[0].position(e) != m.sims[0].position(clouds[0]))
    );
    m.step(&[
        Command::Despawn { entity: vulnerable },
        Command::Despawn { entity: adjacent },
    ]);
    m.until(VIRUS_WINDUP + 1017);
    assert_eq!(find(&m.sims[0], &s, "Gas_Spore"), clouds);
    let mut births = std::collections::BTreeMap::new();
    let mut expires = Vec::new();
    while m.frame < VIRUS_WINDUP + 2118 {
        m.step(&[]);
        let live = find(&m.sims[0], &s, "Gas_SporeTail");
        for &t in &live {
            births.entry(t).or_insert(m.frame);
        }
        births.retain(|id, born| {
            if live.contains(id) {
                return true;
            }
            expires.push((*born, m.frame - *born));
            false
        });
    }
    assert_eq!(expires.len(), 3);
    for (start, duration) in expires {
        assert!((1018..=2017).contains(&(start - VIRUS_WINDUP)));
        assert!((50..=99).contains(&duration));
    }
    assert!(m.sims[0].diagnostics().is_empty());
}
#[test]
fn nonhuman_poison_death_is_immediate_and_single() {
    let (mut m, s) = game();
    m.step(&[
        spawn(&s, FOE, "VIRUS", 10, 8),
        spawn(&s, PLAYER, "ADOG", 10, 12),
    ]);
    commit_first_shot(&mut m, &s, "ADOG");
    assert!(find(&m.sims[0], &s, "ADOG").is_empty());
    assert!(find(&m.sims[0], &s, "Gas_SporeSeed").is_empty());
    let cloud = unit(&m.sims[0], &s, "Gas_Spore");
    m.until(VIRUS_WINDUP + 31);
    assert_eq!(find(&m.sims[0], &s, "Gas_Spore"), [cloud]);
}
#[test]
fn support_samples_only_the_occupied_cell_on_the_current_side_of_the_deck() {
    let paths = overlays::compile_scenario(IniLayer {
        name: "bridge-watch.ini",
        text: include_str!("../../../scenarios/skirmish-pack/testing/bridge-watch.ini"),
    });
    let s = paths[0].symbols.clone();
    for surface_id in [0, 7] {
        let mut m = Match {
            sims: paths.clone().map(new_match),
            frame: 0,
        };
        let engineer = |surface_id| {
            let Command::Spawn {
                house,
                position,
                template,
            } = spawn(&s, PLAYER, "ENGINEER", 24, 6)
            else {
                unreachable!()
            };
            Command::SpawnOnSurface {
                house,
                position,
                template,
                surface_id,
            }
        };
        m.step(&[spawn(&s, FOE, "VIRUS", 24, 10), engineer(surface_id)]);
        commit_first_shot(&mut m, &s, "ENGINEER");
        assert_eq!(find(&m.sims[0], &s, "Gas_SporeSeed").len(), 1);
        let gun = m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template("VIRUS"))
            .unwrap();
        m.step(&[Command::Despawn { entity: gun }, engineer(0), engineer(7)]);
        let entities = find(&m.sims[0], &s, "ENGINEER");
        assert_eq!(entities.len(), 2);
        let hp = |m: &Match, e| m.sims[0].health(e).unwrap().0;
        let initial = hp(&m, entities[0]);
        if surface_id == 7 {
            let deck = entities
                .iter()
                .copied()
                .find(|&e| m.sims[0].spatial_pose(e).unwrap().surface_id == 7)
                .unwrap();
            m.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(deck),
                counter: s.counter("Rank_Fear").unwrap(),
                delta: 125,
            }]);
        }
        m.until(VIRUS_WINDUP + 48);
        for e in entities {
            let same = m.sims[0].spatial_pose(e).unwrap().surface_id == surface_id;
            assert_eq!(
                hp(&m, e),
                if !same {
                    initial
                } else if surface_id == 7 {
                    initial - 45
                } else {
                    initial - 15
                },
                "seed on {surface_id}; same {same}; {:?}",
                m.sims[0].diagnostics()
            );
        }
    }
}
