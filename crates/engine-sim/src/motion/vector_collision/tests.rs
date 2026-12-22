// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn longest_clipped_single_occupant_sweep_fits_the_shared_budget() {
    // At most 512 boundaries per axis, two side cells per corner, and one
    // starting cell. This bound covers one occupant per cell and eight tags.
    let max_cells = 1 + 2 * (512 + 512);
    let worst = max_cells * (2 + engine_schema::MAX_COLLISION_TAGS);
    assert!(worst < crate::VECTOR_COLLISION_BUDGET);
}

fn setup() -> (Sim, SlotHandle, TagId) {
    let compiled = compile_ini(
        "collision.ini",
        "[Tag:Solid]\n[Entity:Barrier]\nTags=Solid\nCollider.Height=2\nFootprint=Rect(2,1)\n",
    )
    .unwrap();
    let tag = compiled.symbols.tag("Solid").unwrap();
    let template = compiled.symbols.template("Barrier").unwrap();
    let cells = (0..3)
        .flat_map(|y| {
            (0..8).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: if x == 5 { 1 } else { 0 },
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 2, y: 0 }),
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    (sim, entity, tag)
}
fn pose(x: i64, z: i64) -> SpatialPose {
    SpatialPose {
        position: Position {
            x: SimFixed::from_bits(x),
            y: SimFixed::from_bits(1_i64 << 31),
        },
        z: SimFixed::from_bits(z),
        layer: Layer::Air,
        surface_id: 0,
    }
}

#[test]
fn footprint_height_and_budget_use_the_real_traversal_interval() {
    let (sim, wall, tag) = setup();
    let from = pose(1_i64 << 31, 3_i64 << 32);
    let to = pose((5_i64 << 32) + (1_i64 << 31), 1_i64 << 32);
    assert_eq!(
        sweep(&sim, from, to, &[tag], false, &[], &mut 0),
        SweepResult::Exhausted
    );
    let SweepResult::Hit {
        pose: hit, target, ..
    } = sweep(&sim, from, to, &[tag], false, &[], &mut 100)
    else {
        panic!("missing wall contact");
    };
    assert_eq!(target, Some(wall));
    assert_eq!(hit.position.x.to_bits(), 3_i64 << 32);
    assert_eq!(hit.z.to_bits(), 2_i64 << 32);
    let high = pose(to.position.x.to_bits(), 3_i64 << 32);
    assert_eq!(
        sweep(&sim, from, high, &[tag], false, &[], &mut 100),
        SweepResult::Clear
    );
    assert_eq!(
        sweep(&sim, from, to, &[tag], false, &[wall], &mut 100),
        SweepResult::Clear
    );
    let from = pose((4_i64 << 32) + (1_i64 << 31), 1_i64 << 32);
    let to = pose(1_i64 << 31, 1_i64 << 32);
    let SweepResult::Hit {
        pose: hit,
        cell,
        target,
        ..
    } = sweep(&sim, from, to, &[tag], false, &[], &mut 100)
    else {
        panic!("missing negative direction hit");
    };
    assert_eq!(target, Some(wall));
    assert_eq!(hit.position.cell_floor(), CellCoord { x: 4, y: 0 });
    assert_eq!(cell, CellCoord { x: 3, y: 0 });
}

#[test]
fn footprint_columns_start_at_each_cells_terrain_height() {
    let ini = "[Tag:Solid]\n[Entity:Barrier]\nTags=Solid\nCollider.Height=1\nFootprint=Rect(2,1)\n";
    let compiled = compile_ini("uneven-footprint.ini", ini).unwrap();
    let wall = compiled.symbols.template("Barrier").unwrap();
    let tag = compiled.symbols.tag("Solid").unwrap();
    let cells = (0..6)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    ramp: 0,
                    height: if x == 3 { 4 } else { 0 },
                    blocked: false,
                    edges: 15,
                    land_type: 0,
                },
            )
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 2, y: 0 }),
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let low = 1_i64 << 31;
    let high = engine_math::terrain_level_z(4).to_bits() + (1_i64 << 31);
    for (x, z, expected) in [
        (2, low, true),
        (2, high, false),
        (3, low, false),
        (3, high, true),
    ] {
        let from = pose((i64::from(x) << 32) + (1_i64 << 30), z);
        let to = pose((i64::from(x) << 32) + (3_i64 << 30), z);
        let result = sweep(&sim, from, to, &[tag], false, &[], &mut 100);
        if expected {
            assert!(
                matches!(result, SweepResult::Hit { target: Some(target), cell, .. } if target == entity && cell == CellCoord { x, y: 0 }),
                "cell {x}"
            );
        } else {
            assert_eq!(result, SweepResult::Clear, "cell {x}");
        }
    }
}

