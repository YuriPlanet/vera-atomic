// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Layer, Position};
use engine_map::{CellCoord, SurfaceId};

fn pose(x: i64, y: i64, z: i64) -> SpatialPose {
    SpatialPose {
        position: Position {
            x: SimFixed::from_bits(x),
            y: SimFixed::from_bits(y),
        },
        z: SimFixed::from_bits(z),
        layer: Layer::Air,
        surface_id: 0,
    }
}

fn terrain(ramp: u8) -> TerrainCell {
    TerrainCell {
        ramp,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    }
}

fn node() -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 0, y: 0 },
    }
}

#[test]
fn flat_descent_clamps_exactly_and_orders_against_fraction() {
    let from = pose(1 << 31, 1 << 31, 1 << 32);
    let to = pose(1 << 31, 1 << 31, -(1 << 32));
    let mut budget = 4096;
    let hit = crossing(
        from,
        to,
        node(),
        terrain(0),
        Fraction::ZERO,
        Fraction::ONE,
        &mut budget,
    )
    .unwrap()
    .expect("flat top crossing");
    assert_eq!(hit.pose.z.to_bits(), 0);
    assert_eq!(hit.node, node());
    assert_eq!(
        hit.at.cmp_fraction(Fraction { n: 1, d: 2 }).unwrap(),
        Ordering::Equal
    );
    assert!(budget > 0);
}

#[test]
fn a_tangent_on_a_descending_ramp_does_not_exhaust_budget() {
    let level = engine_math::TERRAIN_LEVEL_Q32;
    let from = pose(0, 1 << 31, level);
    let to = pose(1 << 32, 1 << 31, 0);
    let mut budget = 12;
    assert!(
        crossing(
            from,
            to,
            node(),
            terrain(3),
            Fraction::ZERO,
            Fraction::ONE,
            &mut budget
        )
        .unwrap()
        .is_none()
    );
    assert!(budget > 0);
}

#[test]
fn near_parallel_clearance_does_not_starve_the_shared_budget() {
    let level = engine_math::TERRAIN_LEVEL_Q32;
    let from = pose(1 << 29, 1 << 31, level * 7 / 8 + 1);
    let to = pose(7 << 29, 1 << 31, level / 8 + 1);
    let mut budget = 65_536;
    assert!(
        crossing(
            from,
            to,
            node(),
            terrain(3),
            Fraction::ZERO,
            Fraction::ONE,
            &mut budget
        )
        .unwrap()
        .is_none()
    );
    assert!(budget > 0);
}

#[test]
fn bilinear_ramp_finds_an_interior_hit_with_both_endpoints_above() {
    let level = engine_math::TERRAIN_LEVEL_Q32;
    let from = pose(0, 0, level / 3);
    let to = pose(1_i64 << 32, 1_i64 << 32, level / 6);
    let mut budget = 65_536;
    let hit = crossing(
        from,
        to,
        node(),
        terrain(17),
        Fraction::ZERO,
        Fraction::ONE,
        &mut budget,
    )
    .unwrap()
    .expect("bilinear interior crossing");
    assert!(hit.at.local() < END / 2);
    assert_eq!(hit.pose.position.cell_floor(), node().cell);
}

#[test]
fn fraction_interval_narrower_than_global_q32_still_finds_contact() {
    let from = pose(1 << 31, 1 << 31, 1_i64 << 40);
    let to = pose(1 << 31, 1 << 31, -(1_i64 << 40));
    let den = 1_u128 << 40;
    let start = Fraction {
        n: den / 2 - 1,
        d: den,
    };
    let end = Fraction {
        n: den / 2 + 1,
        d: den,
    };
    let hit = crossing(from, to, node(), terrain(0), start, end, &mut 4096)
        .unwrap()
        .expect("narrow interval crossing");
    assert_eq!(hit.pose.z.to_bits(), 0);
    assert_eq!(
        hit.at.cmp_fraction(Fraction { n: 1, d: 2 }).unwrap(),
        Ordering::Equal
    );
}

#[test]
fn exact_grid_boundary_is_owned_by_its_floor_cell() {
    let from = pose(0, 1 << 31, 1 << 32);
    let to = pose(2_i64 << 32, 1 << 31, -(1 << 32));
    let half = Fraction { n: 1, d: 2 };
    assert!(
        crossing(
            from,
            to,
            node(),
            terrain(0),
            Fraction::ZERO,
            half,
            &mut 4096
        )
        .unwrap()
        .is_none()
    );
    let adjacent = SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 1, y: 0 },
    };
    let hit = crossing(
        from,
        to,
        adjacent,
        terrain(0),
        half,
        Fraction::ONE,
        &mut 4096,
    )
    .unwrap()
    .expect("boundary is owned by the adjacent cell");
    assert_eq!(hit.pose.position.cell_floor(), adjacent.cell);
    assert_eq!(hit.at.cmp_fraction(half).unwrap(), Ordering::Equal);
}

#[test]
fn negative_cell_coordinates_use_the_correct_local_corners() {
    let from = pose(-(1 << 31), -(1 << 31), 1 << 32);
    let to = pose(-(1 << 31), -(1 << 31), -(1 << 32));
    let negative = SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: -1, y: -1 },
    };
    let hit = crossing(
        from,
        to,
        negative,
        terrain(0),
        Fraction::ZERO,
        Fraction::ONE,
        &mut 4096,
    )
    .unwrap()
    .expect("negative cell contact");
    assert_eq!(hit.pose.position.cell_floor(), negative.cell);
    assert_eq!(hit.pose.z.to_bits(), 0);
}

#[test]
fn support_time_order_works_near_maximum_input_range() {
    let d = u128::from(u64::MAX);
    let start = Fraction { n: d - 3, d };
    let end = Fraction { n: d - 1, d };
    let midpoint = SupportTime {
        start,
        end,
        local: END / 2,
    };
    assert_eq!(
        midpoint.cmp_fraction(Fraction { n: d - 2, d }).unwrap(),
        Ordering::Equal
    );
    assert_eq!(midpoint.cmp_fraction(start).unwrap(), Ordering::Greater);
    assert_eq!(midpoint.cmp_fraction(end).unwrap(), Ordering::Less);
}

#[test]
fn blocked_budget_never_returns_a_partial_contact() {
    let result = crossing(
        pose(0, 0, 1 << 32),
        pose(0, 0, -(1 << 32)),
        node(),
        terrain(0),
        Fraction::ZERO,
        Fraction::ONE,
        &mut 0,
    );
    assert!(matches!(result, Err(SupportExhausted)));
}

#[test]
fn adjacent_positive_samples_finish_even_when_rectangle_bounds_overlap() {
    let level = engine_math::TERRAIN_LEVEL_Q32;
    let mut budget = 100;
    let mut probe = Probe {
        from: pose(0, 1 << 31, level),
        to: pose(1 << 32, 1 << 31, 0),
        node: node(),
        terrain: terrain(3),
        start: Fraction::ZERO,
        end: Fraction::ONE,
        budget: &mut budget,
    };
    let a = probe.sample(2).unwrap();
    let b = probe.sample(3).unwrap();
    let (_, upper) = probe.bounds(a, b).unwrap();
    assert!(a.distance() > 0 && b.distance() > 0);
    assert!(a.z.min(b.z) <= upper);
    let mut above = true;
    assert!(probe.search(a, b, &mut above).unwrap().is_none());
    assert!(above);
}
