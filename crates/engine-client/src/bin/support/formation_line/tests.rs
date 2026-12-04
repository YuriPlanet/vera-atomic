// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::CellCoord;
use engine_render_proto::Handle;
use std::collections::BTreeSet;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

#[test]
fn line_follows_bends_and_short_drag_stays_a_click() {
    let mut line = FormationPath::new([0.0, 0.0], false);
    line.push([100.0, 0.0]);
    line.push([100.0, 100.0]);
    assert!(line.is_order());
    assert_eq!(
        line.points(5),
        [
            [0.0, 0.0],
            [50.0, 0.0],
            [100.0, 0.0],
            [100.0, 50.0],
            [100.0, 100.0]
        ]
    );
    assert_eq!(line.points(1), [[100.0, 100.0]]);
    let mut short = FormationPath::new([0.0, 0.0], false);
    short.push([10.0, 0.0]);
    assert!(!short.is_order());
    assert!(FormationPath::new([0.0, 0.0], true).is_order());
}

#[test]
fn block_uses_eight_orientations_and_places_short_last_row_centrally() {
    for (end, first_step) in [
        ([120.0, 0.0], [60.0, 0.0]),
        ([-120.0, 0.0], [-60.0, 0.0]),
        ([0.0, 60.0], [0.0, 30.0]),
        ([0.0, -60.0], [0.0, -30.0]),
        ([60.0, 30.0], [30.0, 15.0]),
        ([60.0, -30.0], [30.0, -15.0]),
        ([-60.0, 30.0], [-30.0, 15.0]),
        ([-60.0, -30.0], [-30.0, -15.0]),
    ] {
        let mut path = FormationPath::new([0.0, 0.0], true);
        path.push(end);
        let points = path.points(8);
        assert_eq!(points.len(), 8);
        assert_eq!(points[0], [0.0, 0.0]);
        assert_eq!(points[1], first_step);
    }
    let mut path = FormationPath::new([0.0, 0.0], true);
    path.push([120.0, 60.0]);
    assert_eq!(path.points(6)[5], [30.0, 45.0]);
}

#[test]
fn invalid_coordinates_and_unbounded_input_fail_closed() {
    assert!(
        FormationPath::new([f32::NAN, 0.0], true)
            .points(2)
            .is_empty()
    );
    let mut path = FormationPath::new([0.0, 0.0], false);
    path.push([f32::INFINITY, 0.0]);
    assert!(!path.is_order());
    for i in 1..=MAX_NODES + 50 {
        path.push([i as f32 * 4.0, 0.0]);
    }
    assert_eq!(path.nodes.len(), MAX_NODES);
    assert_eq!(path.points(1), [[(MAX_NODES + 50) as f32 * 4.0, 0.0]]);
    assert!(path.points(MAX_MEMBERS + 1).is_empty());
    let mut extreme = FormationPath::new([f32::MAX, f32::MAX], true);
    extreme.push([-f32::MAX, -f32::MAX]);
    assert!(extreme.points(3).iter().flatten().all(|n| n.is_finite()));
}

#[test]
fn placement_repairs_duplicate_and_blocked_seeds_or_rejects_all() {
    let seeds = [cell(0, 0); 5];
    let result = unique_cells(&seeds, 5, (cell(-1, -1), cell(1, 1)), |c| c != cell(0, 0)).unwrap();
    assert_eq!(result.len(), 5);
    assert_eq!(result.iter().copied().collect::<BTreeSet<_>>().len(), 5);
    assert!(!result.contains(&cell(0, 0)));
    assert!(unique_cells(&seeds, 5, (cell(0, 0), cell(1, 1)), |_| true).is_none());
    assert_eq!(
        unique_cells(
            &[cell(i32::MAX, i32::MIN)],
            1,
            (cell(-1, -1), cell(1, 1)),
            |_| true
        ),
        Some(vec![cell(1, -1)])
    );
    assert_eq!(
        unique_cells(&[], 0, (cell(0, 0), cell(0, 0)), |_| true),
        Some(Vec::new())
    );
}