#[test]
fn descending_onto_surface_is_distinct_from_side_impact() {
    let (sim, wall, _) = setup();
    let cell = CellCoord { x: 5, y: 0 };
    let ground = engine_math::terrain_level_z(1).to_bits();
    let above = pose((5_i64 << 32) + (1_i64 << 31), ground + (1_i64 << 32));
    let hit = pose(above.position.x.to_bits(), ground);
    assert!(landed_on_terrain(&sim, above, hit, cell, None));
    assert!(!landed_on_terrain(&sim, above, hit, cell, Some(wall)));
    assert!(!landed_on_terrain(&sim, hit, hit, cell, None));
    let side = pose((4_i64 << 32) + (1_i64 << 31), ground - 1);
    assert!(!landed_on_terrain(&sim, side, side, cell, None));
}

#[test]
fn terrain_hit_uses_height_and_long_segments_are_clipped_to_map() {
    let (sim, _, _) = setup();
    let from = pose((4_i64 << 32) + (1_i64 << 31), 1_i64 << 32);
    let to = pose((6_i64 << 32) + (1_i64 << 31), 0);
    let SweepResult::Hit {
        pose: hit, target, ..
    } = sweep(&sim, from, to, &[], true, &[], &mut 100)
    else {
        panic!("missing terrain contact");
    };
    assert_eq!(target, None);
    assert_eq!(hit.z.to_bits(), engine_math::terrain_level_z(1).to_bits());
    let mut budget = 4096;
    assert_eq!(
        sweep(
            &sim,
            pose(-1_000_000_i64 << 32, 3_i64 << 32),
            pose(1_000_000_i64 << 32, 3_i64 << 32),
            &[],
            true,
            &[],
            &mut budget
        ),
        SweepResult::Clear
    );
    assert!(budget > 4000);
    let ground = pose(1_i64 << 31, 0);
    assert_eq!(
        sweep(
            &sim,
            ground,
            pose((3_i64 << 32) + (1_i64 << 31), 0),
            &[],
            true,
            &[],
            &mut 100
        ),
        SweepResult::Clear
    );
    assert_eq!(
        sweep(
            &sim,
            ground,
            pose((1_i64 << 32) + (1_i64 << 31), 1_i64 << 32),
            &[],
            true,
            &[],
            &mut 100
        ),
        SweepResult::Clear
    );
    assert!(matches!(
        sweep(
            &sim,
            pose((4_i64 << 32) + (1_i64 << 31), 0),
            pose((5_i64 << 32) + (1_i64 << 31), 0),
            &[],
            true,
            &[],
            &mut 100
        ),
        SweepResult::Hit { target: None, .. }
    ));
}

