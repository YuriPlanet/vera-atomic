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
                            land_type: 0,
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
fn ground_pages_release_last_occupant_and_clip_candidate_work() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let first = handle(0, 1);
    let second = handle(1, 0);
    let far = handle(2, 0);
    let at = pos(0, 0);
    let outside = pos(7, 7);
    index.insert(first, at, Membership::Ground);
    index.insert(second, at, Membership::Ground);
    index.insert(far, outside, Membership::Ground);
    let (chunk, offset) = index.cell_index(at.cell_floor()).unwrap();
    assert_eq!(
        index.ground_heads[chunk]
            .as_ref()
            .unwrap()
            .occupied
            .count_ones(),
        2
    );
    index.remove(first, at, Membership::Ground);
    assert_ne!(
        index.ground_heads[chunk].as_ref().unwrap().occupied & (1 << offset),
        0
    );
    let area = SearchArea::new(at, 0).unwrap();
    let resolve = |slot| match slot {
        1 => Some((second, pose(at))),
        2 => panic!("outside clipped cells"),
        _ => None,
    };
    for shape in [
        engine_schema::SplashShape::Circle,
        engine_schema::SplashShape::Square,
    ] {
        assert_eq!(
            index
                .in_splash(area, shape, resolve, Layer::Ground, 0, &mut 2)
                .unwrap(),
            [(second, 0)]
        );
        assert!(
            index
                .in_splash(area, shape, resolve, Layer::Ground, 0, &mut 1)
                .is_err()
        );
        assert!(
            index
                .in_splash(
                    area,
                    shape,
                    |_| Some((handle(1, 7), pose(at))),
                    Layer::Ground,
                    0,
                    &mut 2
                )
                .unwrap()
                .is_empty()
        );
    }
    index.remove(second, at, Membership::Ground);
    assert_eq!(
        index.ground_heads[chunk]
            .as_ref()
            .unwrap()
            .occupied
            .count_ones(),
        1
    );
    index.remove(far, outside, Membership::Ground);
    assert!(index.ground_heads[chunk].is_none());
    index.insert(handle(0, 2), at, Membership::Ground);
    assert!(index.ground_heads[chunk].is_some());
}

#[test]
fn ground_moves_reuse_the_page_inside_a_chunk_and_release_it_on_exit() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let entity = handle(0, 1);
    let membership = Membership::ground(true);
    index.configure_tags(1, std::iter::once(engine_schema::TagId(0)));
    index.insert(entity, pos(0, 0), membership);
    index.update_tag(entity, pos(0, 0), engine_schema::TagId(0), false, true);
    for x in 1..=8 {
        index.moved(entity, pos(x - 1, 0), pos(x, 0), membership);
        assert_eq!(index.ground_page_allocations, if x < 8 { 1 } else { 2 });
        assert_eq!(index.ground_heads.iter().flatten().count(), 1);
    }
    let mut budget = 2;
    let mut occupants = Vec::new();
    index
        .ground_in_cell(CellCoord { x: 8, y: 0 }, &mut budget, &mut occupants)
        .unwrap();
    assert_eq!(occupants, [entity]);
    assert_eq!(budget, 0);
    println!(
        "spatial_edges=1 in_chunk_steps=7 ground_pages_live=1 ground_allocations={} ground_page_bytes={} exact_cell_work=2",
        index.ground_page_allocations,
        std::mem::size_of::<GroundPage>()
    );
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
    circular.sort_unstable();
    assert_eq!(circular, [0, 1]);
    // A 3-4-5 diagonal lies exactly on the circular boundary; one bit beyond does not.
    let diagonal = SearchArea::new(pos(-3, -4), 5_i64 << 32).unwrap();
    assert!(diagonal.circular_distance_squared(pos(0, 0)).is_some());
    assert_eq!(
        diagonal.splash_distance(pos(0, 0), engine_schema::SplashShape::Circle),
        Some(5_i64 << 32)
    );
    let outside = Position {
        x: SimFixed::from_bits(1),
        y: SimFixed::from_int(0),
    };
    assert!(diagonal.circular_distance_squared(outside).is_none());
    assert_eq!(
        diagonal.splash_distance(outside, engine_schema::SplashShape::Circle),
        None
    );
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
    assert_eq!(budget, 8);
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

