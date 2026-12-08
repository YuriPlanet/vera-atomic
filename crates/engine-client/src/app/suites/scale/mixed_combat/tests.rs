// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn supplied_battlefield_rules_match_the_original_profile() {
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    for fog in [false, true] {
        let workers = fog.then_some(1);
        let baseline = battlefield(layout, false, None, workers, None, false).unwrap();
        let profile = if fog { "fog-1" } else { "mixed-combat-off" };
        let packed =
            super::super::export_profile_rules(profile, engine_schema::vrules::StripMode::Bindings)
                .unwrap();
        let restored = engine_schema::vrules::read_runtime_rules(&packed).unwrap();
        let supplied =
            battlefield_with_rules(layout, false, None, workers, None, false, Some(restored))
                .unwrap();
        assert_eq!(baseline.rules_hash, supplied.rules_hash);
        assert_eq!(baseline.map_hash, supplied.map_hash);
        assert_eq!(baseline.hashes, supplied.hashes);
    }
}

#[test]
fn battlefield_reports_missing_external_binding() {
    let compiled = compiled_rules(false).unwrap();
    let packed = engine_schema::vrules::export_runtime_rules(
        &compiled,
        engine_schema::vrules::StripMode::All,
    )
    .unwrap();
    let stripped = engine_schema::vrules::read_runtime_rules(&packed).unwrap();
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    let error = battlefield_with_rules(layout, false, None, None, None, false, Some(stripped))
        .err()
        .expect("scale profiles require external bindings");
    assert!(
        error.to_string().contains("missing template Factory"),
        "{error}"
    );
}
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
    let plain = battlefield(layout, false, None, None, None, false).unwrap();
    let observed = battlefield(layout, true, None, None, None, false).unwrap();
    assert_eq!(plain.hashes, observed.hashes);
    for result in [&plain, &observed] {
        assert!(result.instant_shots > 0);
        assert!(result.charged_shots > 0);
        assert!(result.damage > 0);
        assert_eq!(result.products, layout.houses);
        assert_eq!(result.research_completed, layout.houses as i64);
        assert_eq!(result.casts_completed, layout.houses as i64);
        assert_eq!(result.spent, 15 * layout.houses as i64);
    }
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
    let result = battlefield(layout, false, None, None, None, false).unwrap();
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
    let single = battlefield(layout, false, None, Some(1), None, false).unwrap();
    let parallel = battlefield(layout, false, None, Some(4), None, false).unwrap();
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
    let result = battlefield(layout, false, None, Some(1), None, false).unwrap();
    assert_eq!(result.fog_reveals_expired, layout.houses);
    assert_eq!(result.fog_movers_observed, layout.houses);
}

#[test]
fn matrix_profiles_match_for_each_worker_and_observer() {
    let layout = Layout {
        houses: 2,
        fighters: 3,
        ground: 4,
        air: 4,
        reserve: 2,
        frames: 120,
    };
    for fog in [false, true] {
        let mut reference = None;
        for workers in [1, 4, 8] {
            for observed in [false, true] {
                let result = battlefield(
                    layout,
                    observed,
                    None,
                    fog.then_some(workers),
                    Some(workers),
                    false,
                )
                .unwrap();
                if let Some(hashes) = &reference {
                    assert_eq!(&result.hashes, hashes);
                } else {
                    reference = Some(result.hashes);
                }
                assert!(result.path_requests > 0 && result.search_batches > 0);
                assert_eq!(result.parallel_batches > 0, workers > 1);
                if observed {
                    if workers == 1 {
                        assert_eq!(result.phases.weapon_selection_parallel_batches, 0);
                        assert_eq!(result.phases.weapon_selection_parallel_shooters, 0);
                        assert_eq!(result.phases.weapon_selection_peak_workers, 0);
                    } else {
                        assert!(result.phases.weapon_selection_parallel_batches > 0);
                        assert!(result.phases.weapon_selection_parallel_shooters > 0);
                        assert_eq!(result.phases.weapon_selection_peak_workers, workers as u64);
                    }
                    assert!(
                        result
                            .phases
                            .samples
                            .iter()
                            .all(|(_, times)| times.len() == layout.frames)
                    );
                    assert!(
                        result
                            .phases
                            .fog_samples
                            .iter()
                            .all(|samples| samples.len() == layout.frames)
                    );
                    if fog {
                        assert!(
                            result.phases.fog_counts[1] > 0,
                            "moving sight probes should run"
                        );
                    } else {
                        assert_eq!(result.phases.fog_counts, [0; 3]);
                    }
                }
            }
        }
        for workers in [4, 8] {
            let serial = battlefield(
                layout,
                true,
                None,
                fog.then_some(workers),
                Some(workers),
                true,
            )
            .unwrap();
            assert_eq!(&serial.hashes, reference.as_ref().unwrap());
            assert!(serial.path_requests > 0 && serial.parallel_batches > 0);
            assert_eq!(serial.phases.weapon_selection_parallel_batches, 0);
            assert_eq!(serial.phases.weapon_selection_parallel_shooters, 0);
            assert_eq!(serial.phases.weapon_selection_peak_workers, 0);
        }
    }
}