#[test]
fn projectile_budget_defers_whole_step_then_hits_actual_wall() {
    let ini = "[Tag:Solid]\n[Locomotor:Shot]\nMode=Ballistic\nSpeedPerTick=1.5625\nBlockedByTags=Solid\n[Entity:Source]\n[Entity:Target]\nVitality.MaxHP=100\n[Entity:Barrier]\nCollider.Height=2\nFootprint=Rect(2,1)\nTags=Solid\nVitality.MaxHP=100\n[Entity:Shot]\nLocomotor=Shot\nEvents=Hit\n[Event:Hit]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("collision.ini", ini).unwrap();
    let source = compiled.symbols.template("Source").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let wall = compiled.symbols.template("Barrier").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let cells = (0..8)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    ramp: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                    land_type: 0,
                },
            )
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let at = |x| Position::at_cell_center(CellCoord { x, y: 0 });
    sim.step(&[
        Command::Spawn {
            template: source,
            house: HouseId(0),
            position: at(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(0),
            position: at(6),
        },
        Command::Spawn {
            template: wall,
            house: HouseId(0),
            position: at(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    let barrier = ids[2];
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let original = sim.spatial_pose_slot(projectile).unwrap();
    let (mut derived, mut fused, mut exhausted) = (0, false, false);
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 0,
        &mut exhausted,
    );
    assert!(exhausted);
    assert_eq!(sim.spatial_pose_slot(projectile), Some(original));
    assert_eq!(sim.health(barrier), Some((100, 100)));
    let mut budget = 100;
    exhausted = false;
    for _ in 0..3 {
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut budget,
            &mut exhausted,
        );
        sim.settle_effects::<false>(&mut derived, &mut fused);
    }
    assert!(!exhausted);
    assert_eq!(sim.health(barrier), Some((60, 100)));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    assert!(!sim.is_alive_slot(projectile));
}

#[test]
fn equal_time_corner_contacts_choose_the_lowest_cell() {
    let compiled = compile_ini(
        "corner.ini",
        "[Tag:Solid]\n[Entity:Barrier]\nCollider.Height=2\nTags=Solid\nFootprint=Rect(1,1)\n",
    )
    .unwrap();
    let wall = compiled.symbols.template("Barrier").unwrap();
    let tag = compiled.symbols.tag("Solid").unwrap();
    let cells = (0..3)
        .flat_map(|y| {
            (0..3).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: wall,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 1, y: 0 }),
        },
        Command::Spawn {
            template: wall,
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 1 }),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let mut from = pose(1_i64 << 31, 1_i64 << 32);
    let mut to = pose((1_i64 << 32) + (1_i64 << 31), 1_i64 << 32);
    from.position.y = SimFixed::from_bits(1_i64 << 31);
    to.position.y = SimFixed::from_bits((1_i64 << 32) + (1_i64 << 31));
    let SweepResult::Hit {
        pose, target, cell, ..
    } = sweep(&sim, from, to, &[tag], false, &[], &mut 100)
    else {
        panic!("missing corner contact");
    };
    assert_eq!(target, sim.registry.get(ids[1]));
    assert_eq!(cell, CellCoord { x: 0, y: 1 });
    assert_eq!(pose.position.x.to_bits(), 1_i64 << 32);
    assert_eq!(pose.position.y.to_bits(), 1_i64 << 32);
}

#[test]
fn sweep_checks_later_subcell_occupants_and_discards_exhausted_step() {
    let ini = "[Tag:Solid]\n[Locomotor:Foot]\nMode=Ground\nSpeedPerTick=1.5625\n\
[Entity:Plain]\nLocomotor=Foot\nSubCellSlots=5\nCollider.Height=2\n\
[Entity:Target]\nLocomotor=Foot\nSubCellSlots=5\nCollider.Height=2\nTags=Solid\n";
    let compiled = compile_ini("subcell-collision.ini", ini).unwrap();
    let tag = compiled.symbols.tag("Solid").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let mut spawns = Vec::new();
    for name in ["Plain", "Target", "Target", "Target", "Target"] {
        spawns.push(Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 2, y: 0 }),
        });
    }
    sim.step(&spawns).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(ids.len(), 5);
    let expected = sim.registry.get(ids[1]).unwrap();
    let from = pose(1_i64 << 31, 1_i64 << 32);
    let to = pose((3_i64 << 32) + (1_i64 << 31), 1_i64 << 32);
    let SweepResult::Hit { target, .. } = sweep(&sim, from, to, &[tag], false, &[], &mut 100)
    else {
        panic!("missing later subcell collision");
    };
    assert_eq!(target, Some(expected));
    assert_eq!(
        sweep(&sim, from, to, &[tag], false, &[], &mut 4),
        SweepResult::Exhausted
    );
}

fn surface_sim(
    width: i32,
    surface: u16,
    height: i16,
    cells: &[(i32, i32)],
    extra_ini: &str,
) -> Sim {
    let min_x = cells.iter().map(|cell| cell.0).min().unwrap_or(0);
    let max_x = cells.iter().map(|cell| cell.0).max().unwrap_or(0);
    let min_y = cells.iter().map(|cell| cell.1).min().unwrap_or(0);
    let max_y = cells.iter().map(|cell| cell.1).max().unwrap_or(0);
    let compiled = compile_ini(
        "surface-sweep.ini",
        &format!(
            "[SurfaceSpan:Deck]\nSurfaceId={surface}\nFrom={min_x},{min_y}\nTo={max_x},{max_y}\nHeight={height}\nLandType=Clear\n{extra_ini}"
        ),
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..width)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap()
}

