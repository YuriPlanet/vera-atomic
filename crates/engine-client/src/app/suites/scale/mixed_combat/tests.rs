// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn observer_does_not_change_mixed_battle_hashes() {
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    let plain = battlefield(layout, false, None, None).unwrap();
    let observed = battlefield(layout, true, None, None).unwrap();
    assert_eq!(plain.hashes, observed.hashes);
    assert!(plain.phases.samples.is_empty());
    assert!(!observed.phases.samples.is_empty());
    assert!(observed.phases.weapon_candidates > 0);
    assert!(observed.phases.weapon_budget_units > 0);
    assert!(observed.phases.production_due > 0);
    assert!(observed.phases.production_charge_due > 0);
    assert!(observed.phases.ability_due > 0);
    assert!(observed.phases.ability_charge_due > 0);
}

#[test]
fn dense_movers_advance_in_the_same_ini_battlefield() {
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 130,
        air: 100,
        reserve: 33,
        frames: 500,
    };
    let result = battlefield(layout, false, None, None).unwrap();
    assert!(result.ground_moved >= layout.houses);
    assert!(result.air_moved >= layout.houses);
}

#[test]
fn fog_mixed_battle_is_equal_across_pathfinding_worker_counts() {
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    let single = battlefield(layout, false, None, Some(1)).unwrap();
    let parallel = battlefield(layout, false, None, Some(4)).unwrap();
    assert_eq!(single.hashes, parallel.hashes);
    assert!(single.path_requests > 0 && parallel.path_requests > 0);
    assert_eq!(single.parallel_batches, 0);
    assert!(parallel.parallel_batches > 0);
    assert_eq!(single.fog_movers_observed, layout.houses);
    assert_eq!(parallel.fog_movers_observed, layout.houses);
    assert_eq!(single.fog_reveals_expired, layout.houses);
    assert_eq!(parallel.fog_reveals_expired, layout.houses);
}

#[test]
fn fog_initial_reveals_fit_the_budget_for_all_32_houses() {
    let layout = Layout {
        houses: MAX_PLAYERS as usize,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    let result = battlefield(layout, false, None, Some(1)).unwrap();
    assert_eq!(result.fog_reveals_expired, layout.houses);
    assert_eq!(result.fog_movers_observed, layout.houses);
}
