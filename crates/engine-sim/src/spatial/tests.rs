// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_math::SimFixed;

fn map() -> StaticMap {
    StaticMap::from_cells(
        (-8..16)
            .flat_map(|y| {
                (-8..16).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_int(x),
        y: SimFixed::from_int(y),
    }
}

fn pose(position: Position) -> SpatialPose {
    SpatialPose {
        position,
        z: SimFixed::from_int(0),
        layer: Layer::Ground,
        surface_id: 0,
    }
}

fn handle(slot: u32, generation: u32) -> SlotHandle {
    SlotHandle { slot, generation }
}

#[test]
fn cell_results_are_sorted_and_budget_failure_exposes_no_partial_results() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let cell = CellCoord { x: 0, y: 0 };
    let mut matches = vec![handle(99, 0)];
    index.insert(handle(2, 0), pos(0, 0), Membership::Ground);
    index.ground_in_cell(cell, &mut 2, &mut matches).unwrap();
    assert_eq!(matches, [handle(2, 0)]);
    index.insert(handle(0, 1), pos(0, 0), Membership::Ground);
    index.insert(handle(1, 3), pos(0, 0), Membership::Ground);
    index.ground_in_cell(cell, &mut 4, &mut matches).unwrap();
    assert_eq!(matches, [handle(0, 1), handle(1, 3), handle(2, 0)]);
    assert!(index.ground_in_cell(cell, &mut 3, &mut matches).is_err());
    assert!(matches.is_empty());
    index.remove(handle(1, 3), pos(0, 0), Membership::Ground);
    index.ground_in_cell(cell, &mut 3, &mut matches).unwrap();
    assert_eq!(matches, [handle(0, 1), handle(2, 0)]);
}

#[test]
fn circle_and_square_include_exact_edges_but_differ_at_diagonals() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let positions = [pos(-3, -4), pos(0, -4), pos(0, -3), pos(-8, -8)];
    for (slot, &position) in positions.iter().enumerate() {
        index.insert(
            handle(slot as u32, 0),
            position,
            Membership::GroundWithVitality,
        );
    }
    let area = SearchArea::new(pos(-3, -4), 3_i64 << 32).unwrap();
    let square = index
        .ground_in_square(area, |h| Some(pose(positions[h.slot as usize])), &mut 100)
        .unwrap();
    assert_eq!(
        square.iter().map(|(h, _)| h.slot).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    let mut circular = Vec::new();
    index
        .visit_vitality(
            area,
            |slot| Some((handle(slot, 0), pose(positions[slot as usize]))),
            &mut 100,
            |entity, _, _, _| {
                circular.push(entity.slot);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(circular, [0, 1]);
    // A 3-4-5 diagonal lies exactly on the circular boundary; one bit beyond does not.
    let diagonal = SearchArea::new(pos(-3, -4), 5_i64 << 32).unwrap();
    assert!(diagonal.circular_distance_squared(pos(0, 0)).is_some());
    let outside = Position {
        x: SimFixed::from_bits(1),
        y: SimFixed::from_int(0),
    };
    assert!(diagonal.circular_distance_squared(outside).is_none());
    assert!(SearchArea::new(pos(0, 0), -1).is_err());
}

#[test]
fn clipping_charges_only_intersecting_cells_and_handles_negative_coordinates() {
    let map = map();
    let index = SpatialIndex::new(Some(&map));
    let area = SearchArea::new(pos(-8, -8), 2_i64 << 32).unwrap();
    let mut budget = 9;
    assert!(
        index
            .ground_in_square(area, |_| None, &mut budget)
            .unwrap()
            .is_empty()
    );
    assert_eq!(budget, 0);
    let outside = SearchArea::new(pos(-20, -20), 1_i64 << 32).unwrap();
    let mut budget = 0;
    assert!(
        index
            .ground_in_square(outside, |_| None, &mut budget)
            .unwrap()
            .is_empty()
    );
    index
        .visit_vitality(
            outside,
            |_| unreachable!(),
            &mut budget,
            |_, _, _, _| unreachable!(),
        )
        .unwrap();
}

#[test]
fn movement_and_generation_reuse_update_only_committed_occupancy() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let old = handle(0, 1);
    let new = handle(0, 2);
    let mut positions = [pos(-7, -7)];
    index.insert(old, positions[0], Membership::GroundWithVitality);
    let mut occupants = Vec::new();
    for next in [pos(-6, -7), pos(1, -7)] {
        let prior = positions[0];
        index.moved(old, prior, next, Membership::GroundWithVitality);
        positions[0] = next;
        index
            .ground_in_cell(prior.cell_floor(), &mut 4, &mut occupants)
            .unwrap();
        assert!(occupants.is_empty());
        index
            .ground_in_cell(next.cell_floor(), &mut 4, &mut occupants)
            .unwrap();
        assert_eq!(occupants, [old]);
        let area = SearchArea::new(next, 0).unwrap();
        let mut found = Vec::new();
        index
            .visit_vitality(
                area,
                |_| Some((old, pose(positions[0]))),
                &mut 4,
                |entity, _, _, _| {
                    found.push(entity.slot);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(found, [0]);
    }
    index.remove(old, positions[0], Membership::GroundWithVitality);
    positions[0] = pos(9, 9);
    index.insert(new, positions[0], Membership::GroundWithVitality);
    index
        .ground_in_cell(pos(1, -7).cell_floor(), &mut 4, &mut occupants)
        .unwrap();
    assert!(occupants.is_empty());
    index
        .ground_in_cell(positions[0].cell_floor(), &mut 4, &mut occupants)
        .unwrap();
    assert_eq!(occupants, [new]);
    let mut old_chunk = Vec::new();
    index
        .visit_vitality(
            SearchArea::new(pos(1, -7), 0).unwrap(),
            |_| Some((new, pose(positions[0]))),
            &mut 1,
            |entity, _, _, _| {
                old_chunk.push(entity.slot);
                Ok(())
            },
        )
        .unwrap();
    assert!(old_chunk.is_empty());
}
