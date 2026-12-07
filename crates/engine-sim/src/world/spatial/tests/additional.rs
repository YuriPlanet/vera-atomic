// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
