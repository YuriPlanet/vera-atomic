// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn base_ground_area_clips_dense_chunk_before_candidate_work() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let mut positions = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let position = Position::at_cell_center(CellCoord { x, y });
            let entity = handle(positions.len() as u32, 0);
            positions.push(position);
            index.insert(entity, position, Membership::GroundWithVitality);
        }
    }
    let center = positions[27];
    let area = SearchArea::new(center, (3_i64 << 32) / 10).unwrap();
    let resolve = |slot| Some((handle(slot, 0), pose(positions[slot as usize])));
    let mut hits = Vec::new();
    let mut budget = 2;
    index
        .visit_area_in_lane(
            area,
            None,
            Some(0),
            resolve,
            &mut budget,
            |entity, _, _, _| {
                hits.push(entity);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(hits, [handle(27, 0)]);
    assert_eq!(budget, 0, "one chunk and the single intersecting candidate");
    assert!(
        index
            .visit_area_in_lane(area, None, Some(0), resolve, &mut 1, |_, _, _, _| Ok(()))
            .is_err()
    );

    let non_vital = handle(64, 0);
    let tag = engine_schema::TagId(0);
    index.configure_tags(1, [tag].into_iter());
    index.insert(non_vital, center, Membership::Ground);
    index.update_tag(non_vital, center, tag, false, true);
    let mut hits = Vec::new();
    index
        .visit_area_in_lane(
            area,
            Some(tag),
            Some(0),
            |slot| (slot == 64).then_some((non_vital, pose(center))),
            &mut 2,
            |entity, _, _, _| {
                hits.push(entity);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(
        hits,
        [non_vital],
        "explicit tag still selects non-vital entities"
    );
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
fn tagged_area_query_visits_entities_without_health_and_filters_layer() {
    let map = map();
    let mut index = SpatialIndex::new(Some(&map));
    let tag = engine_schema::TagId(0);
    index.configure_tags(1, [tag].into_iter());
    let ground = handle(0, 0);
    let air = handle(1, 0);
    let at = pos(0, 0);
    index.insert(ground, at, Membership::Ground);
    index.insert(air, at, Membership::Other);
    index.update_tag(ground, at, tag, false, true);
    index.update_tag(air, at, tag, false, true);
    let airborne = SpatialPose {
        layer: Layer::Air,
        surface_id: 7,
        ..pose(at)
    };
    let resolve = |slot| match slot {
        0 => Some((ground, pose(at))),
        1 => Some((air, airborne)),
        _ => None,
    };
    let area = SearchArea::new(at, 0).unwrap();
    let query = |layer, surface, budget: &mut usize| {
        let mut hits = Vec::new();
        index
            .visit_area(area, Some(tag), resolve, budget, |entity, pose, _, _| {
                if pose.layer == layer && pose.surface_id == surface {
                    hits.push(entity);
                }
                Ok(())
            })
            .map(|()| hits)
    };
    assert_eq!(query(Layer::Ground, 0, &mut 3).unwrap(), [ground]);
    assert_eq!(query(Layer::Air, 7, &mut 3).unwrap(), [air]);
    assert!(query(Layer::Air, 0, &mut 3).unwrap().is_empty());
    assert!(query(Layer::Air, 7, &mut 2).is_err());
}

#[test]
fn airborne_area_budget_isolated_from_ground_vitality_and_slot_reuse() {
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
    let mut budget = 2;
    let mut hits = Vec::new();
    index
        .visit_area_in_lane(
            area,
            None,
            Some(1),
            |slot| (slot == air.slot).then_some((air, air_pose)),
            &mut budget,
            |entity, _, _, _| {
                hits.push(entity);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(hits, [air]);
    assert_eq!(budget, 0);
    index.remove(air, at, Membership::Vitality);
    let reused = handle(air.slot, 2);
    index.insert(reused, at, Membership::GroundWithVitality);
    let mut budget = 1;
    index
        .visit_area_in_lane(
            area,
            None,
            Some(1),
            |_| unreachable!(),
            &mut budget,
            |_, _, _, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(budget, 0);
}
