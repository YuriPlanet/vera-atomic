// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

#[test]
fn folds_a_shorter_prefix_when_the_full_fold_is_blocked() {
    let mut path = VecDeque::from([
        cell(1, 0),
        cell(2, 0),
        cell(3, 0),
        cell(3, 1),
        cell(3, 2),
        cell(3, 3),
    ]);
    smooth_corners(
        cell(0, 0),
        &mut path,
        &mut 100,
        (1000, 1004, 0),
        &mut |_, to| (to != cell(2, 2)).then_some(0),
    );
    assert_eq!(
        path,
        VecDeque::from([cell(1, 0), cell(2, 1), cell(3, 2), cell(3, 3)])
    );
}

#[test]
fn octile_groups_diagonal_and_cardinal_steps() {
    let mut path = VecDeque::from([
        cell(1, 1),
        cell(2, 1),
        cell(3, 2),
        cell(4, 2),
        cell(5, 3),
        cell(6, 3),
    ]);
    smooth_path(
        cell(0, 0),
        PathSmoothing::Octile,
        &mut 100,
        (1000, 1004, 0),
        |_, _| Some(0),
        &mut path,
    );
    assert_eq!(
        path,
        VecDeque::from([
            cell(1, 1),
            cell(2, 2),
            cell(3, 3),
            cell(4, 3),
            cell(5, 3),
            cell(6, 3),
        ])
    );
}

#[test]
fn direct_ray_takes_longest_clear_prefix() {
    let mut path = VecDeque::from([cell(0, 1), cell(1, 1), cell(2, 1), cell(3, 1)]);
    smooth_path(
        cell(0, 0),
        PathSmoothing::DirectRay,
        &mut 100,
        (1000, 1004, 0),
        |from, to| ((from, to) != (cell(1, 0), cell(2, 1))).then_some(0),
        &mut path,
    );
    assert_eq!(path, VecDeque::from([cell(2, 1), cell(3, 1)]));
}

#[test]
fn diagonal_right_angles_fold_to_two_cardinal_steps() {
    for (a, b) in [
        ((1, 1), (1, -1)),
        ((1, -1), (-1, -1)),
        ((-1, -1), (-1, 1)),
        ((-1, 1), (1, 1)),
    ] {
        let start = cell(0, 0);
        let first = cell(a.0, a.1);
        let end = cell(a.0 + b.0, a.1 + b.1);
        let middle = cell((a.0 + b.0).signum(), (a.1 + b.1).signum());
        let mut path = VecDeque::from([first, end]);
        smooth_corners(start, &mut path, &mut 32, (1000, 1004, 0), &mut |_, _| {
            Some(0)
        });
        assert_eq!(path, VecDeque::from([middle, end]));
        let mut blocked = VecDeque::from([first, end]);
        smooth_corners(
            start,
            &mut blocked,
            &mut 32,
            (1000, 1004, 0),
            &mut |_, to| (to != middle).then_some(0),
        );
        assert_eq!(blocked, VecDeque::from([first, end]));
    }
}

#[test]
fn corner_fold_refuses_a_more_expensive_extra_turn() {
    let original = VecDeque::from([
        cell(1, 0),
        cell(2, 0),
        cell(3, 0),
        cell(3, 1),
        cell(3, 2),
        cell(3, 3),
    ]);
    let mut path = original.clone();
    smooth_corners(
        cell(0, 0),
        &mut path,
        &mut 100,
        (1000, 1004, 10_000),
        &mut |_, to| (to != cell(2, 2)).then_some(0),
    );
    assert_eq!(path, original);
}

#[test]
fn corner_accepts_only_an_affordable_moving_ally_surcharge() {
    let start = cell(0, 0);
    let original = VecDeque::from([cell(1, 0), cell(1, 1)]);
    for (extra, expected) in [(500, VecDeque::from([cell(1, 1)])), (997, original.clone())] {
        let mut path = original.clone();
        smooth_corners(start, &mut path, &mut 32, (1000, 1004, 0), &mut |_, _| {
            Some(extra)
        });
        assert_eq!(path, expected);
    }
}

#[test]
fn reconnects_nonmonotone_detours_without_crossing_blocked_cells() {
    for original in [
        VecDeque::from([
            cell(0, 1),
            cell(1, 1),
            cell(2, 1),
            cell(3, 1),
            cell(4, 1),
            cell(4, 0),
        ]),
        VecDeque::from([
            cell(1, 0),
            cell(1, 1),
            cell(2, 1),
            cell(2, 0),
            cell(3, 0),
            cell(4, 0),
        ]),
    ] {
        let mut path = original.clone();
        reconnect_detours(
            cell(0, 0),
            &mut path,
            &mut 200,
            (1000, 1004, 0),
            &mut |_, _| Some(0),
        );
        assert_eq!(
            path,
            VecDeque::from([cell(1, 0), cell(2, 0), cell(3, 0), cell(4, 0)])
        );
        let mut blocked = original.clone();
        reconnect_detours(
            cell(0, 0),
            &mut blocked,
            &mut 200,
            (1000, 1004, 0),
            &mut |_, to| (to != cell(2, 0)).then_some(0),
        );
        assert!(!blocked.iter().any(|p| *p == cell(2, 0)) || original.contains(&cell(2, 0)));
        assert_eq!(blocked.back(), original.back());
    }
}