#[test]
fn empty_square_charges_at_most_twenty_five_chunks() {
    let map = StaticMap::from_cells(
        (0..40)
            .flat_map(|y| {
                (0..40).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let index = SpatialIndex::new(Some(&map));
    let area = SearchArea::new(pos(16, 16), 16_i64 << 32).unwrap();
    let mut budget = 25;
    assert!(
        index
            .ground_in_square(area, |_| unreachable!(), &mut budget)
            .unwrap()
            .is_empty()
    );
    assert_eq!(budget, 0);
}

#[test]
fn tracked_tags_move_and_survive_reclassification_but_not_slot_reuse() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    index.configure_tags(
        2,
        [engine_schema::TagId(0), engine_schema::TagId(1)].into_iter(),
    );
    let first = handle(0, 1);
    index.insert(first, pos(-7, -7), Membership::Other);
    index.update_tag(first, pos(-7, -7), engine_schema::TagId(0), false, true);
    index.update_tag(first, pos(-7, -7), engine_schema::TagId(1), false, true);
    index.update_tag(first, pos(-7, -7), engine_schema::TagId(0), true, false);
    index.moved(first, pos(-7, -7), pos(1, -7), Membership::Other);
    index.remove(first, pos(1, -7), Membership::Other);
    index.insert(first, pos(1, -7), Membership::Ground);
    let mut found = Vec::new();
    index
        .visit_area(
            SearchArea::new(pos(1, -7), 0).unwrap(),
            Some(engine_schema::TagId(1)),
            |_| Some((first, pose(pos(1, -7)))),
            &mut 2,
            |entity, _, _, _| {
                found.push(entity);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(found, [first]);
    index.remove(first, pos(1, -7), Membership::Ground);
    index.clear_tags(first);
    let reused = handle(0, 2);
    index.insert(reused, pos(1, -7), Membership::Other);
    let mut budget = 1;
    index
        .visit_area(
            SearchArea::new(pos(1, -7), 0).unwrap(),
            Some(engine_schema::TagId(1)),
            |_| unreachable!(),
            &mut budget,
            |_, _, _, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(budget, 0);
}

#[test]
fn distinct_tags_do_not_consume_each_others_budget_across_move_and_reuse() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let desired = engine_schema::TagId(0);
    let other = engine_schema::TagId(1);
    let inactive = engine_schema::TagId(2);
    index.configure_tags(3, [desired, other].into_iter());
    let first = handle(0, 1);
    index.insert(first, pos(0, 0), Membership::Other);
    index.update_tag(first, pos(0, 0), desired, false, true);
    for slot in 1..=2048 {
        let entity = handle(slot, 0);
        index.insert(entity, pos(0, 0), Membership::Other);
        index.update_tag(entity, pos(0, 0), other, false, true);
        index.update_tag(entity, pos(0, 0), inactive, false, true);
    }
    let query = |index: &SpatialIndex, position, expected: Option<SlotHandle>| {
        let mut budget = if expected.is_some() { 2 } else { 1 };
        let mut found = Vec::new();
        index
            .visit_area(
                SearchArea::new(position, 0).unwrap(),
                Some(desired),
                |slot| {
                    assert_eq!(slot, first.slot);
                    Some((first, pose(position)))
                },
                &mut budget,
                |entity, _, _, _| {
                    found.push(entity);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(found, expected.into_iter().collect::<Vec<_>>());
        assert_eq!(budget, 0);
    };
    query(&index, pos(0, 0), Some(first));
    index.moved(first, pos(0, 0), pos(8, 0), Membership::Other);
    query(&index, pos(0, 0), None);
    query(&index, pos(8, 0), Some(first));
    index.remove(first, pos(8, 0), Membership::Other);
    index.clear_tags(first);
    let reused = handle(0, 2);
    index.insert(reused, pos(8, 0), Membership::Other);
    index.update_tag(reused, pos(8, 0), other, false, true);
    query(&index, pos(8, 0), None);
    let mut budget = 1;
    index
        .visit_area(
            SearchArea::new(pos(0, 0), 0).unwrap(),
            Some(inactive),
            |_| unreachable!(),
            &mut budget,
            |_, _, _, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(budget, 0);
}

#[test]
fn spherical_distance_respects_height_and_vitality_excludes_other_entities() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let entity = handle(0, 0);
    index.insert(entity, pos(0, 0), Membership::Other);
    let origin = pose(pos(0, 0));
    let sphere = SearchArea::world(origin, 2_i64 << 32, engine_schema::AreaShape::Sphere).unwrap();
    let elevated = SpatialPose {
        z: SimFixed::from_int(3),
        ..origin
    };
    assert!(sphere.distance_squared(elevated).is_none());
    let cylinder =
        SearchArea::world(origin, 2_i64 << 32, engine_schema::AreaShape::Cylinder).unwrap();
    assert!(cylinder.distance_squared(elevated).is_some());
    // This area straddles both x and y chunk boundaries: four empty chunks.
    let mut budget = 4;
    index
        .visit_area(
            cylinder,
            None,
            |_| unreachable!(),
            &mut budget,
            |_, _, _, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(budget, 0);
}

#[test]
fn splash_selects_layer_and_surface_including_entities_without_health() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let ground = handle(0, 0);
    let air = handle(1, 0);
    index.insert(ground, pos(0, 0), Membership::Ground);
    index.insert(air, pos(0, 0), Membership::Vitality);
    index.configure_tags(1, [engine_schema::TagId(0)].into_iter());
    for slot in 2..102 {
        let projectile = handle(slot, 0);
        index.insert(projectile, pos(0, 0), Membership::Other);
        index.update_tag(projectile, pos(0, 0), engine_schema::TagId(0), false, true);
    }
    let airborne = SpatialPose {
        layer: Layer::Air,
        surface_id: 7,
        ..pose(pos(0, 0))
    };
    let resolve = |slot| match slot {
        0 => Some((ground, pose(pos(0, 0)))),
        1 => Some((air, airborne)),
        _ => None,
    };
    let area = SearchArea::new(pos(0, 0), 0).unwrap();
    assert_eq!(
        index
            .in_splash(
                area,
                engine_schema::SplashShape::Square,
                resolve,
                Layer::Ground,
                0,
                &mut 2
            )
            .unwrap(),
        [(ground, 0)]
    );
    assert_eq!(
        index
            .in_splash(
                area,
                engine_schema::SplashShape::Square,
                resolve,
                Layer::Air,
                7,
                &mut 2
            )
            .unwrap(),
        [(air, 0)]
    );
    assert!(
        index
            .in_splash(
                area,
                engine_schema::SplashShape::Square,
                resolve,
                Layer::Air,
                0,
                &mut 2
            )
            .unwrap()
            .is_empty()
    );
    assert!(
        index
            .in_splash(
                area,
                engine_schema::SplashShape::Square,
                resolve,
                Layer::Air,
                7,
                &mut 1
            )
            .is_err()
    );
}

#[test]
fn airborne_splash_budget_isolated_from_ground_vitality_and_reuse() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let at = pos(1, 1);
    for slot in 0..2048 {
        index.insert(handle(slot, 0), at, Membership::GroundWithVitality);
    }
    let air = handle(2048, 1);
    index.insert(air, at, Membership::Vitality);
    let air_pose = SpatialPose {
        layer: Layer::Air,
        ..pose(at)
    };
    let area = SearchArea::new(at, 0).unwrap();
    let mut budget = 2; // one chunk and one airborne candidate, regardless of ground population
    let matches = index
        .in_splash(
            area,
            engine_schema::SplashShape::Circle,
            |slot| (slot == air.slot).then_some((air, air_pose)),
            Layer::Air,
            0,
            &mut budget,
        )
        .unwrap();
    assert_eq!(matches, [(air, 0)]);
    assert_eq!(budget, 0);
    index.remove(air, at, Membership::Vitality);
    let reused = handle(air.slot, 2);
    index.insert(reused, at, Membership::GroundWithVitality);
    let mut budget = 1;
    assert!(
        index
            .in_splash(
                area,
                engine_schema::SplashShape::Circle,
                |_| unreachable!(),
                Layer::Air,
                0,
                &mut budget
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(budget, 0);
}
