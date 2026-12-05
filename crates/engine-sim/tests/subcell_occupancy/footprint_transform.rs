// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{Command, HouseId, ScopeTarget};

use super::common::{cell, setup_with, spawn};

#[test]
fn multicell_transform_replaces_the_entity_and_commits_the_exact_new_footprint() {
    let ini = include_str!("footprint_transform.ini");
    for (before, after, occupied, released) in [
        (
            "FootBeforeSame",
            "FootAfterSame",
            &[(6, 5), (7, 5), (6, 6), (7, 6)][..],
            &[][..],
        ),
        (
            "FootBeforePartial",
            "FootAfterPartial",
            &[(6, 5), (7, 5), (8, 5)][..],
            &[(6, 6), (7, 6)][..],
        ),
    ] {
        for ((x, y), should_spawn) in occupied
            .iter()
            .copied()
            .map(|at| (at, false))
            .chain(released.iter().copied().map(|at| (at, true)))
        {
            // A rejected trusted Spawn halts a sim, so every probe starts a new game.
            let (mut sim, symbols) = setup_with(ini, false);
            let old = spawn(&mut sim, &symbols, before, 0, cell(6, 5)).unwrap();
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(old),
                counter: symbols.counter("FootTransform").unwrap(),
                delta: 1,
            }])
            .unwrap();
            assert!(!sim.is_alive(old), "{before}: old generation still alive");
            let replacement = sim
                .entities()
                .find(|&id| sim.template(id) == symbols.template(after))
                .expect("transform did not create the replacement");
            assert_ne!(replacement, old, "transform reused the old live handle");
            assert_eq!(sim.owner(replacement), Some(HouseId(0)));
            assert_eq!(sim.position(replacement).unwrap().cell_floor(), cell(6, 5));
            let new_entity = spawn(&mut sim, &symbols, "Five", 0, cell(x, y));
            assert_eq!(
                new_entity.is_some(),
                should_spawn,
                "{after}: unexpected occupancy at ({x},{y})"
            );
            if let Some(id) = new_entity {
                assert_eq!(sim.ground_subcell(id).unwrap().0, cell(x, y));
            }
            assert!(!sim.is_alive(old));
            assert!(sim.is_alive(replacement));
        }
    }
}