#[test]
fn detour_surcharge_must_fit_the_saved_cost() {
    let start = cell(0, 0);
    let original = VecDeque::from([
        cell(0, 1),
        cell(1, 1),
        cell(2, 1),
        cell(3, 1),
        cell(4, 1),
        cell(4, 0),
    ]);
    let mut affordable = original.clone();
    reconnect_detours(
        start,
        &mut affordable,
        &mut 500,
        (1000, 1004, 0),
        &mut |_, to| Some(if to == cell(2, 0) { 1999 } else { 0 }),
    );
    assert_eq!(
        affordable,
        VecDeque::from([cell(1, 0), cell(2, 0), cell(3, 0), cell(4, 0)])
    );
    let mut too_costly = original.clone();
    reconnect_detours(
        start,
        &mut too_costly,
        &mut 500,
        (1000, 1004, 0),
        &mut |_, to| Some(if to == cell(2, 0) { 2001 } else { 0 }),
    );
    assert!(!too_costly.contains(&cell(2, 0)));
    assert_eq!(too_costly.back(), original.back());
}

#[test]
fn exhausted_budget_keeps_unprocessed_suffix() {
    let mut path: VecDeque<_> = (1..512).map(|x| cell(x, 0)).collect();
    let original = path.clone();
    for mode in [PathSmoothing::Octile, PathSmoothing::DirectRay] {
        let mut budget = 24;
        smooth_path(
            cell(0, 0),
            mode,
            &mut budget,
            (1000, 1004, 0),
            |_, _| Some(0),
            &mut path,
        );
        assert_eq!(budget, 0);
        assert_eq!(path, original);
    }
}

#[test]
fn reconnect_budget_never_commits_an_incomplete_candidate() {
    let start = cell(0, 0);
    let original = VecDeque::from([
        cell(0, 1),
        cell(1, 1),
        cell(2, 1),
        cell(3, 1),
        cell(4, 1),
        cell(4, 0),
    ]);
    for limit in 0..80 {
        let mut path = original.clone();
        let mut remaining = limit;
        reconnect_detours(
            start,
            &mut path,
            &mut remaining,
            (1000, 1004, 0),
            &mut |_, _| Some(0),
        );
        assert!(remaining <= limit);
        assert!(path.len() <= original.len());
        assert_eq!(path.back(), original.back());
        let mut previous = start;
        for &next in &path {
            assert!(next.x.abs_diff(previous.x) <= 1 && next.y.abs_diff(previous.y) <= 1);
            assert_ne!(next, previous);
            previous = next;
        }
    }
}

#[test]
fn long_monotone_route_keeps_work_for_straight_optimization() {
    let start = cell(0, 0);
    let mut path = VecDeque::new();
    let mut point = start;
    for _ in 0..60 {
        point = cell(point.x + 1, point.y);
        path.push_back(point);
        point = cell(point.x + 1, point.y + 1);
        path.push_back(point);
    }
    let mut remaining = 4096;
    optimize_straight_segments(
        start,
        &mut path,
        &mut remaining,
        (1000, 1004, 0),
        &mut |_, _| Some(0),
    );
    assert_eq!(path.len(), 120);
    assert_eq!(path[59], cell(60, 60));
    assert_eq!(path.back(), Some(&cell(120, 60)));
    assert!(remaining > 0);
}

#[test]
fn early_detour_is_reconnected_before_a_very_long_tail() {
    let start = cell(0, 0);
    let mut path = VecDeque::from([
        cell(0, 1),
        cell(1, 1),
        cell(2, 1),
        cell(3, 1),
        cell(4, 1),
        cell(4, 0),
    ]);
    path.extend((5..=5000).map(|x| cell(x, 0)));
    let original_len = path.len();
    let mut remaining = 4096;
    reconnect_detours(
        start,
        &mut path,
        &mut remaining,
        (1000, 1004, 0),
        &mut |_, _| Some(0),
    );
    assert_eq!(path.front(), Some(&cell(1, 0)));
    assert!(path.len() < original_len);
    assert_eq!(path.back(), Some(&cell(5000, 0)));
    assert!(
        remaining >= 2048,
        "ordinary finishing must retain its share"
    );
}