#[test]
fn replacement_preserves_other_units_original_slots() {
    let seeds = [cell(0, 0), cell(1, 0), cell(2, 0)];
    let result = unique_cells(&seeds, 3, (cell(0, 0), cell(3, 2)), |p| p != cell(1, 0)).unwrap();
    assert_eq!(result[0], seeds[0]);
    assert_eq!(result[2], seeds[2]);
    assert_ne!(result[1], seeds[1]);
    assert_eq!(result.iter().copied().collect::<BTreeSet<_>>().len(), 3);
    let duplicate = [cell(0, 0), cell(0, 0), cell(2, 0)];
    let result = unique_cells(&duplicate, 3, (cell(0, 0), cell(3, 2)), |_| true).unwrap();
    assert_eq!(result[0], duplicate[0]);
    assert_eq!(result[2], duplicate[2]);
    assert_eq!(result.iter().copied().collect::<BTreeSet<_>>().len(), 3);
}

fn cost(a: CellCoord, b: CellCoord) -> u64 {
    let dx = (i64::from(a.x) - i64::from(b.x)).unsigned_abs();
    let dy = (i64::from(a.y) - i64::from(b.y)).unsigned_abs();
    10 * dx.max(dy) + 4 * dx.min(dy)
}

fn brute(units: &[(Handle, CellCoord)], cells: &mut [CellCoord], start: usize) -> u64 {
    if start == cells.len() {
        return units
            .iter()
            .zip(cells.iter())
            .map(|(unit, &cell)| cost(unit.1, cell))
            .sum();
    }
    let mut best = u64::MAX;
    for i in start..cells.len() {
        cells.swap(start, i);
        best = best.min(brute(units, cells, start + 1));
        cells.swap(start, i);
    }
    best
}

#[test]
fn each_small_piece_is_true_minimum_octile_cost() {
    let units = [
        (Handle(4), cell(-4, 3)),
        (Handle(2), cell(1, 8)),
        (Handle(7), cell(9, -2)),
        (Handle(1), cell(3, 2)),
        (Handle(5), cell(2, -5)),
    ];
    let targets = [cell(-5, -2), cell(8, 3), cell(3, 9), cell(2, 0), cell(0, 1)];
    let result = assign(&units, &targets).unwrap();
    let sum: u64 = result
        .iter()
        .map(|&(id, target)| cost(units.iter().find(|u| u.0 == id).unwrap().1, target))
        .sum();
    assert_eq!(sum, brute(&units, &mut targets.clone(), 0));
    assert!(result.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert!(assign(&[units[0], units[0]], &targets[..2]).is_none());
    assert!(assign(&units[..2], &[targets[0], targets[0]]).is_none());
}

#[test]
fn matching_is_unique_for_128_129_and_twenty_thousand() {
    for count in [128, 129, MAX_MEMBERS] {
        let seeds = vec![cell(0, 0); count];
        let mut checks = 0;
        let targets = unique_cells(&seeds, count, (cell(0, 0), cell(511, 511)), |_| {
            checks += 1;
            true
        })
        .unwrap();
        assert_eq!(checks, count);
        let units: Vec<_> = targets
            .iter()
            .enumerate()
            .map(|(i, &target)| (Handle((count - i) as u64), target))
            .collect();
        let assigned = assign(&units, &targets).unwrap();
        assert_eq!(assigned.len(), count);
        assert_eq!(
            assigned.iter().map(|x| x.0).collect::<BTreeSet<_>>().len(),
            count
        );
        assert_eq!(
            assigned.iter().map(|x| x.1).collect::<BTreeSet<_>>().len(),
            count
        );
        assert!(assigned.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }
}

#[test]
fn assignment_handles_opposite_coordinate_extremes() {
    let a = cell(i32::MIN, i32::MIN);
    let b = cell(i32::MAX, i32::MAX);
    let result = assign(&[(Handle(2), a), (Handle(1), b)], &[b, a]).unwrap();
    assert_eq!(result, [(Handle(1), b), (Handle(2), a)]);
}