fn deck_pose(x: i64, z: i64) -> SpatialPose {
    pose(x, z)
}

#[test]
fn surface_sweep_hits_both_directions_and_reports_the_face() {
    let sim = surface_sim(1, 7, 2, &[(0, 0)], "");
    let deck_z = engine_math::terrain_level_z(2).to_bits();
    let node = SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 0, y: 0 },
    };
    for (from_z, to_z) in [(0, 4_i64 << 32), (4_i64 << 32, 0)] {
        let SweepResult::Hit {
            at,
            pose,
            target,
            cell,
            surface,
        } = sweep(
            &sim,
            deck_pose(1 << 31, from_z),
            deck_pose(1 << 31, to_z),
            &[],
            true,
            &[],
            &mut 4096,
        )
        else {
            panic!("expected bidirectional surface hit");
        };
        assert_eq!(pose.z.to_bits(), deck_z);
        assert_eq!(target, None);
        assert_eq!(cell, node.cell);
        assert_eq!(surface, ContactSurface::Map(node));
        let expected = Fraction {
            n: (from_z - deck_z).unsigned_abs() as u128,
            d: (to_z - from_z).unsigned_abs() as u128,
        };
        assert_eq!(time_cmp_exact(at, expected).unwrap(), Ordering::Equal);
    }
}

#[test]
fn surface_sweep_ignores_leaving_tangent_and_underpass_paths() {
    let sim = surface_sim(1, 7, 2, &[(0, 0)], "");
    let deck_z = engine_math::terrain_level_z(2).to_bits();
    let center_x = 1 << 31;
    for (from, to) in [
        // Leaving upward from the top face.
        (
            deck_pose(center_x, deck_z),
            deck_pose(center_x, deck_z + (1 << 32)),
        ),
        // Sliding horizontally along the top face.
        (
            deck_pose(-(1_i64 << 31), deck_z),
            deck_pose((1_i64 << 32) + (1 << 31), deck_z),
        ),
        // Passing parallel below the deck.
        (
            deck_pose(-(1_i64 << 31), 1_i64 << 32),
            deck_pose((1_i64 << 32) + (1 << 31), 1_i64 << 32),
        ),
    ] {
        assert_eq!(
            sweep(&sim, from, to, &[], true, &[], &mut 4096),
            SweepResult::Clear
        );
    }
}

#[test]
fn surface_sweep_handles_endpoint_and_fast_multi_cell_crossing() {
    let sim = surface_sim(10, 7, 2, &[(2, 0)], "");
    let deck_z = engine_math::terrain_level_z(2).to_bits();
    let center_x = 1 << 31;
    let SweepResult::Hit { at, pose, .. } = sweep(
        &sim,
        deck_pose((2_i64 << 32) | center_x, 4_i64 << 32),
        deck_pose((2_i64 << 32) | center_x, deck_z),
        &[],
        true,
        &[],
        &mut 4096,
    ) else {
        panic!("endpoint on face must count");
    };
    assert_eq!(pose.z.to_bits(), deck_z);
    assert_eq!(time_cmp_exact(at, Fraction::ONE).unwrap(), Ordering::Equal);
    let SweepResult::Hit {
        pose,
        cell,
        surface,
        ..
    } = sweep(
        &sim,
        deck_pose(center_x, 1_i64 << 32),
        deck_pose((9_i64 << 32) + center_x, 0),
        &[],
        true,
        &[],
        &mut 4096,
    )
    else {
        panic!("fast path must cross several cells and still hit the deck");
    };
    let node = SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 2, y: 0 },
    };
    assert_eq!(cell, node.cell);
    assert_eq!(surface, ContactSurface::Map(node));
    assert_eq!(pose.z.to_bits(), deck_z);
    assert!(pose.position.x.to_bits() >= 2_i64 << 32);
    assert!(pose.position.x.to_bits() < 3_i64 << 32);
}

#[test]
fn entity_sweep_distinguishes_grazing_endpoint_and_leaving() {
    let ini = "[Tag:Solid]\n[Entity:Barrier]\nTags=Solid\nCollider.Height=2\nFootprint=Rect(1,1)\n";
    let compiled = compile_ini("entity-deck.ini", ini).unwrap();
    let wall = compiled.symbols.template("Barrier").unwrap();
    let tag = compiled.symbols.tag("Solid").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 1, y: 0 }),
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let top = 2_i64 << 32;
    let center_y = 1 << 31;
    let horizontal = |from_x: i64, to_x: i64, z: i64| {
        let mut from = pose(from_x, z);
        from.position.y = SimFixed::from_bits(center_y);
        let mut to = pose(to_x, z);
        to.position.y = SimFixed::from_bits(center_y);
        sweep(&sim, from, to, &[tag], false, &[], &mut 4096)
    };
    let SweepResult::Hit { surface, .. } = horizontal(1 << 31, (2_i64 << 32) | center_y, top)
    else {
        panic!("sliding along the top face is a grazing contact");
    };
    assert_eq!(surface, ContactSurface::Entity(entity));
    assert_eq!(
        horizontal(1 << 31, (2_i64 << 32) | center_y, top + 1),
        SweepResult::Clear
    );
    let mut from = pose(1_i64 << 32 | center_y, top);
    from.position.y = SimFixed::from_bits(center_y);
    let mut to = pose(1_i64 << 32 | center_y, top + (1 << 32));
    to.position.y = SimFixed::from_bits(center_y);
    assert_eq!(
        sweep(&sim, from, to, &[tag], false, &[], &mut 4096),
        SweepResult::Clear,
        "leaving upward from the top face is not an impact"
    );
    let mut from = pose(1_i64 << 32 | center_y, 4_i64 << 32);
    from.position.y = SimFixed::from_bits(center_y);
    let mut to = pose(1_i64 << 32 | center_y, top);
    to.position.y = SimFixed::from_bits(center_y);
    let SweepResult::Hit { pose, target, .. } =
        sweep(&sim, from, to, &[tag], false, &[], &mut 4096)
    else {
        panic!("endpoint on entity top must count");
    };
    assert_eq!(target, Some(entity));
    assert_eq!(pose.z.to_bits(), top);
}

#[test]
fn disabled_deck_is_crossed_and_deck_occupants_use_their_own_surface() {
    let extra = "[Tag:Solid]\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Barrier]\nLocomotor=Walk\nTags=Solid\nCollider.Height=1\nFootprint=Rect(1,1)\n";
    let mut sim = surface_sim(3, 7, 2, &[(0, 0), (1, 0), (2, 0)], extra);
    let barrier = engine_schema::TemplateId(0);
    sim.step(&[Command::SpawnOnSurface {
        template: barrier,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        surface_id: 7,
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let tag = engine_schema::TagId(0);
    let deck_z = engine_math::terrain_level_z(2).to_bits();
    let from = deck_pose(1 << 31, 4_i64 << 32);
    let to = deck_pose(1 << 31, deck_z + (1 << 31));
    let SweepResult::Hit {
        target, surface, ..
    } = sweep(&sim, from, to, &[tag], true, &[], &mut 4096)
    else {
        panic!("occupant on additional surface must be hit above the deck");
    };
    assert_eq!(target, Some(entity));
    assert_eq!(surface, ContactSurface::Entity(entity));
    let map = sim.map.clone().unwrap();
    sim.surface_passability
        .set(&map, engine_schema::SurfaceSpanId(0), false);
    assert_eq!(
        sweep(&sim, from, to, &[tag], true, &[], &mut 4096),
        SweepResult::Clear,
        "disabled deck and its stale occupant no longer collide"
    );
}

#[test]
fn surface_sweep_exhaustion_is_all_or_nothing() {
    let sim = surface_sim(10, 7, 2, &[(3, 0)], "");
    let from = deck_pose(1 << 31, 4_i64 << 32);
    let to = deck_pose((9_i64 << 32) + (1 << 31), 0);
    assert_eq!(
        sweep(&sim, from, to, &[], true, &[], &mut 0),
        SweepResult::Exhausted
    );
    let mut small = 4;
    assert_eq!(
        sweep(&sim, from, to, &[], true, &[], &mut small),
        SweepResult::Exhausted
    );
    assert!(small < 4);
    assert!(matches!(
        sweep(&sim, from, to, &[], true, &[], &mut 4096),
        SweepResult::Hit { .. }
    ));
}
